//! Public metadata labels, pinned to a credited data snapshot. No guessing/search runs at runtime.
use sixng_core::{meta7a, names};
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub name: &'static str,
    pub method: &'static str,
}
impl Candidate {
    pub fn suggested(self) -> bool {
        matches!(self.method, "cracked" | "judged")
    }
    pub fn label(self) -> String {
        if self.suggested() {
            format!("{} ~", self.name)
        } else {
            self.name.into()
        }
    }
}
type Table = HashMap<(u32, &'static str), Vec<Candidate>>;
fn table() -> &'static Table {
    static TABLE: OnceLock<Table> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = Table::new();
        for line in include_str!("data/metadata-names.tsv").lines().skip(1) {
            let mut parts = line.split('\t');
            let (Some(hash), Some(name), Some(kind), Some(method)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(hash) = u32::from_str_radix(hash, 16) else {
                continue;
            };
            if name.len() > 255 || (names::joaat_exact(name) != hash && meta7a::joaat(name) != hash) {
                continue;
            }
            let values = table.entry((hash, kind)).or_default();
            if !values.iter().any(|v| v.name == name) {
                values.push(Candidate { name, method });
            }
        }
        table
    })
}
pub fn lookup(hash: u32, kind: &'static str, suggestions: bool) -> Option<Candidate> {
    let candidates = table().get(&(hash, kind))?;
    // Ambiguous names are kept unresolved rather than silently choosing the first.
    if candidates.len() != 1 {
        return None;
    }
    let candidate = candidates[0];
    (suggestions || !candidate.suggested()).then_some(candidate)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_scoped_to_their_native_role_and_suggestions_are_explicit() {
        assert_eq!(lookup(0x29c2d5d0, "field", true).unwrap().label(), "bIsBonnet ~");
        assert!(lookup(0x29c2d5d0, "struct", true).is_none());
        assert!(lookup(0x29c2d5d0, "field", false).is_none());
        assert_eq!(lookup(0xb4e0f8b0, "struct", true).unwrap().name, "ChassisHandlingData");
        assert!(lookup(0x534fbfc9, "field", true).is_none());
    }
    #[test]
    fn snapshot_is_not_silently_empty_or_replaced_with_invalid_hashes() {
        assert!(table().len() > 50_000);
        for ((hash, _), values) in table() {
            for value in values {
                assert!(names::joaat_exact(value.name) == *hash || meta7a::joaat(value.name) == *hash);
            }
        }
    }
}
