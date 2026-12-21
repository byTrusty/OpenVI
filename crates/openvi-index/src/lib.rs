//! OpenVI's local index: one SQLite database per game folder, holding the resources of every scanned archive.
//!
//! Archives have no readable table of contents, so their content is found by scanning once (`openvi-formats`); the
//! index keeps the result so searches across the whole game answer at once. Names are searched with FTS5's trigram
//! tokenizer: any part of a name matches, not only whole words.

mod compare;
mod query;

use std::path::Path;

use anyhow::{Context, Result};
pub use compare::{ArchiveChange, Change, Changed, Comparison};
use openvi_formats::ArchiveScan;
pub use query::Query;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::Serialize;

/// Bumped when the schema changes; an index with another version is rebuilt (it is only a cache of scans).
const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
    CREATE TABLE archives (
        id INTEGER PRIMARY KEY,
        path TEXT NOT NULL UNIQUE,
        size INTEGER NOT NULL,
        mtime INTEGER NOT NULL,
        coverage REAL NOT NULL
    );
    CREATE TABLE resources (
        id INTEGER PRIMARY KEY,
        archive_id INTEGER NOT NULL REFERENCES archives(id),
        offset INTEGER NOT NULL,
        size INTEGER NOT NULL,
        type_name TEXT NOT NULL,
        name TEXT
    );
    CREATE INDEX resources_by_archive ON resources(archive_id);
    CREATE VIRTUAL TABLE resource_names USING fts5(name, tokenize = 'trigram');
";

/// One resource found by a search.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// The archive's path from the game folder, forward slashes.
    pub archive: String,
    pub offset: u64,
    /// Bytes once inflated.
    pub size: u64,
    pub type_name: String,
    /// None for a resource whose data does not say its name.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    /// Best matches first: exact name, then names starting with the query, then shorter names.
    pub hits: Vec<Hit>,
    /// More resources matched than the limit allowed.
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub archives: u64,
    pub resources: u64,
    pub named: u64,
}

/// One type of an archive: how many resources it holds, and their bytes once inflated.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TypeStats {
    pub type_name: String,
    pub count: u64,
    pub named: u64,
    pub size: u64,
}

/// An archive, as the statistics show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveStats {
    pub archive: String,
    /// Bytes on disk.
    pub size: u64,
    /// Share of those bytes the scan found resources in, from 0 to 1.
    pub coverage: f64,
    pub types: Vec<TypeStats>,
}

fn like(text: &str) -> String {
    format!(
        "%{}%",
        text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
    )
}

pub struct Index {
    connection: Connection,
}

