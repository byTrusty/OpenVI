import { Download, FolderDown, Maximize2, Minimize2 } from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';

import { type Outcome, runExport } from '../lib/actions';
import { saveTexture, saveTextures } from '../lib/export';
import type { Entry } from '../lib/fs';
import { type ResourceDetails, resourceInfo, texturePreview } from '../lib/resource';
import { SavedNote } from './copy';
import { ErrorPanel } from './ErrorPanel';
import { listKeys, type Loaded, useSettled } from './preview';
import { BusyOverlay, Skeleton } from './skeleton';

type Channel = 'rgba' | 'rgb' | 'r' | 'g' | 'b' | 'a';

const channels: [Channel, string][] = [
  ['rgba', 'Colour and alpha'],
  ['rgb', 'Colour, alpha ignored'],
  ['r', 'Red only'],
  ['g', 'Green only'],
  ['b', 'Blue only'],
  ['a', 'Alpha only'],
];

/** Keeps `channel` of the pixels: a single one shows as grey, opaque. */
export function pickChannel(pixels: Uint8ClampedArray, channel: Channel): void {
  if (channel === 'rgba') return;
  const offset = { rgb: -1, r: 0, g: 1, b: 2, a: 3 }[channel];
  for (let at = 0; at < pixels.length; at += 4) {
    if (offset >= 0) {
      const value = pixels[at + offset] ?? 0;
      pixels[at] = value;
      pixels[at + 1] = value;
      pixels[at + 2] = value;
    }
    pixels[at + 3] = 255;
  }
}

