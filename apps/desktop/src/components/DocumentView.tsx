import { Binary, Maximize2, Minimize2, WrapText, Wand2 } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';

import { fileImage, filePreview, resourceImage } from '../lib/document';
import type { Entry } from '../lib/fs';
import { modelGroupMembers, modelPreview } from '../lib/model';
import { canPrettify, languageOf, prettify } from '../lib/prettify';
import { metadataPreview, objectPreview, textPreview } from '../lib/resource';
import { CodeView } from './CodeView';
import { ErrorPanel } from './ErrorPanel';
import { HexView } from './HexView';
import { MetadataView } from './MetadataView';
import { ModelView } from './ModelView';
import { CodeSkeleton } from './skeleton';
import { TextureView } from './TextureView';

type Content =
  | { type: 'text'; text: string; truncated: boolean }
  | { type: 'image'; url: string }
  | { type: 'model'; path: string; note: string | null }
  | { type: 'textures' }
  | { type: 'bytes' };

type Loaded = { state: 'loading' } | { state: 'ready'; content: Content } | { state: 'failed'; error: string };

/** Resource types the document view shows as text, and as 3D models. */
export const TEXT_TYPES: ReadonlySet<string> = new Set(['XML Document', 'Text']);
export const MODEL_TYPES: ReadonlySet<string> = new Set(['Drawable', 'Fragment', 'Drawable Dictionary']);

/** Self-describing metadata, shown as JSON or XML; texture dictionaries; objects that may be a collision. */
export const METADATA_TYPES: ReadonlySet<string> = new Set(['Metadata', 'PSO Metadata', 'Binary XML']);
const OBJECT_TYPE = 'RAGE Object';

/** Whether {@link DocumentView} can open `entry`. */
export function isViewable(entry: Entry): boolean {
  return entry.kind === 'file' || entry.kind === 'resource';
}

async function load(root: string, entry: Entry, member?: string): Promise<Content> {
  if (entry.kind === 'resource') {
    if (entry.typeName === 'PNG Image') return { type: 'image', url: await resourceImage(root, entry.path) };
    const type = entry.typeName ?? '';
    if (MODEL_TYPES.has(type)) return { type: 'model', path: await modelPreview(root, entry.path, member), note: null };
    if (type === 'Texture Dictionary') return { type: 'textures' };
    if (METADATA_TYPES.has(type)) return { type: 'text', ...(await metadataPreview(root, entry.path)) };
    if (type === OBJECT_TYPE) {
      const object = await objectPreview(root, entry.path);
      return object ? { type: 'model', path: object.glb, note: object.kind } : { type: 'bytes' };
    }
    if (!TEXT_TYPES.has(type)) return { type: 'bytes' };
    const preview = await textPreview(root, entry.path);
    return { type: 'text', ...preview };
  }
  const preview = await filePreview(root, entry.path);
  if (preview.kind === 'text') return { type: 'text', text: preview.text, truncated: preview.truncated };
  if (preview.kind === 'image') return { type: 'image', url: await fileImage(root, entry.path, preview.mime) };
  return { type: 'bytes' };
}

/** A file or a resource opened in place of the list: text in Monaco, images on a checkerboard, models in 3D. */
export function DocumentView(props: Parameters<typeof StandardDocumentView>[0]) {
  if (props.entry.kind === 'resource' && ['Metadata', 'PSO Metadata'].includes(props.entry.typeName ?? ''))
    return <MetadataView key={props.entry.path} root={props.root} entry={props.entry} />;
  return <StandardDocumentView {...props} />;
}