impl Index {
    /// Opens the index at `path`, creating it (or rebuilding it after a schema change).
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        // WAL lets searches read while an indexing pass writes.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version != SCHEMA_VERSION {
            connection.execute_batch(
                "DROP TABLE IF EXISTS resource_names; DROP TABLE IF EXISTS resources; DROP TABLE IF EXISTS archives;",
            )?;
            connection.execute_batch(SCHEMA)?;
            connection.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        // Newer than the first indexes, which keep what they hold.
        connection.execute_batch("CREATE TABLE IF NOT EXISTS about (key TEXT PRIMARY KEY, value TEXT NOT NULL);")?;
        Ok(Self { connection })
    }

    /// Whether `archive` is indexed as it is on disk now.
    pub fn is_current(&self, archive: &str, size: u64, mtime: u64) -> Result<bool> {
        let stored: Option<(i64, i64)> = self
            .connection
            .query_row("SELECT size, mtime FROM archives WHERE path = ?1", [archive], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()?;
        Ok(stored == Some((size as i64, mtime as i64)))
    }

    /// Replaces what the index holds for `archive` with `scan`.
    pub fn store(&mut self, archive: &str, size: u64, mtime: u64, scan: &ArchiveScan) -> Result<()> {
        let transaction = self.connection.transaction()?;
        let previous: Option<i64> = transaction
            .query_row("SELECT id FROM archives WHERE path = ?1", [archive], |row| row.get(0))
            .optional()?;
        if let Some(id) = previous {
            transaction.execute(
                "DELETE FROM resource_names WHERE rowid IN (SELECT id FROM resources WHERE archive_id = ?1)",
                [id],
            )?;
            transaction.execute("DELETE FROM resources WHERE archive_id = ?1", [id])?;
            transaction.execute("DELETE FROM archives WHERE id = ?1", [id])?;
        }
        transaction.execute(
            "INSERT INTO archives (path, size, mtime, coverage) VALUES (?1, ?2, ?3, ?4)",
            params![archive, size as i64, mtime as i64, scan.coverage],
        )?;
        let archive_id = transaction.last_insert_rowid();
        {
            let mut resource = transaction.prepare(
                "INSERT INTO resources (archive_id, offset, size, type_name, name) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            let mut name = transaction.prepare("INSERT INTO resource_names (rowid, name) VALUES (?1, ?2)")?;
            for entry in &scan.entries {
                resource.execute(params![
                    archive_id,
                    entry.offset as i64,
                    entry.size as i64,
                    entry.type_name(),
                    entry.name
                ])?;
                if let Some(text) = &entry.name {
                    name.execute(params![transaction.last_insert_rowid(), text])?;
                }
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Names can improve while archive size/time stay unchanged. Keep global search in sync.
    pub fn has_same_named_count(&self, archive: &str, scan: &ArchiveScan) -> Result<bool> {
        let named: i64=self.connection.query_row(
            "SELECT count(*) FROM resources r JOIN archives a ON a.id=r.archive_id WHERE a.path=?1 AND r.name IS NOT NULL",
            [archive],|row|row.get(0))?;
        Ok(named == scan.entries.iter().filter(|e| e.name.is_some()).count() as i64)
    }

    /// Resources that match `text` (see [`Query`]), at most `limit`, best first.
    pub fn search(&self, text: &str, limit: usize) -> Result<SearchResults> {
        let query = Query::parse(text);
        if query.is_empty() {
            return Ok(SearchResults {
                hits: Vec::new(),
                truncated: false,
            });
        }
        let mut filters: Vec<String> = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        let mut filter = |sql: &str, value: Value| {
            values.push(value);
            filters.push(sql.replace('?', &format!("?{}", values.len())));
        };
        // Trigrams need three characters; shorter words scan the names instead.
        if query.text.chars().count() >= 3 {
            filter(
                "r.id IN (SELECT rowid FROM resource_names WHERE resource_names MATCH ?)",
                format!("\"{}\"", query.text.replace('"', "\"\"")).into(),
            );
        } else if !query.text.is_empty() {
            filter("r.name LIKE ? ESCAPE '\\'", like(&query.text).into());
        }
        if let Some(pattern) = &query.pattern {
            let pattern = regex::RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .context("this pattern is not a regular expression")?;
            self.connection.create_scalar_function(
                "matches_pattern",
                1,
                FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
                move |context| Ok(pattern.is_match(context.get_raw(0).as_str().unwrap_or_default())),
            )?;
            filter("r.name IS NOT NULL AND matches_pattern(r.name) = ?", 1i64.into());
        }
        if let Some(name) = &query.type_name {
            filter("r.type_name LIKE ? ESCAPE '\\'", like(name).into());
        }
        if let Some(path) = &query.archive {
            filter("a.path LIKE ? ESCAPE '\\'", like(path).into());
        }
        // SQLite integers are signed: a bound past their range is no bound.
        let bound = |value: u64| Value::from(i64::try_from(value).unwrap_or(i64::MAX));
        for (sql, value) in [
            ("r.size >= ?", query.min_size),
            ("r.size <= ?", query.max_size),
            ("r.offset >= ?", query.min_offset),
            ("r.offset <= ?", query.max_offset),
        ] {
            if let Some(value) = value {
                filter(sql, bound(value));
            }
        }
        if query.unnamed {
            filter("(r.name IS NULL) = ?", 1i64.into());
        }
        let count = values.len();
        values.push(query.text.clone().into());
        let prefix = like(&query.text);
        values.push(prefix.trim_start_matches('%').to_owned().into());
        values.push(((limit + 1) as i64).into());
        let sql = format!(
            "SELECT a.path, r.offset, r.size, r.type_name, r.name
             FROM resources r JOIN archives a ON a.id = r.archive_id
             WHERE {}
             ORDER BY r.name = ?{} COLLATE NOCASE DESC, r.name LIKE ?{} ESCAPE '\\' DESC, length(r.name), r.name,
                      a.path, r.offset
             LIMIT ?{}",
            filters.join(" AND "),
            count + 1,
            count + 2,
            count + 3
        );
        let mut statement = self.connection.prepare(&sql)?;
        let mut hits = statement
            .query_map(params_from_iter(values), |row| {
                Ok(Hit {
                    archive: row.get(0)?,
                    offset: row.get::<_, i64>(1)? as u64,
                    size: row.get::<_, i64>(2)? as u64,
                    type_name: row.get(3)?,
                    name: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let truncated = hits.len() > limit;
        hits.truncate(limit);
        Ok(SearchResults { hits, truncated })
    }

    /// What each archive holds, by type (the most bytes first).
    pub fn statistics(&self) -> Result<Vec<ArchiveStats>> {
        let mut statement = self
            .connection
            .prepare("SELECT id, path, size, coverage FROM archives ORDER BY path")?;
        let archives = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    ArchiveStats {
                        archive: row.get(1)?,
                        size: row.get::<_, i64>(2)? as u64,
                        coverage: row.get(3)?,
                        types: Vec::new(),
                    },
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut types = self.connection.prepare(
            "SELECT type_name, count(*), count(name), sum(size) FROM resources WHERE archive_id = ?1
             GROUP BY type_name ORDER BY sum(size) DESC",
        )?;
        archives
            .into_iter()
            .map(|(id, mut archive)| {
                archive.types = types
                    .query_map([id], |row| {
                        Ok(TypeStats {
                            type_name: row.get(0)?,
                            count: row.get::<_, i64>(1)? as u64,
                            named: row.get::<_, i64>(2)? as u64,
                            size: row.get::<_, i64>(3)? as u64,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(archive)
            })
            .collect()
    }

    /// Every named resource of the types `types`, once per name and archive, by name.
    pub fn named(&self, types: &[&str]) -> Result<Vec<Hit>> {
        let marks = vec!["?"; types.len()].join(", ");
        let mut statement = self.connection.prepare(&format!(
            "SELECT a.path, min(r.offset), max(r.size), r.type_name, r.name
             FROM resources r JOIN archives a ON a.id = r.archive_id
             WHERE r.name IS NOT NULL AND r.type_name IN ({marks})
             GROUP BY a.path, r.name, r.type_name ORDER BY r.name"
        ))?;
        let hits = statement
            .query_map(params_from_iter(types), |row| {
                Ok(Hit {
                    archive: row.get(0)?,
                    offset: row.get::<_, i64>(1)? as u64,
                    size: row.get::<_, i64>(2)? as u64,
                    type_name: row.get(3)?,
                    name: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(hits)
    }

    /// The game version the index was filled from, when the folder says it.
    pub fn version(&self) -> Result<Option<String>> {
        Ok(self
            .connection
            .query_row("SELECT value FROM about WHERE key = 'version'", [], |row| row.get(0))
            .optional()?)
    }

    pub fn set_version(&self, version: &str) -> Result<()> {
        self.connection.execute(
            "INSERT INTO about (key, value) VALUES ('version', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [version],
        )?;
        Ok(())
    }

    /// Copies the index, as it is now, to `path`.
    pub fn snapshot(&self, path: &Path) -> Result<()> {
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        self.connection.execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
        Ok(())
    }

    pub fn status(&self) -> Result<Status> {
        Ok(self.connection.query_row(
            "SELECT (SELECT count(*) FROM archives), (SELECT count(*) FROM resources),
                    (SELECT count(*) FROM resources WHERE name IS NOT NULL)",
            [],
            |row| {
                Ok(Status {
                    archives: row.get::<_, i64>(0)? as u64,
                    resources: row.get::<_, i64>(1)? as u64,
                    named: row.get::<_, i64>(2)? as u64,
                })
            },
        )?)
    }
}

#[cfg(test)]
mod tests {
    use openvi_formats::{ArchiveEntry, ResourceKind};

    use super::*;

    fn resource(offset: u64, name: Option<&str>, resource_type: Option<&str>) -> ArchiveEntry {
        ArchiveEntry {
            offset,
            compressed_size: 10,
            size: 100,
            kind: ResourceKind::RageObject,
            sub_type: String::new(),
            extension: "rsc".into(),
            name: name.map(str::to_owned),
            resource_type: resource_type.map(str::to_owned),
        }
    }

    fn scan(entries: Vec<ArchiveEntry>) -> ArchiveScan {
        ArchiveScan { entries, coverage: 0.5 }
    }

    fn temp_index(test: &str) -> (Index, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("openvi-index-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (Index::open(&dir.join("index.sqlite")).unwrap(), dir)
    }

    fn names(results: &SearchResults) -> Vec<&str> {
        results.hits.iter().filter_map(|hit| hit.name.as_deref()).collect()
    }

    #[test]
    fn improved_names_refresh_search_without_changing_archive_size_or_time() {
        let (mut index, dir) = temp_index("recovered-names");
        let before = scan(vec![resource(0x20, None, None)]);
        index.store("levels.rpf", 100, 1, &before).unwrap();
        let after = scan(vec![resource(0x20, Some("synthetic_metadata"), None)]);
        assert!(index.is_current("levels.rpf", 100, 1).unwrap());
        assert!(!index.has_same_named_count("levels.rpf", &after).unwrap());
        index.store("levels.rpf", 100, 1, &after).unwrap();
        assert!(index.has_same_named_count("levels.rpf", &after).unwrap());
        assert_eq!(
            names(&index.search("synthetic_metadata", 10).unwrap()),
            ["synthetic_metadata"]
        );
        drop(index);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finds_names_by_any_part_best_matches_first() {
        let (mut index, dir) = temp_index("search");
        index
            .store(
                "levels.rpf",
                1,
                1,
                &scan(vec![
                    resource(0x10, Some("prop_bench_01"), Some("dr")),
                    resource(0x20, Some("bench"), Some("ft")),
                    resource(0x30, Some("bench_park_long"), Some("dr")),
                    resource(0x40, Some("car_door"), Some("dr")),
                    resource(0x50, None, None),
                ]),
            )
            .unwrap();
        index
            .store(
                "pack/story000/story000.rpf",
                1,
                1,
                &scan(vec![resource(0x60, Some("BENCHMARK"), None)]),
            )
            .unwrap();

        let results = index.search("bench", 10).unwrap();
        let status = index.status().unwrap();
        let short = index.search("_d", 10).unwrap();
        let limited = index.search("bench", 2).unwrap();
        drop(index);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            names(&results),
            ["bench", "BENCHMARK", "bench_park_long", "prop_bench_01"]
        );
        assert_eq!(results.hits[0].type_name, "Fragment");
        assert_eq!(results.hits[1].archive, "pack/story000/story000.rpf");
        assert_eq!(names(&short), ["car_door"]);
        assert!(limited.truncated && limited.hits.len() == 2);
        assert_eq!(
            status,
            Status {
                archives: 2,
                resources: 6,
                named: 5
            }
        );
    }

    #[test]
    fn filters_narrow_a_search_and_unnamed_resources_can_be_found() {
        let (mut index, dir) = temp_index("filters");
        let entries = vec![
            resource(0x10, Some("prop_bench_01"), Some("dr")),
            resource(0x20, Some("bench"), Some("ft")),
            resource(0x30, None, None),
        ];
        index.store("levels.rpf", 1, 1, &scan(entries)).unwrap();
        index
            .store(
                "packs.rpf",
                1,
                1,
                &scan(vec![resource(0x40, Some("bench"), Some("dr"))]),
            )
            .unwrap();

        let drawables = index.search("bench type:drawable in:levels", 10).unwrap();
        let pattern = index.search("/^prop_.*\\d$/", 10).unwrap();
        let bad = index.search("/(/", 10);
        let unnamed = index.search("is:unnamed", 10).unwrap();
        let big = index.search("size:>1kb", 10).unwrap();
        let at = index.search("offset:0x20", 10).unwrap();
        let statistics = index.statistics().unwrap();
        let named = index.named(&["Drawable"]).unwrap();
        drop(index);
        std::fs::remove_dir_all(&dir).unwrap();

        assert_eq!(names(&drawables), ["prop_bench_01"]);
        assert_eq!(names(&pattern), ["prop_bench_01"]);
        assert!(bad.is_err());
        assert_eq!((unnamed.hits.len(), unnamed.hits[0].offset), (1, 0x30));
        assert!(big.hits.is_empty());
        assert_eq!(names(&at), ["bench"]);
        assert_eq!(statistics.len(), 2);
        assert_eq!(statistics[0].types.iter().map(|t| t.count).sum::<u64>(), 3);
        assert_eq!(named.len(), 2);
    }

    #[test]
    fn says_what_changed_between_two_indexes() {
        let (mut before, dir) = temp_index("before");
        let (mut after, other) = temp_index("after");
        let bigger = ArchiveEntry {
            size: 200,
            ..resource(0x20, Some("car"), Some("dr"))
        };
        let old = vec![
            resource(0x10, Some("gone"), Some("dr")),
            resource(0x20, Some("car"), Some("dr")),
            resource(0x30, Some("same"), Some("dr")),
        ];
        let new = vec![
            bigger,
            resource(0x30, Some("same"), Some("dr")),
            resource(0x40, Some("fresh"), Some("ft")),
            resource(0x50, None, None),
        ];
        before.store("levels.rpf", 1, 1, &scan(old)).unwrap();
        before
            .store("only_before.rpf", 1, 1, &scan(vec![resource(1, Some("x"), None)]))
            .unwrap();
        after.store("levels.rpf", 2, 2, &scan(new)).unwrap();
        let copy = dir.join("copy.sqlite");
        before.snapshot(&copy).unwrap();
        drop(before);
        let comparison = after.compare(&copy).unwrap();
        let again = after.compare(&copy).unwrap();
        let missing = after.compare(&dir.join("none.sqlite"));
        drop(after);
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(&other).unwrap();

        assert_eq!((comparison.added, comparison.removed, comparison.resized), (1, 1, 1));
        let of = |change| {
            comparison
                .changes
                .iter()
                .find(|c| c.change == change)
                .unwrap()
                .name
                .as_str()
        };
        assert_eq!(
            (of(Change::Added), of(Change::Removed), of(Change::Resized)),
            ("fresh", "gone", "car")
        );
        assert_eq!(comparison.archives.len(), 2);
        assert_eq!(comparison, again);
        assert!(missing.is_err());
    }

    #[test]
    fn storing_an_archive_again_replaces_its_resources() {
        let (mut index, dir) = temp_index("replace");
        index
            .store("common.rpf", 10, 1, &scan(vec![resource(0x10, Some("old_name"), None)]))
            .unwrap();
        let before = index.is_current("common.rpf", 10, 1).unwrap();
        index
            .store("common.rpf", 20, 2, &scan(vec![resource(0x10, Some("new_name"), None)]))
            .unwrap();

        let stale = index.is_current("common.rpf", 10, 1).unwrap();
        let old = index.search("old_name", 10).unwrap();
        let new = index.search("new_name", 10).unwrap();
        let status = index.status().unwrap();
        drop(index);
        std::fs::remove_dir_all(&dir).unwrap();

        assert!(before && !stale);
        assert!(old.hits.is_empty());
        assert_eq!(names(&new), ["new_name"]);
        assert_eq!(status.resources, 1);
    }
}
