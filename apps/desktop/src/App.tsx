import { invoke } from '@tauri-apps/api/core';
import { open } from '@tauri-apps/plugin-dialog';
import { Activity, type ReactNode, useCallback, useDeferredValue, useEffect, useMemo, useRef, useState } from 'react';

import { AnimationsView } from './components/AnimationsView';
import { AudioView } from './components/AudioView';
import { CharacterPreview } from './components/CharacterPreview';
import { CharactersView } from './components/CharactersView';
import { ClothesView, GarmentPreview } from './components/ClothesView';
import { ContextMenu } from './components/ContextMenu';
import { CutscenesView } from './components/CutscenesView';
import { DocumentView, isViewable } from './components/DocumentView';
import { EditModeWarning } from './components/EditModeWarning';
import { EmptyState } from './components/EmptyState';
import { ExportDialog } from './components/ExportDialog';
import { FileList } from './components/FileList';
import { FolderTree } from './components/FolderTree';
import { HelpDialog } from './components/HelpDialog';
import { InteriorPreview } from './components/InteriorPreview';
import { InteriorsView } from './components/InteriorsView';
import { LodsView } from './components/LodsView';
import { MapView } from './components/MapView';
import { MiningView } from './components/MiningView';
import { ModsDialog } from './components/ModsDialog';
import { ModsView } from './components/ModsView';
import { OutfitEditor } from './components/OutfitEditor';
import { PropertiesPanel } from './components/PropertiesPanel';
import { ScanPanel } from './components/ScanPanel';
import { SectionTabs } from './components/SectionTabs';
import { ShadersView } from './components/ShadersView';
import { type Notice, StatusBar } from './components/StatusBar';
import { TextView } from './components/TextView';
import { type PathStep, Toolbar } from './components/Toolbar';
import { VehiclePreview } from './components/VehiclePreview';
import { VehiclesView } from './components/VehiclesView';
import { WeaponPreview } from './components/WeaponPreview';
import { WeaponsView } from './components/WeaponsView';
import { entryMenu, type MenuAt } from './lib/entryMenu';
import { formatSize } from './lib/format';
import {
  type Entry,
  isArchivePath,
  isTreeEntry,
  type Listing,
  listPath,
  onArchiveProgress,
  type ScanProgress,
} from './lib/fs';
import { GameRootContext } from './lib/gameRoot';
import {
  archiveOf,
  indexGame,
  type IndexProgress,
  type IndexStatus,
  indexStatus,
  onIndexProgress,
  searchIndex,
  stopIndex,
} from './lib/index';
import type { Interior } from './lib/map';
import { mergeModelMembers } from './lib/memberSearch';
import { findModel, modelMembers } from './lib/model';
import { isModsPath, modFileId, modsPath, modsRoot } from './lib/modExplorer';
import type { ModSelection } from './lib/mods';
import {
  type History,
  itemName,
  listOf,
  type Place,
  type Section,
  sectionOf,
  type SectionPlace,
  sectionRoot,
  upFrom,
  visit,
} from './lib/places';
import {
  resourceArchive,
  resourceListings,
  resourceParent,
  filterResources,
  type ResourceGuide,
} from './lib/resourceExplorer';
import { sectionInfo, sections } from './lib/sections';
import { useModExplorer } from './lib/useModExplorer';

type ModTarget = { key?: string; normal?: boolean; model?: string; modelSource?: { path: string; member?: string } };

const lastFolderKey = 'openvi.lastGameFolder';

function percent(done: number, total: number): string {
  return `${Math.round((done * 100) / Math.max(total, 1))}%`;
}

function describeIndexing(step: IndexProgress): string {
  if (step.count === 0) return 'Indexing: listing archives…';
  const where = `Indexing ${step.archive} (${step.position}/${step.count})`;
  if (step.phase === 'carving') return `${where} · finding resources ${percent(step.done, step.total)}`;
  if (step.phase === 'naming') return `${where} · reading names ${percent(step.done, step.total)}`;
  return where;
}

/** Whether a key press belongs to what has the focus (a text being typed, the code editor, a slider, a dialog). */
function typing(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.isContentEditable ||
      target.closest('input:not([type="checkbox"]), textarea, select, .monaco-editor, dialog, [role="menu"]') !== null)
  );
}

