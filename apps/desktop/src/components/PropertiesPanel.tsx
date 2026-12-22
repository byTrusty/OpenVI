import { convertFileSrc } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

import { type Outcome, runExport } from '../lib/actions';
import { fileImage, filePreview, resourceImage } from '../lib/document';
import { saveResource, saveTexture } from '../lib/export';
import { formatOffset, formatSize, typeLabel } from '../lib/format';
import type { Entry } from '../lib/fs';
import { archiveOf } from '../lib/index';
import { uniqueMaterialTextures } from '../lib/materialTextures';
import { modelPreview, modelMaterials } from '../lib/model';
import { MOVIE_TYPE } from '../lib/movies';
import { metadataPreview, resourceInfo, textPreview, texturePreview } from '../lib/resource';
import { SavedNote } from './copy';
import { isViewable, MODEL_TYPES, TEXT_TYPES } from './DocumentView';
import { MoviePreview } from './MoviePreview';
import {
  ModelPreview,
  PanelButton,
  PENDING,
  PreviewPane,
  PreviewSection,
  Properties,
  TextSnippet,
  TextSnippetSkeleton,
  useSettled,
} from './preview';
import { Skeleton } from './skeleton';

/** Revokes an object URL once it is replaced or the pane goes. */
function useObjectUrl(url: string | null) {
  useEffect(
    () => () => {
      if (url !== null) URL.revokeObjectURL(url);
    },
    [url],
  );
}

/**
 * The preview of the selected entry: a folder or an archive (what it holds), a loose file (text or image), a resource
 * (its details, textures, text, image or 3D model). `onOpen` opens it on its own, like a double-click.
 */
export function PropertiesPanel({
  root,
  entry,
  onOpen,
}: {
  root: string;
  entry: Entry;
  onOpen: (entry: Entry, materials?: boolean) => void;
}) {
  const open = entry.kind === 'folder' || entry.kind === 'archive' || isViewable(entry) ? () => onOpen(entry) : null;
  const movie = entry.typeName === MOVIE_TYPE || (entry.kind === 'file' && /\.(bk2|bik)$/i.test(entry.name));
  return (
    <PreviewPane title={entry.name} subtitle={typeLabel(entry)} onOpen={open}>
      {entry.kind === 'folder' && (
        <PreviewSection>
          <Properties rows={[['Items', entry.items ?? '?']]} />
        </PreviewSection>
      )}
      {entry.kind === 'archive' && (
        <PreviewSection>
          <Properties rows={[['Size', formatSize(entry.size), true]]} />
          <p className="mt-2 text-muted-foreground">Open it to list its resources; the first opening scans it.</p>
        </PreviewSection>
      )}
      {movie && <MoviePreview key={entry.path} root={root} entry={entry} />}
      {!movie && entry.kind === 'file' && <FilePreview root={root} entry={entry} />}
      {!movie && entry.kind === 'resource' && <ResourcePreview root={root} entry={entry} onOpen={onOpen} />}
    </PreviewPane>
  );
}

function FilePreview({ root, entry }: { root: string; entry: Entry }) {
  const preview = useSettled(entry.path, () => filePreview(root, entry.path), 150);
  const mime = preview.state === 'ready' && preview.value.kind === 'image' ? preview.value.mime : null;
  const image = useSettled(`${entry.path}:${mime ?? ''}`, mime ? () => fileImage(root, entry.path, mime) : null, 0);
  useObjectUrl(image.state === 'ready' ? image.value : null);

  return (
    <>
      <PreviewSection>
        <Properties rows={[['Size', formatSize(entry.size), true]]} />
      </PreviewSection>
      <PreviewSection>
        {(preview.state === 'loading' || preview.state === 'idle') && <TextSnippetSkeleton />}
        {preview.state === 'failed' && <p className="text-destructive">{preview.error}</p>}
        {mime && image.state !== 'ready' && image.state !== 'failed' && <Skeleton className="h-40 w-full" />}
        {preview.state === 'ready' && preview.value.kind === 'text' && <TextSnippet text={preview.value.text} />}
        {preview.state === 'ready' && preview.value.kind === 'binary' && (
          <p className="text-muted-foreground">Binary data: Open shows its bytes.</p>
        )}
        {image.state === 'ready' && (
          <div className="checkerboard grid place-items-center overflow-hidden rounded-sm border border-border">
            <img src={image.value} alt={entry.name} className="max-h-80 max-w-full object-contain" />
          </div>
        )}
      </PreviewSection>
    </>
  );
}