function StandardDocumentView({
  root,
  entry,
  member,
  container,
  initialMaterials = false,
}: {
  root: string;
  entry: Entry;
  member?: string;
  container?: string;
  initialMaterials?: boolean;
}) {
  const selectionKey = `${entry.path}\0${member ?? ''}`;
  const [selection, setSelection] = useState({ key: selectionKey, name: member ?? '' });
  const activeMember = selection.key === selectionKey ? selection.name || undefined : member;
  const [groupNames, setGroupNames] = useState<string[]>([]);
  const [groupReady, setGroupReady] = useState(false);
  useEffect(() => {
    let current = true;
    setGroupNames([]);
    setGroupReady(false);
    if (entry.kind !== 'resource' || !MODEL_TYPES.has(entry.typeName ?? '')) {
      setGroupReady(true);
      return;
    }
    modelGroupMembers(root, entry.path).then(
      (names) => {
        if (current) {
          setGroupNames(names);
          setGroupReady(true);
        }
      },
      () => {
        if (current) setGroupNames([]);
      },
    );
    return () => {
      current = false;
    };
  }, [root, entry.path, entry.kind, entry.typeName]);
  const [loaded, setLoaded] = useState<Loaded>({ state: 'loading' });
  const [wrap, setWrap] = useState(false);
  const [pretty, setPretty] = useState(false);
  const [prettifyError, setPrettifyError] = useState<string | null>(null);
  const [actualSize, setActualSize] = useState(false);
  /** The bytes in place of what they mean. */
  const [raw, setRaw] = useState(false);

  useEffect(() => {
    let current = true;
    let url: string | null = null;
    setLoaded({ state: 'loading' });
    setPretty(false);
    setRaw(false);
    setPrettifyError(null);
    load(root, entry, activeMember).then(
      (content) => {
        if (content.type === 'image') url = content.url;
        if (current) setLoaded({ state: 'ready', content });
        else if (url) URL.revokeObjectURL(url);
      },
      (error: unknown) => current && setLoaded({ state: 'failed', error: String(error) }),
    );
    return () => {
      current = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [root, entry.path, activeMember]);

  const text = loaded.state === 'ready' && loaded.content.type === 'text' ? loaded.content : null;
  const language = useMemo(() => (text ? languageOf(entry.name, text.text) : 'plaintext'), [text, entry.name]);
  const shown = useMemo(() => {
    if (!text || !pretty) return text?.text ?? '';
    try {
      return prettify(text.text, language);
    } catch {
      return text.text;
    }
  }, [text, pretty, language]);

  const hexButton = <ViewButton icon={Binary} label="Hex" active={raw} onClick={() => setRaw(!raw)} />;
  if (loaded.state === 'ready' && loaded.content.type === 'model' && !raw) {
    const { path, note } = loaded.content;
    let sourceNote: string | null = null;
    if (activeMember)
      sourceNote = `Grouped model inside ${container ?? entry.name}. Materials and exports belong to this member.`;
    else if (groupNames.length > 0)
      sourceNote =
        'Combined local origins, with each model’s own materials. Select an individual model to export or import its replacement.';
    return (
      <ModelView
        path={path}
        title={activeMember ?? (note ? `${entry.name} · ${note}` : (container ?? entry.name))}
        actions={
          <>
            {groupNames.length > 0 && (
              <select
                aria-label="Model member"
                title="Open one model with its own materials and texture exports"
                value={activeMember ?? ''}
                onChange={(event) => setSelection({ key: selectionKey, name: event.target.value })}
                className="h-6 max-w-80 rounded-sm border border-input bg-background px-1 text-xs"
              >
                <option value="">All {groupNames.length} models</option>
                {groupNames.map((name) => (
                  <option key={name} value={name}>
                    {name}
                  </option>
                ))}
              </select>
            )}
            {!activeMember && hexButton}
          </>
        }
        importSource={{ path: entry.path, member: activeMember }}
        initialMaterials={initialMaterials}
        allowModelImport={groupReady && (Boolean(activeMember) || groupNames.length === 0)}
        sourceNote={sourceNote}
      />
    );
  }
  if (loaded.state === 'ready' && loaded.content.type === 'textures' && !raw) {
    return <TextureView root={root} entry={entry} actions={hexButton} />;
  }
  const bytes = raw || (loaded.state === 'ready' && loaded.content.type === 'bytes');

  function togglePretty() {
    if (!text) return;
    if (!pretty) {
      try {
        prettify(text.text, language);
        setPrettifyError(null);
      } catch (error) {
        setPrettifyError(`Cannot format: ${String(error)}`);
        return;
      }
    }
    setPretty(!pretty);
  }

  return (
    <main aria-label={entry.name} className="flex min-w-0 flex-1 flex-col">
      <div className="flex h-8 shrink-0 items-center gap-2 border-b border-border bg-card px-3 text-xs text-muted-foreground">
        <span className="truncate text-foreground">{entry.name}</span>
        {text && !raw && (
          <>
            <span className="rounded-sm bg-muted px-1.5 py-0.5 font-mono text-xs">{language}</span>
            <span className="font-mono tabular-nums">{text.text.split('\n').length.toLocaleString('en-US')} lines</span>
            {text.truncated && <span className="text-warning">first 8 MB only</span>}
            {prettifyError && <span className="truncate text-destructive">{prettifyError}</span>}
            <span className="ml-auto flex items-center gap-1">
              {hexButton}
              {canPrettify(language) && (
                <ViewButton icon={Wand2} label="Format" active={pretty} onClick={togglePretty} />
              )}
              <ViewButton icon={WrapText} label="Wrap" active={wrap} onClick={() => setWrap(!wrap)} />
            </span>
          </>
        )}
        {raw && <span className="ml-auto">{hexButton}</span>}
        {loaded.state === 'ready' && loaded.content.type === 'image' && !raw && (
          <span className="ml-auto flex items-center gap-1">
            {hexButton}
            <ViewButton
              icon={actualSize ? Minimize2 : Maximize2}
              label={actualSize ? 'Fit' : 'Actual size'}
              active={actualSize}
              onClick={() => setActualSize(!actualSize)}
            />
          </span>
        )}
      </div>
      {loaded.state === 'loading' && (
        <div className="relative min-h-0 flex-1">
          <CodeSkeleton />
        </div>
      )}
      {loaded.state === 'failed' && !raw && <ErrorPanel title="This cannot be shown" error={loaded.error} />}
      {bytes && <HexView root={root} path={entry.path} />}
      {text && !raw && <CodeView value={shown} language={language} wrap={wrap} />}
      {loaded.state === 'ready' && loaded.content.type === 'image' && !raw && (
        <div className="checkerboard min-h-0 flex-1 overflow-auto">
          <div className={`grid min-h-full place-items-center p-4 ${actualSize ? '' : 'h-full'}`}>
            <img
              src={loaded.content.url}
              alt={entry.name}
              className={actualSize ? 'max-w-none' : 'max-h-full max-w-full object-contain'}
              style={{ imageRendering: actualSize ? 'pixelated' : 'auto' }}
            />
          </div>
        </div>
      )}
    </main>
  );
}

function ViewButton({
  icon: Icon,
  label,
  active,
  onClick,
}: {
  icon: typeof Wand2;
  label: string;
  active: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      onClick={onClick}
      className={`inline-flex h-6 items-center gap-1 rounded-sm px-1.5 ${
        active ? 'row-selected' : 'text-foreground hover:bg-muted'
      }`}
    >
      <Icon className="size-3.5" />
      {label}
    </button>
  );
}