export function App() {
  const [root, setRoot] = useState<string | null>(null);
  const resourceFolders = useRef<Record<string, Listing>>({});
  const guideRequests = useRef(new Map<string, Promise<Record<string, Listing>>>());
  const [resourceRevision, setResourceRevision] = useState(0);
  const [editMode, setEditMode] = useState(false);
  const [editPrompt, setEditPrompt] = useState<{ target?: ModTarget; selection?: ModSelection } | null>(null);
  useEffect(() => {
    setEditMode(false);
    setEditPrompt(null);
    setMods(null);
    void invoke('mod_edit_mode', { enabled: false }).catch(() => {});
  }, [root]);
  async function changeEditMode(enabled: boolean) {
    const next = await invoke<boolean>('mod_edit_mode', { enabled });
    setEditMode(next);
    if (!next && section === 'mods' && root) void go({ kind: 'list', path: root });
  }
  const [mods, setMods] = useState<ModTarget | null>(null);
  const [modSelection, setModSelection] = useState<ModSelection | null>(null);
  const [modRevision, setModRevision] = useState(0);
  const modExplorer = useModExplorer(root, root?.split(/[\\/]/).at(-1) ?? 'Game', modRevision);
  const [pendingModView, setPendingModView] = useState<ModSelection | null>(null);
  useEffect(() => {
    if (editMode && pendingModView) {
      setModSelection(pendingModView);
      setFilter('', 'mods');
      void go(sectionRoot('mods'));
      setPendingModView(null);
    }
  }, [editMode, pendingModView]);

  useEffect(() => {
    const changed = () => setModRevision((value) => value + 1);
    window.addEventListener('openvi-mods-changed', changed);
    return () => window.removeEventListener('openvi-mods-changed', changed);
  }, []);

  useEffect(() => {
    function showImport(target: ModTarget) {
      if (editMode) setMods(target);
      else setEditPrompt({ target });
    }
    function importTexture(event: WindowEventMap['openvi-import-texture']) {
      showImport(event.detail);
    }
    function importModel(event: WindowEventMap['openvi-import-model']) {
      showImport(event.detail);
    }
    window.addEventListener('openvi-import-texture', importTexture);
    window.addEventListener('openvi-import-model', importModel);
    return () => {
      window.removeEventListener('openvi-import-texture', importTexture);
      window.removeEventListener('openvi-import-model', importModel);
    };
  }, [editMode]);
  const [savedListing, setListing] = useState<Listing | null>(null);
  const listing =
    savedListing && isModsPath(savedListing.path)
      ? (modExplorer.listings[savedListing.path] ?? modExplorer.listings[modsPath] ?? savedListing)
      : savedListing;
  const [history, setHistory] = useState<History>({ stack: [], index: -1 });
  const [tree, setTree] = useState<Record<string, Entry[]>>({});
  const [expanded, setExpanded] = useState<ReadonlySet<string>>(new Set());
  /** What is typed in the filter box, per section. */
  const [filters, setFilters] = useState<Partial<Record<Section, string>>>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  /** The archive being opened, while its listing is on its way. */
  const [opening, setOpening] = useState<string | null>(null);
  const [progress, setProgress] = useState<ScanProgress | null>(null);
  const [status, setStatus] = useState<IndexStatus | null>(null);
  /** Non-null while an indexing pass runs. */
  const [indexing, setIndexing] = useState<IndexProgress | null>(null);
  /** Sections opened since the folder was: they stay mounted, with what is selected and scrolled in them. */
  const [visited, setVisited] = useState<ReadonlySet<Section>>(new Set());
  /** A point the Map centres on when it opens (an interior shown from its section). */
  const [mapFocus, setMapFocus] = useState<{ x: number; y: number } | null>(null);
  /** The menu a right click opened. */
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [help, setHelp] = useState(false);
  /** Entries a batch export was asked for. */
  const [exporting, setExporting] = useState<Entry[] | null>(null);
  const filterBox = useRef<HTMLInputElement>(null);
  /** Only the latest navigation may show its listing: an archive scan can finish after the user moved on. */
  const latest = useRef(0);
  /** The archive being opened, for the progress listener (which outlives renders). */
  const openingRef = useRef<string | null>(null);
  /** Where one last was in each section, for its tab. */
  const lastPlaces = useRef(new Map<Section, Place>());
  /** What was selected in each list, for coming back to it. */
  const lastSelected = useRef(new Map<string, string>());

  const place = history.stack[history.index] ?? null;
  const section: Section = place ? sectionOf(place) : 'explorer';
  const filter = filters[section] ?? '';
  const setFilter = (text: string, of: Section = section) => setFilters((previous) => ({ ...previous, [of]: text }));

  function fail(error: unknown) {
    setNotice({ text: String(error), tone: 'error' });
  }

  async function explorerListing(rootPath: string, path: string): Promise<Listing> {
    if (isModsPath(path)) {
      const found = modExplorer.listings[path];
      if (!found) throw new Error('This mod folder is no longer available');
      return found;
    }
    const archive = resourceArchive(path) ?? (isArchivePath(path) ? path : null);
    if (!archive) return listPath(rootPath, path);
    if (resourceFolders.current[path]) return resourceFolders.current[path];
    const key = `${rootPath}\0${archive}`;
    let request = guideRequests.current.get(key);
    if (!request) {
      request = (async () => {
        const source = await listPath(rootPath, archive);
        let guide: ResourceGuide = { labels: [] };
        try {
          guide = await invoke<ResourceGuide>('archive_guide', { root: rootPath, path: archive });
        } catch (error) {
          console.warn('Content labels unavailable; keeping all native resources accessible', error);
        }
        const folders = resourceListings(source, guide);
        Object.assign(resourceFolders.current, folders);
        setResourceRevision((value) => value + 1);
        return folders;
      })();
      guideRequests.current.set(key, request);
      void request.catch(() => guideRequests.current.delete(key));
    }
    const found = (await request)[path];
    if (!found) throw new Error('This resource folder is no longer available');
    return found;
  }

  /** Lists a folder or an archive; null when it failed, undefined when a later navigation superseded it. */
  async function load(rootPath: string, path: string): Promise<Listing | null | undefined> {
    const ticket = ++latest.current;
    const archive = isArchivePath(path) || resourceArchive(path) !== null;
    openingRef.current = archive ? (resourceArchive(path) ?? path) : null;
    setOpening(openingRef.current);
    setProgress(null);
    try {
      const next = await explorerListing(rootPath, path);
      // Opening an archive also stores it in the index.
      if (archive) void refreshStatus(rootPath);
      return ticket === latest.current ? next : undefined;
    } catch (failure) {
      if (ticket !== latest.current) return undefined;
      fail(failure);
      return null;
    } finally {
      if (ticket === latest.current) {
        openingRef.current = null;
        setOpening(null);
      }
    }
  }

  async function refreshStatus(rootPath: string) {
    try {
      setStatus(await indexStatus(rootPath));
    } catch {
      setStatus(null);
    }
  }

  /** Shows `next` in the list, with `select` (or what was selected there) selected, its ancestors open in the tree. */
  function show(next: Listing, select: string | null) {
    setListing(next);
    setTree((previous) => ({ ...previous, [next.path]: next.entries.filter(isTreeEntry) }));
    setExpanded((previous) => new Set([...previous, ...next.crumbs.map((crumb) => crumb.path)]));
    setSelected(select ?? lastSelected.current.get(next.path) ?? null);
    setFilter('', 'explorer');
    setNotice(null);
  }

  /** Makes what `target` rests on ready; false when it could not be (or a later navigation won). */
  async function prepare(target: Place, select: string | null = null): Promise<boolean> {
    if (target.kind === 'section' && target.section === 'mods' && !editMode) return false;
    const list = listOf(target);
    if (!root || list?.kind !== 'list') {
      // Nothing to list, but a scan under way must not bring its archive back over this place.
      latest.current += 1;
      openingRef.current = null;
      setOpening(null);
      return true;
    }
    if (list.path === listing?.path) {
      latest.current += 1;
      openingRef.current = null;
      setOpening(null);
      if (select) setSelected(select);
      return true;
    }
    const next = await load(root, list.path);
    if (!next) return false;
    show(next, select);
    return true;
  }

  /** Remembers where one is, so its section's tab leads back here. */
  function remember(target: Place) {
    lastPlaces.current.set(sectionOf(target), target);
    if (target.kind === 'section') setVisited((previous) => new Set(previous).add(target.section));
  }

  async function go(target: Place, select: string | null = null) {
    if (!(await prepare(target, select))) return;
    remember(target);
    setHistory((previous) => visit(previous, target));
  }

  async function travel(step: -1 | 1) {
    const target = history.stack[history.index + step];
    if (!target) return;
    const index = history.index + step;
    if (!(await prepare(target))) return;
    remember(target);
    setHistory((previous) => ({ ...previous, index }));
  }

  function select(path: string) {
    setSelected(path);
    if (listing) lastSelected.current.set(listing.path, path);
  }

  async function openGameFolder(path: string) {
    const next = await load(path, path);
    // Only a folder that cannot be listed is forgotten, not one another navigation overtook.
    if (next === null) localStorage.removeItem(lastFolderKey);
    if (!next) return;
    localStorage.setItem(lastFolderKey, next.path);
    if (root && root !== next.path) {
      resourceFolders.current = {};
      guideRequests.current.clear();
      setResourceRevision((value) => value + 1);
    }
    lastPlaces.current.clear();
    lastSelected.current.clear();
    setRoot(next.path);
    setTree({});
    setExpanded(new Set());
    setVisited(new Set());
    setFilters({});
    setMapFocus(null);
    show(next, null);
    const first: Place = { kind: 'list', path: next.path };
    lastPlaces.current.set('explorer', first);
    setHistory({ stack: [first], index: 0 });
    void refreshStatus(next.path);
  }

  async function chooseGameFolder() {
    const path = await open({ directory: true, title: 'Open game folder' });
    if (typeof path === 'string') await openGameFolder(path);
  }

  function openSection(next: Section) {
    if (next === section) return;
    const last = lastPlaces.current.get(next);
    if (last) void go(last);
    else if (next !== 'explorer') void go(sectionRoot(next));
  }

  async function toggleFolder(path: string) {
    if (!root) return;
    if (expanded.has(path)) {
      setExpanded((previous) => new Set([...previous].filter((open) => open !== path)));
      return;
    }
    if (!tree[path]) {
      // Expanding a folder or archive must not cancel a navigation under way.
      let next: Listing;
      try {
        const found = await explorerListing(root, path);
        next = found;
      } catch (failure) {
        fail(failure);
        return;
      }
      setTree((previous) => ({ ...previous, [path]: next.entries.filter(isTreeEntry) }));
    }
    setExpanded((previous) => new Set(previous).add(path));
  }

  async function runSearch(text: string) {
    const query = text.trim();
    if (!root || !query) return;
    try {
      if (/^[a-z0-9_]+$/i.test(query) && /(?:^|_)(?:s?lod)[0-9]*(?:_|$)/i.test(query)) {
        const found = await findModel(root, query);
        if (found) {
          setSelected(null);
          setFilter(query, 'lods');
          setNotice(null);
          await go(sectionRoot('lods'));
          return;
        }
      }
      const view = await searchIndex(root, query);
      const aliases = filterResources(
        null,
        resourceFolders.current,
        Object.values(resourceFolders.current).flatMap((folder) =>
          folder.entries.filter((entry) => entry.kind === 'resource'),
        ),
        query,
      );
      const byPath = new Map(view.entries.map((entry) => [entry.path, entry]));
      for (const entry of aliases) byPath.set(entry.path, { ...entry, location: archiveOf(entry.path) });
      view.entries = [...byPath.values()];
      if (/^[a-z0-9_. -]+$/i.test(query)) {
        const members = await modelMembers(root, query);
        view.entries = mergeModelMembers(view.entries, members.models);
        view.truncated ||= members.total > members.models.length || members.unavailable.length > 0;
      }
      setSelected(null);
      setFilter(query, 'explorer');
      await go({ kind: 'search', query, ...view });
      if (view.truncated) {
        const count = view.entries.length.toLocaleString('en-US');
        setNotice({ text: `Showing the first ${count} matches; refine the search.`, tone: 'info' });
      } else {
        setNotice(null);
      }
    } catch (failure) {
      fail(failure);
    }
  }

  async function openMapModel(name: string) {
    if (!root) return;
    setNotice({ text: 'Finding the model and its grouped members…', tone: 'info' });
    try {
      const found = await findModel(root, name);
      if (!found) {
        await runSearch(name);
        return;
      }
      setNotice(null);
      if (/_s?lod/i.test(found.entry.name)) {
        setFilter(name, 'lods');
        await go({ kind: 'section', section: 'lods', item: found });
        return;
      }
      await go({
        kind: 'viewer',
        entry: found.entry,
        from: { kind: 'list', path: archiveOf(found.entry.path) },
        member: found.member ?? undefined,
        container: found.container ?? undefined,
        materials: true,
      });
    } catch (failure) {
      fail(failure);
    }
  }

  async function runIndex() {
    if (!root || indexing) return;
    setIndexing({ archive: '', position: 0, count: 0, phase: null, done: 0, total: 0 });
    setNotice(null);
    try {
      const report = await indexGame(root);
      const parts = [
        `${report.stopped ? 'Indexing stopped' : 'Index up to date'}: ${report.indexed} archive${report.indexed === 1 ? '' : 's'} scanned`,
        `${report.unchanged} unchanged`,
      ];
      if (report.failed.length > 0) parts.push(`${report.failed.length} failed: ${report.failed.join('; ')}`);
      setNotice({ text: parts.join(', '), tone: report.failed.length > 0 ? 'error' : 'info' });
    } catch (failure) {
      fail(failure);
    } finally {
      setIndexing(null);
      void refreshStatus(root);
    }
  }

  /** Shows an entry on its own, over the list it is in. */
  function view(entry: Entry, materials = false) {
    const parent = resourceParent(resourceFolders.current, entry.path);
    const from = parent ? { kind: 'list' as const, path: parent } : place && listOf(place);
    if (!from) return;
    select(entry.path);
    void go({
      kind: 'viewer',
      entry: { ...entry, path: entry.resourcePath ?? entry.path },
      from,
      materials: materials || !!entry.modelMember,
      member: entry.modelMember,
      container: entry.modelContainer,
    });
  }

  function openModAsset(id: string) {
    const selection = { id, runner: modExplorer.runner };
    if (editMode) {
      setModSelection(selection);
      setFilter('', 'mods');
      void go(sectionRoot('mods'));
    } else setEditPrompt({ selection });
  }
  function activate(entry: Entry) {
    const modId = modFileId(entry.path);
    if (modId) {
      openModAsset(modId);
      return;
    }
    if (entry.modelMember) {
      if (!/_s?lod/i.test(entry.name)) {
        view(entry, true);
        return;
      }
      void go({
        kind: 'section',
        section: 'lods',
        item: {
          entry: { ...entry, path: entry.resourcePath ?? entry.path },
          member: entry.modelMember,
          container: entry.modelContainer ?? null,
        },
      });
      return;
    }
    if (entry.kind === 'folder' || entry.kind === 'archive') {
      void go({ kind: 'list', path: entry.path });
    } else if (entry.location !== undefined) {
      void (async () => {
        if (!root) return;
        try {
          await explorerListing(root, archiveOf(entry.path));
          const parent = resourceParent(resourceFolders.current, entry.path) ?? archiveOf(entry.path);
          await go({ kind: 'list', path: parent }, entry.path);
        } catch (error) {
          fail(error);
        }
      })();
    } else if (isViewable(entry)) {
      view(entry);
    } else if (entry.kind === 'resource') {
      // The properties panel shows the selected resource.
      select(entry.path);
    }
  }

  function openMenu(entry: Entry, x: number, y: number) {
    if (isModsPath(entry.path)) {
      setMenu({
        x,
        y,
        items: [{ label: entry.kind === 'folder' ? 'Open folder' : 'View imported asset', run: () => activate(entry) }],
      });
      return;
    }
    const opens = entry.kind === 'folder' || entry.kind === 'archive' || entry.location !== undefined;
    const items = entryMenu(entry, {
      open: opens || isViewable(entry) ? () => activate(entry) : null,
      search: (query) => void runSearch(query),
      exportAll: entry.kind === 'resource' && !entry.modelMember ? () => setExporting(visible) : null,
    });
    setMenu({ x, y, items });
  }

  // Monaco and three.js are split out and loaded on first use; fetch them once the app has settled, so the first
  // document or model opens without waiting for them.
  useEffect(() => {
    const timer = window.setTimeout(() => {
      void import('./lib/monaco');
      void import('./lib/scene');
    }, 1500);
    return () => window.clearTimeout(timer);
  }, []);

  // Reopen the folder from the last session; the backend refuses it if it is gone.
  useEffect(() => {
    const last = localStorage.getItem(lastFolderKey);
    if (last) void openGameFolder(last);
  }, []);

  useEffect(() => {
    // A scan cannot be stopped: one left behind by a newer navigation keeps reporting, and only the archive
    // being opened may drive the scan panel.
    const archive = onArchiveProgress((step) => {
      if (step.archive === openingRef.current) setProgress(step);
    });
    const index = onIndexProgress(setIndexing);
    return () => {
      void archive.then((stop) => stop());
      void index.then((stop) => stop());
    };
  }, []);

  const list = place ? listOf(place) : null;
  const baseEntries = list?.kind === 'search' ? list.entries : listing?.entries;
  const entries =
    baseEntries && list?.kind !== 'search' && listing?.path === root
      ? [...baseEntries, modsRoot(modExplorer.entries.length)]
      : baseEntries;
  // Typing stays quick over hundreds of thousands of entries: the list follows when it can.
  const needle = useDeferredValue(list?.kind === 'search' && filter.trim() === list.query ? '' : filter);
  const visible = useMemo(() => {
    return filterResources(listing, resourceFolders.current, entries ?? [], needle);
  }, [entries, needle, listing, resourceRevision]);

  const explorerTree = { ...tree };
  for (const [path, next] of Object.entries(resourceFolders.current))
    explorerTree[path] = next.entries.filter(isTreeEntry);
  if (root) explorerTree[root] = [...(tree[root] ?? []), modsRoot(modExplorer.entries.length)];
  for (const [path, next] of Object.entries(modExplorer.listings))
    explorerTree[path] = next.entries.filter(isTreeEntry);
  const rootCrumb = listing?.crumbs[0];
  const parent = listing?.crumbs.at(-2)?.path ?? null;
  const selectedEntry = section === 'explorer' ? visible.find((entry) => entry.path === selected) : undefined;

  let up: Place | null = null;
  if (place?.kind === 'search' && listing) up = { kind: 'list', path: listing.path };
  else if (place) up = upFrom(place, parent, lastPlaces.current.get('explorer') ?? null);
  const goUp = () => {
    if (up) void go(up);
  };

  // The path bar: the folders down to the list, or the section, then what is open on its own.
  const steps: PathStep[] = [];
  const step = (target: Place, name: string, title: string) =>
    steps.push({ key: `${steps.length}:${title}`, name, title, onSelect: () => void go(target) });
  if (place && rootCrumb) {
    if (place.kind === 'section') {
      step({ kind: 'list', path: rootCrumb.path }, rootCrumb.name, rootCrumb.path);
      step(sectionRoot(place.section), sectionInfo(place.section).label, sectionInfo(place.section).hint);
      const name = itemName(place);
      if (name !== null) step(place, name, name);
    } else if (list?.kind === 'search') {
      step({ kind: 'list', path: rootCrumb.path }, rootCrumb.name, rootCrumb.path);
      step(list, `Search “${list.query}”`, 'Search results');
    } else {
      for (const crumb of listing.crumbs) step({ kind: 'list', path: crumb.path }, crumb.name, crumb.path);
    }
    if (place.kind === 'viewer') step(place, place.entry.name, place.entry.path);
    // Where one already is leads nowhere.
    const last = steps.at(-1);
    if (last) last.onSelect = null;
  }

  // Shortcuts of the whole window; the handlers change at every render, the listener does not.
  const onKey = useRef<(event: globalThis.KeyboardEvent) => void>(() => undefined);
  onKey.current = (event) => {
    const command = event.ctrlKey || event.metaKey;
    const inEditor = event.target instanceof HTMLElement && event.target.closest('.monaco-editor') !== null;
    const run = (action: () => void) => {
      event.preventDefault();
      action();
    };
    if (event.key === 'F1') run(() => setHelp(true));
    else if (command && event.key.toLowerCase() === 'o') run(() => void chooseGameFolder());
    else if (!root || help) return;
    else if (command && event.key.toLowerCase() === 'f' && !inEditor) run(() => filterBox.current?.select());
    else if (command && !event.altKey && /^\d$/.test(event.key)) {
      const target = sections[event.key === '0' ? 9 : Number(event.key) - 1];
      if (target) run(() => openSection(target.id));
    } else if (event.altKey && event.key === 'ArrowLeft') run(() => void travel(-1));
    else if (event.altKey && event.key === 'ArrowRight') run(() => void travel(1));
    else if (event.altKey && event.key === 'ArrowUp') run(goUp);
    else if (typing(event.target)) return;
    else if (event.key === '/') run(() => filterBox.current?.select());
    else if (event.key === '?') run(() => setHelp(true));
    else if (event.key === 'Escape') {
      const open = place?.kind === 'viewer' || (place?.kind === 'section' && place.item !== null);
      if (open) run(goUp);
      else if (filter) run(() => setFilter(''));
    }
  };
  useEffect(() => {
    const listener = (event: globalThis.KeyboardEvent) => onKey.current(event);
    // The mouse's Back and Forward buttons.
    const buttons = (event: MouseEvent) => {
      if (event.button === 3) void travelRef.current(-1);
      else if (event.button === 4) void travelRef.current(1);
    };
    window.addEventListener('keydown', listener);
    window.addEventListener('mouseup', buttons);
    return () => {
      window.removeEventListener('keydown', listener);
      window.removeEventListener('mouseup', buttons);
    };
  }, []);
  const travelRef = useRef(travel);
  travelRef.current = travel;

  let indexText: string | null = null;
  if (indexing) indexText = describeIndexing(indexing);
  else if (status) {
    indexText = `${status.archives.toLocaleString('en-US')} archive${status.archives === 1 ? '' : 's'} indexed · ${status.named.toLocaleString('en-US')} names`;
  }
  let indexLabel: string | null = null;
  if (root) indexLabel = indexing ? `Indexing ${indexing.position}/${indexing.count}` : 'Index';

  let shown: string | null = null;
  if (section === 'explorer' && listing && place?.kind !== 'viewer') {
    const total = entries?.length ?? 0;
    const count = visible.length.toLocaleString('en-US');
    shown = visible.length === total ? count : `${count} of ${total.toLocaleString('en-US')}`;
    shown += total === 1 ? ' item' : ' items';
  }

  let empty = 'This folder is empty.';
  if (needle.trim())
    empty = `Nothing here has “${needle.trim()}” in its name. Search all looks in every indexed archive.`;
  else if (list?.kind === 'search') {
    empty = status?.archives
      ? `No indexed resource has “${list.query}” in its name. Index scans the archives not indexed yet.`
      : 'The index is empty: click Index to scan every archive, or open archives one by one.';
  } else if (list && isArchivePath(list.path)) empty = 'No resource was found in this archive.';

  const inSection = place?.kind === 'section' ? place : null;
  const openItem = (item: SectionPlace) => void go(item);

  function showInterior(interior: Interior) {
    setMapFocus({ x: interior.position[0], y: interior.position[1] });
    setFilter('', 'map');
    void go(sectionRoot('map'));
  }

  /** The page of each section (its items are shown over it). */
  function page(id: Section): ReactNode {
    if (!root) return null;
    const own = filters[id] ?? '';
    switch (id) {
      case 'mods':
        return editMode ? (
          <ModsView
            game={root}
            filter={own}
            requested={modSelection}
            revision={modRevision}
            editMode={editMode}
            onManage={() => setMods({})}
          />
        ) : null;
      case 'vehicles':
        return (
          <VehiclesView
            root={root}
            filter={own}
            onOpen={(item) => openItem({ kind: 'section', section: 'vehicles', item })}
          />
        );
      case 'characters':
        return (
          <CharactersView
            root={root}
            filter={own}
            onOpen={(item) => openItem({ kind: 'section', section: 'characters', item })}
          />
        );
      case 'clothes':
        return (
          <ClothesView
            root={root}
            filter={own}
            onOpen={(item) => openItem({ kind: 'section', section: 'clothes', item })}
          />
        );
      case 'weapons':
        return (
          <WeaponsView
            root={root}
            filter={own}
            onOpen={(item) => openItem({ kind: 'section', section: 'weapons', item })}
          />
        );
      case 'animations':
        return <AnimationsView root={root} filter={own} />;
      case 'cutscenes':
        return <CutscenesView root={root} filter={own} />;
      case 'audio':
        return <AudioView root={root} filter={own} />;
      case 'text':
        return <TextView root={root} filter={own} />;
      case 'shaders':
        return <ShadersView root={root} filter={own} />;
      case 'map':
        return (
          <MapView
            editMode={editMode}
            modRevision={modRevision}
            root={root}
            active={!opening && section === 'map'}
            filter={own}
            focus={mapFocus}
            onFind={(model) => void openMapModel(model)}
          />
        );
      case 'interiors':
        return (
          <InteriorsView
            root={root}
            filter={own}
            onOpen={(item) => openItem({ kind: 'section', section: 'interiors', item })}
            onShow={showInterior}
          />
        );
      case 'lods':
        return (
          <LodsView root={root} filter={own} onOpen={(item) => openItem({ kind: 'section', section: 'lods', item })} />
        );
      case 'mining':
        return <MiningView root={root} filter={own} onOpen={activate} onSearch={(query) => void runSearch(query)} />;
      default:
        return null;
    }
  }

  /** The item open on its own in a section. */
  function item(open: SectionPlace): ReactNode {
    if (!root || !open.item) return null;
    if (open.section === 'vehicles') {
      return <VehiclePreview root={root} vehicle={open.item} onFind={(model) => void runSearch(model)} />;
    }
    if (open.section === 'characters') {
      return open.item.kind === 'animal' ? (
        <CharacterPreview root={root} character={open.item} />
      ) : (
        <OutfitEditor root={root} character={open.item} />
      );
    }
    if (open.section === 'lods')
      return (
        <DocumentView
          root={root}
          entry={open.item.entry}
          member={open.item.member ?? undefined}
          container={open.item.container ?? undefined}
          initialMaterials
        />
      );
    if (open.section === 'clothes') return <GarmentPreview root={root} garment={open.item} />;
    if (open.section === 'interiors') {
      return <InteriorPreview root={root} interior={open.item} onShow={showInterior} />;
    }
    return <WeaponPreview root={root} weapon={open.item} />;
  }

  return (
    <GameRootContext.Provider value={root}>
      <div className="flex h-full flex-col">
        <div className="h-0.5 shrink-0 bg-accent-gradient" />
        <Toolbar
          steps={steps}
          filter={filter}
          filterHint={sectionInfo(section).filter}
          filterRef={filterBox}
          canBack={history.index > 0}
          canForward={history.index < history.stack.length - 1}
          canUp={up !== null}
          onBack={() => void travel(-1)}
          onForward={() => void travel(1)}
          onUp={goUp}
          onFilter={setFilter}
          onSearch={root && section === 'explorer' ? () => void runSearch(filter) : null}
          onOpenFolder={() => void chooseGameFolder()}
          indexLabel={indexLabel}
          indexing={indexing !== null}
          onIndex={() => void runIndex()}
          onStopIndex={() => void stopIndex()}
          onHelp={() => setHelp(true)}
          editMode={editMode}
          onMods={root ? () => (editMode ? setMods({}) : setEditPrompt({})) : null}
        />
        {root && <SectionTabs current={section} onSelect={openSection} editMode={editMode} />}
        {root && listing && rootCrumb && place ? (
          <div className="flex min-h-0 flex-1">
            {/* The folder tree belongs to the explorer; the sections take the whole width. */}
            {section === 'explorer' && (
              <FolderTree
                root={{ name: rootCrumb.name, path: rootCrumb.path, kind: 'folder', size: 0, items: null }}
                tree={explorerTree}
                expanded={expanded}
                current={opening ?? (list?.kind === 'search' ? '' : listing.path)}
                onToggle={(path) => void toggleFolder(path)}
                onNavigate={(path) => void go({ kind: 'list', path })}
                onActivate={activate}
                onMenu={openMenu}
              />
            )}
            {opening && (
              <ScanPanel
                name={opening.split(/[\\/]/).at(-1) ?? opening}
                progress={progress?.archive === opening ? progress : null}
              />
            )}
            {!opening && place.kind === 'viewer' && (
              <DocumentView
                root={root}
                entry={place.entry}
                member={place.member}
                container={place.container}
                initialMaterials={place.materials}
              />
            )}
            {/* Sections stay mounted once opened: what is selected and scrolled in them is there when one comes back. */}
            {sections.map(({ id }) => {
              if (!visited.has(id)) return null;
              if (id === 'map') {
                // Activity tears down effects while hidden, which would destroy the loaded WebGL world.
                return (
                  <div
                    key={`${root}:${id}`}
                    className={!opening && section === id ? 'flex min-w-0 flex-1' : 'hidden'}
                    inert={!!opening || section !== id}
                  >
                    {page(id)}
                  </div>
                );
              }
              return (
                <Activity
                  key={`${root}:${id}`}
                  mode={!opening && section === id && !inSection?.item ? 'visible' : 'hidden'}
                >
                  {page(id)}
                </Activity>
              );
            })}
            {!opening && inSection?.item && item(inSection)}
            {!opening && section === 'explorer' && place.kind !== 'viewer' && (
              <FileList
                entries={visible}
                selected={selected}
                onSelect={select}
                onActivate={activate}
                onUp={goUp}
                empty={empty}
                onMenu={openMenu}
              />
            )}
            {!opening && section === 'explorer' && isModsPath(listing.path) && modExplorer.error && (
              <p role="alert" className="p-3 text-xs text-destructive">
                {modExplorer.error}
              </p>
            )}
            {!opening && section === 'explorer' && listing.path === modsPath && !modExplorer.runner && (
              <p className="p-3 text-xs text-muted-foreground">
                Enable Edit Mode and choose your runtime in Mods to browse installed imports.
              </p>
            )}
            {!opening && place.kind !== 'viewer' && selectedEntry && isModsPath(selectedEntry.path) && (
              <aside
                aria-label="Mod file properties"
                className="w-72 shrink-0 space-y-3 border-l border-border bg-card p-4 text-xs"
              >
                <h2 className="font-semibold">{selectedEntry.name}</h2>
                <p className="text-muted-foreground">
                  {selectedEntry.typeName ?? `${selectedEntry.items ?? 0} items`} · {formatSize(selectedEntry.size)}
                </p>
                <button
                  type="button"
                  onClick={() => activate(selectedEntry)}
                  className="rounded-sm border border-border px-3 py-2 hover:bg-muted"
                >
                  {selectedEntry.kind === 'folder' ? 'Open folder' : 'View imported asset'}
                </button>
                {selectedEntry.kind !== 'folder' && (
                  <p className="text-muted-foreground">
                    Opens the imported asset in Mod Viewer. Edit Mode is required.
                  </p>
                )}
              </aside>
            )}
            {!opening && place.kind !== 'viewer' && selectedEntry && !isModsPath(selectedEntry.path) && (
              <PropertiesPanel
                root={root}
                entry={selectedEntry}
                onOpen={(entry) => {
                  // The pane's Open shows the item itself, a search result included; folders and archives open as lists.
                  if (isViewable(entry)) view(entry);
                  else activate(entry);
                }}
              />
            )}
          </div>
        ) : (
          <EmptyState error={notice?.tone === 'error' ? notice.text : null} onOpen={() => void chooseGameFolder()} />
        )}
        <StatusBar
          shown={shown}
          onExport={
            section === 'explorer' && place?.kind !== 'viewer' && visible.some((entry) => entry.kind === 'resource')
              ? () => setExporting(visible)
              : null
          }
          notice={listing ? notice : null}
          onDismiss={() => setNotice(null)}
          index={indexText}
        />
        {menu && <ContextMenu menu={menu} onClose={closeMenu} />}
        {exporting && root && <ExportDialog root={root} entries={exporting} onClose={() => setExporting(null)} />}
        {editPrompt && root && (
          <EditModeWarning
            onCancel={() => setEditPrompt(null)}
            onContinue={async () => {
              await changeEditMode(true);
              const target = editPrompt.target;
              setEditPrompt(null);
              if (target) setMods(target);
              if (editPrompt.selection) setPendingModView(editPrompt.selection);
            }}
          />
        )}
        {mods && root && (
          <ModsDialog
            game={root}
            editMode={editMode}
            onEditMode={changeEditMode}
            initialKey={mods.key}
            initialNormal={mods.normal}
            initialModel={mods.model}
            modelSource={mods.modelSource}
            onPreview={(selection) => {
              setModSelection(selection);
              setModRevision((value) => value + 1);
              setMods(null);
              openSection('mods');
            }}
            onClose={() => {
              setMods(null);
              setModRevision((value) => value + 1);
            }}
          />
        )}
        {help && <HelpDialog root={root} onClose={() => setHelp(false)} />}
      </div>
    </GameRootContext.Provider>
  );
}