function ResourcePreview({
  root,
  entry,
  onOpen,
}: {
  root: string;
  entry: Entry;
  onOpen: (entry: Entry, materials?: boolean) => void;
}) {
  const type = entry.typeName ?? '';
  const source = entry.resourcePath ?? entry.path;
  // Loading inflates the whole resource (models run to tens of MB): useSettled waits for the selection to settle.
  const details = useSettled(entry.path, () => resourceInfo(root, source), 150);
  const readable = TEXT_TYPES.has(type) || type === 'Binary XML';
  const readText = () => (TEXT_TYPES.has(type) ? textPreview(root, source) : metadataPreview(root, source));
  const text = useSettled(entry.path, readable ? readText : null);
  const model = useSettled(
    entry.path,
    MODEL_TYPES.has(type) ? () => modelPreview(root, source, entry.modelMember) : null,
    400,
  );
  const materials = useSettled(
    model.state === 'ready' ? model.value : entry.path,
    model.state === 'ready' ? () => modelMaterials(model.value) : null,
    0,
  );
  const images = materials.state === 'ready' ? uniqueMaterialTextures(materials.value) : [];
  const references =
    materials.state === 'ready' ? materials.value.reduce((sum, item) => sum + item.textures.length, 0) : 0;
  const png = useSettled(entry.path, type === 'PNG Image' ? () => resourceImage(root, source) : null);
  useObjectUrl(png.state === 'ready' ? png.value : null);

  const [texture, setTexture] = useState(0);
  const [saved, setSaved] = useState<Outcome | null>(null);
  useEffect(() => {
    setTexture(0);
    setSaved(null);
  }, [entry.path]);
  const textures = details.state === 'ready' ? details.value.textures : [];
  const shown = textures[texture];
  const thumb = useSettled(
    `${entry.path}:${shown?.index ?? -1}`,
    shown ? () => texturePreview(root, source, shown.index) : null,
    0,
  );
  useObjectUrl(thumb.state === 'ready' ? thumb.value : null);

  const run = (save: () => Promise<string | null>) => runExport(save, setSaved);

  const archive = entry.location ?? archiveOf(entry.path).split(/[\\/]/).at(-1);
  const info = details.state === 'ready' ? details.value : null;
  // Rows waiting for the details keep their place; a failure drops them.
  function later<T>(value: T): T | null | typeof PENDING {
    if (details.state === 'ready') return value;
    return details.state === 'failed' ? null : PENDING;
  }

  return (
    <>
      {MODEL_TYPES.has(type) && (
        <PreviewSection>
          <ModelPreview loaded={model} waiting="Exporting the model…" />
        </PreviewSection>
      )}
      {type === 'PNG Image' && (
        <PreviewSection>
          {png.state === 'ready' ? (
            <div className="checkerboard grid place-items-center overflow-hidden rounded-sm border border-border">
              <img src={png.value} alt={entry.name} className="max-h-80 max-w-full object-contain" />
            </div>
          ) : (
            <Skeleton className="h-40 w-full" />
          )}
        </PreviewSection>
      )}
      {readable && (
        <PreviewSection>
          {text.state === 'ready' && <TextSnippet text={text.value.text} />}
          {text.state === 'failed' && <p className="text-destructive">{text.error}</p>}
          {(text.state === 'loading' || text.state === 'idle') && <TextSnippetSkeleton />}
        </PreviewSection>
      )}
      <PreviewSection>
        <Properties
          rows={[
            ['Source name', entry.originalName ?? null],
            ['Description', entry.description ?? null],
            ['Archive', archive],
            ['Offset', entry.offset === undefined ? null : formatOffset(entry.offset), true],
            ['Size', formatSize(entry.size), true],
            ['Compressed', later(info && formatSize(info.compressedSize)), true],
            ['Streams', later(info?.streams), true],
            ['Sub type', later(info?.subType), true],
            ['Tag', later(info?.resourceType), true],
          ]}
        />
        {details.state === 'failed' && <p className="mt-2 text-destructive">{details.error}</p>}
        <div className="mt-2 flex items-center gap-2">
          <PanelButton
            label={entry.modelMember ? 'Save containing resource…' : 'Save raw…'}
            onClick={() => run(() => saveResource(root, source, info ? `${entry.name}.${info.extension}` : entry.name))}
          />
          {shown && (
            <PanelButton
              label="Save texture…"
              onClick={() => run(() => saveTexture(root, source, shown.index, shown.name))}
            />
          )}
        </div>
        <SavedNote outcome={saved} className="mt-2 text-muted-foreground" />
      </PreviewSection>
      {MODEL_TYPES.has(type) && (
        <PreviewSection
          title={materials.state === 'ready' ? `Material textures (${images.length} unique)` : 'Material textures'}
        >
          <p className="mb-2 text-muted-foreground">
            The selected model's embedded and externally referenced images. Other LOD models have their own materials.
          </p>
          {materials.state === 'ready' && (
            <p className="mb-2 text-muted-foreground">
              {references} shader references · {images.filter((image) => !image.file).length} unavailable images
            </p>
          )}
          {(model.state === 'loading' || materials.state === 'loading') && (
            <p className="text-muted-foreground">Resolving material textures…</p>
          )}
          {materials.state === 'failed' && <p className="text-destructive">{materials.error}</p>}
          <PanelButton label="Open all materials" onClick={() => onOpen(entry, true)} />
          <ul className="mt-2 max-h-72 space-y-2 overflow-auto">
            {images.map((image) => (
              <li key={image.key} className="flex items-center gap-2">
                <span className="checkerboard grid size-10 shrink-0 place-items-center overflow-hidden rounded-sm border border-border">
                  {image.file && (
                    <img
                      loading="lazy"
                      src={convertFileSrc(image.file)}
                      alt=""
                      className="max-h-full max-w-full object-contain"
                    />
                  )}
                </span>
                <span className="min-w-0">
                  <span className="block truncate font-mono select-text">{image.textureHash ?? image.slot}</span>
                  <span className="block truncate text-muted-foreground">
                    {image.width && image.height ? `${image.width}×${image.height} · ` : ''}
                    {image.format ?? image.status}
                  </span>
                </span>
              </li>
            ))}
          </ul>
        </PreviewSection>
      )}
      {textures.length > 0 && (
        <PreviewSection title={`${MODEL_TYPES.has(type) ? 'Embedded textures' : 'Textures'} (${textures.length})`}>
          {MODEL_TYPES.has(type) && (
            <p className="mb-2 text-muted-foreground">
              Stored inside this {entry.modelMember ? 'containing resource' : 'resource'}; not the complete material
              texture list.
            </p>
          )}
          <div className="checkerboard grid aspect-square place-items-center overflow-hidden rounded-sm border border-border">
            {thumb.state === 'ready' && (
              <img src={thumb.value} alt={shown?.name ?? ''} className="max-h-full max-w-full object-contain" />
            )}
            {thumb.state !== 'ready' && thumb.state !== 'failed' && <Skeleton className="h-full w-full rounded-none" />}
            {thumb.state === 'failed' && <span className="px-3 text-center text-destructive">{thumb.error}</span>}
          </div>
          {shown && (
            <p className="mt-1 truncate font-mono text-muted-foreground">
              {shown.width}×{shown.height} · {shown.format} · {shown.mips} mip{shown.mips === 1 ? '' : 's'}
            </p>
          )}
          <ul className="mt-2">
            {textures.map((item) => (
              <li key={item.index}>
                <button
                  type="button"
                  onClick={() => setTexture(item.index)}
                  className={`flex h-6 w-full items-center gap-2 rounded-sm px-1.5 text-left ${
                    item.index === texture ? 'row-selected' : 'text-foreground hover:bg-muted'
                  }`}
                >
                  <span className="truncate">{item.name || `texture ${item.index}`}</span>
                  <span className="ml-auto shrink-0 font-mono text-muted-foreground">
                    {item.width}×{item.height}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </PreviewSection>
      )}
    </>
  );
}