/** The textures of a resource, one at a time: every mip that reads, channel by channel, saved as PNG or DDS. */
export function TextureView({ root, entry, actions }: { root: string; entry: Entry; actions?: ReactNode }) {
  const details = useSettled<ResourceDetails>(entry.path, () => resourceInfo(root, entry.path), 0);
  const [index, setIndex] = useState(0);
  const [mip, setMip] = useState(0);
  const [channel, setChannel] = useState<Channel>('rgba');
  const [actualSize, setActualSize] = useState(false);
  const [saved, setSaved] = useState<Outcome | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    setIndex(0);
    setSaved(null);
  }, [entry.path]);
  useEffect(() => setMip(0), [index, entry.path]);

  const textures = details.state === 'ready' ? details.value.textures : [];
  const shown = textures[index] ?? null;
  const image: Loaded<string> = useSettled(
    `${entry.path}:${shown?.index ?? -1}:${mip}`,
    shown ? () => texturePreview(root, entry.path, shown.index, mip) : null,
    0,
  );
  const url = image.state === 'ready' ? image.value : null;
  /** The picture on screen; it stays while the next one is read. */
  const [bitmap, setBitmap] = useState<ImageBitmap | null>(null);
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (!url) return;
    let current = true;
    const picture = new Image();
    picture.src = url;
    picture
      .decode()
      // Premultiplied alpha would lose the colours under transparent pixels.
      .then(() => createImageBitmap(picture, { premultiplyAlpha: 'none' }))
      .then(
        (value) => current && setBitmap(value),
        (error: unknown) => current && setProblem(String(error)),
      );
    return () => {
      current = false;
      URL.revokeObjectURL(url);
    };
  }, [url]);
  useEffect(() => setProblem(null), [url, entry.path]);

  useEffect(() => {
    const element = canvas.current;
    if (!element || !bitmap) return;
    element.width = bitmap.width;
    element.height = bitmap.height;
    const context = element.getContext('2d', { willReadFrequently: true });
    if (!context) return;
    context.drawImage(bitmap, 0, 0);
    if (channel !== 'rgba') {
      const data = context.getImageData(0, 0, bitmap.width, bitmap.height);
      pickChannel(data.data, channel);
      context.putImageData(data, 0, 0);
    }
  }, [bitmap, channel]);

  if (details.state === 'failed') return <ErrorPanel title="These textures cannot be read" error={details.error} />;
  if (details.state === 'ready' && textures.length === 0) {
    return (
      <ErrorPanel
        title="No texture here"
        error="This resource holds no texture that is understood: Hex shows its bytes."
      />
    );
  }

  return (
    <main aria-label={entry.name} className="flex min-w-0 flex-1 text-xs">
      <aside aria-label="Textures" className="flex w-64 shrink-0 flex-col border-r border-border bg-card">
        <header className="flex h-8 shrink-0 items-center border-b border-border px-3 text-muted-foreground">
          <span className="font-title text-foreground">Textures</span>&nbsp;{textures.length || ''}
        </header>
        <div
          tabIndex={0}
          aria-label="Texture list"
          onKeyDown={listKeys(
            textures,
            (texture) => String(texture.index),
            shown,
            (texture) => setIndex(textures.indexOf(texture)),
            () => undefined,
          )}
          className="flex-1 overflow-auto focus-visible:-outline-offset-2"
        >
          {details.state !== 'ready' && <Skeleton className="m-3 h-40" />}
          {textures.map((texture, position) => (
            <div
              key={texture.index}
              role="row"
              data-row={texture.index}
              onClick={() => setIndex(position)}
              className={`flex h-6 cursor-default items-center gap-2 px-3 ${
                position === index ? 'row-selected' : 'hover:bg-secondary'
              }`}
            >
              <span className="truncate" title={texture.name}>
                {texture.name || `texture ${texture.index}`}
              </span>
              <span className="ml-auto shrink-0 font-mono text-muted-foreground">
                {texture.width}×{texture.height}
              </span>
            </div>
          ))}
        </div>
      </aside>
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex h-8 shrink-0 items-center gap-2 border-b border-border bg-card px-3 text-muted-foreground">
          <span className="min-w-0 truncate text-foreground select-text" title={shown?.name}>
            {shown?.name ?? ''}
          </span>
          {shown && (
            <span className="shrink-0 font-mono">
              {Math.max(shown.width >> mip, 1)}×{Math.max(shown.height >> mip, 1)} · {shown.format}
            </span>
          )}
          <SavedNote outcome={saved} />
          {shown && shown.readableMips < shown.mips && (
            <span
              className="shrink-0 text-warning"
              title="Packed lower mip layouts are not validated. DDS exports include only the readable levels; original properties are recorded in JSON."
            >
              DDS: {shown.readableMips}/{shown.mips} mips
            </span>
          )}
          <span className="ml-auto flex shrink-0 items-center gap-1">
            {actions}
            {shown && shown.readableMips > 1 && (
              <select
                aria-label="Mip"
                title={`${shown.mips} mips; the smallest share a packed tail and are not read on their own`}
                value={mip}
                onChange={(event) => setMip(Number(event.target.value))}
                className="h-6 rounded-sm border border-border bg-background px-1 text-foreground"
              >
                {Array.from({ length: shown.readableMips }, (_, level) => (
                  <option key={level} value={level}>
                    Mip {level}
                  </option>
                ))}
              </select>
            )}
            <select
              aria-label="Channel"
              value={channel}
              onChange={(event) => setChannel(channels.find(([id]) => id === event.target.value)?.[0] ?? 'rgba')}
              className="h-6 rounded-sm border border-border bg-background px-1 text-foreground"
            >
              {channels.map(([id, label]) => (
                <option key={id} value={id}>
                  {label}
                </option>
              ))}
            </select>
            <button
              type="button"
              aria-pressed={actualSize}
              title={actualSize ? 'Fit in the view' : 'One pixel to one pixel'}
              onClick={() => setActualSize(!actualSize)}
              className="grid size-6 place-items-center rounded-sm text-foreground hover:bg-muted"
            >
              {actualSize ? <Minimize2 className="size-3.5" /> : <Maximize2 className="size-3.5" />}
            </button>
            <button
              type="button"
              disabled={!shown}
              title={
                shown
                  ? `Save PNG (mip 0) or DDS (${shown.readableMips} of ${shown.mips} original mips); metadata saved alongside`
                  : 'Save texture'
              }
              onClick={() => shown && runExport(() => saveTexture(root, entry.path, shown.index, shown.name), setSaved)}
              className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
            >
              <Download className="size-3.5" />
              Save
            </button>
            {(['png', 'dds'] as const).map((format) => (
              <button
                key={format}
                type="button"
                disabled={textures.length === 0}
                title={`Save every texture as ${format.toUpperCase()} in a folder`}
                onClick={() => runExport(() => saveTextures(root, entry.path, format), setSaved)}
                className="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-foreground hover:bg-muted"
              >
                <FolderDown className="size-3.5" />
                All {format.toUpperCase()}
              </button>
            ))}
          </span>
        </div>
        <div className="checkerboard relative min-h-0 flex-1 overflow-auto">
          <div
            className={`grid place-items-center p-4 ${actualSize ? 'min-h-full w-max min-w-full' : 'absolute inset-0 grid-cols-[minmax(0,1fr)] grid-rows-[minmax(0,1fr)]'}`}
          >
            <canvas
              ref={canvas}
              className={actualSize ? '' : 'max-h-full max-w-full object-contain'}
              style={{ imageRendering: actualSize ? 'pixelated' : 'auto' }}
            />
          </div>
          {(image.state === 'loading' || details.state !== 'ready') && <BusyOverlay label="Reading the texture…" />}
          {(image.state === 'failed' || problem) && (
            <p
              role="alert"
              className="absolute inset-x-3 top-3 rounded-md border border-destructive/40 bg-card px-3 py-1.5 text-destructive select-text"
            >
              {image.state === 'failed' ? image.error : problem}
            </p>
          )}
        </div>
      </div>
    </main>
  );
}
