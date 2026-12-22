import { ChevronRight } from 'lucide-react';
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react';

import type { Entry } from '../lib/fs';
import { EntryIcon } from './EntryIcon';

type FolderTreeProps = {
  root: Entry;
  /** Loaded children (folders and archives) by folder path. */
  tree: Record<string, Entry[]>;
  expanded: ReadonlySet<string>;
  current: string;
  onToggle: (path: string) => void;
  onNavigate: (path: string) => void;
  onActivate: (entry: Entry) => void;
  onMenu: (entry: Entry, x: number, y: number) => void;
};

type Node = { entry: Entry; depth: number; open: boolean };

/** The rows on show, top to bottom. */
function flatten(entry: Entry, depth: number, tree: FolderTreeProps['tree'], expanded: ReadonlySet<string>): Node[] {
  const open = (entry.kind === 'folder' || entry.kind === 'archive') && expanded.has(entry.path);
  const children = open ? (tree[entry.path] ?? []) : [];
  return [{ entry, depth, open }, ...children.flatMap((child) => flatten(child, depth + 1, tree, expanded))];
}

const rowId = (path: string) => `tree:${path}`;

export function FolderTree(props: FolderTreeProps) {
  const { root, tree, expanded, current } = props;
  const nodes = useMemo(() => flatten(root, 0, tree, expanded), [root, tree, expanded]);
  /** The row the keyboard is on; follows the folder on show. */
  const [cursor, setCursor] = useState(current);
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => setCursor(current), [current]);

  const at = Math.max(
    nodes.findIndex((node) => node.entry.path === cursor),
    0,
  );
  const node = nodes[at];

  function move(index: number) {
    const next = nodes[Math.min(Math.max(index, 0), nodes.length - 1)];
    if (!next) return;
    setCursor(next.entry.path);
    host.current?.querySelector(`[id="${CSS.escape(rowId(next.entry.path))}"]`)?.scrollIntoView({ block: 'nearest' });
  }

  const activate = (entry: Entry) => (entry.kind === 'folder' ? props.onNavigate(entry.path) : props.onActivate(entry));

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>) {
    if (!node) return;
    if (event.key === 'ArrowDown') move(at + 1);
    else if (event.key === 'ArrowUp') move(at - 1);
    else if (event.key === 'Home') move(0);
    else if (event.key === 'End') move(nodes.length - 1);
    else if (event.key === 'ArrowRight') {
      if ((node.entry.kind === 'folder' || node.entry.kind === 'archive') && !node.open)
        props.onToggle(node.entry.path);
      else if (node.open) move(at + 1);
    } else if (event.key === 'ArrowLeft') {
      if (node.open) props.onToggle(node.entry.path);
      else {
        let parent = at - 1;
        while (parent > 0 && (nodes[parent]?.depth ?? 0) >= node.depth) parent -= 1;
        move(parent);
      }
    } else if (event.key === 'Enter' || event.key === ' ') activate(node.entry);
    else if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
      const row = host.current?.querySelector(`[id="${CSS.escape(rowId(node.entry.path))}"]`)?.getBoundingClientRect();
      if (row) props.onMenu(node.entry, row.left + 40, row.bottom);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  }

  return (
    <aside aria-label="Folders" className="flex w-64 shrink-0 border-r border-border bg-card">
      <div
        ref={host}
        role="tree"
        aria-label="Folders"
        tabIndex={0}
        aria-activedescendant={node ? rowId(node.entry.path) : undefined}
        onKeyDown={onKeyDown}
        className="group/tree min-w-0 flex-1 overflow-auto py-1 focus-visible:-outline-offset-2"
      >
        {nodes.map(({ entry, depth, open }) => {
          const isFolder = entry.kind === 'folder' || entry.kind === 'archive';
          const isCurrent = entry.path === current;
          return (
            <div
              key={entry.path}
              id={rowId(entry.path)}
              role="treeitem"
              aria-level={depth + 1}
              aria-expanded={isFolder ? open : undefined}
              aria-selected={isCurrent}
              onClick={() => {
                setCursor(entry.path);
                activate(entry);
              }}
              onContextMenu={(event) => {
                event.preventDefault();
                props.onMenu(entry, event.clientX, event.clientY);
              }}
              style={{ paddingLeft: depth * 14 + 4 }}
              className={`flex h-6 cursor-default items-center gap-1 pr-2 whitespace-nowrap ${
                isCurrent ? 'row-selected' : 'hover:bg-secondary'
              } ${entry.path === node?.entry.path ? 'group-focus-visible/tree:bg-muted' : ''}`}
            >
              <button
                type="button"
                tabIndex={-1}
                aria-label={open ? 'Collapse' : 'Expand'}
                onClick={(event) => {
                  event.stopPropagation();
                  if (isFolder) props.onToggle(entry.path);
                }}
                className={`grid size-4 shrink-0 place-items-center text-muted-foreground ${isFolder ? '' : 'invisible'}`}
              >
                <ChevronRight className={`size-3.5 transition-transform ${open ? 'rotate-90' : ''}`} />
              </button>
              <EntryIcon entry={entry} open={open} />
              <span className="truncate">{entry.name}</span>
            </div>
          );
        })}
      </div>
    </aside>
  );
}
