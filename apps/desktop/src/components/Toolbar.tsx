import {
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronRight,
  CircleHelp,
  Database,
  FolderOpen,
  Package,
  Shield,
  Search,
  Square,
  X,
} from 'lucide-react';
import type { ComponentType, ReactNode, Ref } from 'react';

/** One step of the path bar; a step that leads nowhere (where one is already) has no `onSelect`. */
export type PathStep = { key: string; name: string; title: string; onSelect: (() => void) | null };

type ToolbarProps = {
  steps: PathStep[];
  filter: string;
  filterHint: string;
  filterRef: Ref<HTMLInputElement>;
  canBack: boolean;
  canForward: boolean;
  canUp: boolean;
  onBack: () => void;
  onForward: () => void;
  onUp: () => void;
  onFilter: (text: string) => void;
  /** Searches every indexed archive; null where the filter box searches something of its own. */
  onSearch: (() => void) | null;
  onOpenFolder: () => void;
  /** Null when no game folder is open. */
  indexLabel: string | null;
  indexing: boolean;
  onIndex: () => void;
  onStopIndex: () => void;
  onHelp: () => void;
  onMods: (() => void) | null;
  editMode: boolean;
};

export function ToolButton({
  icon: Icon,
  label,
  disabled,
  onClick,
  children,
  pressed,
}: {
  icon: ComponentType<{ className?: string }>;
  label: string;
  disabled?: boolean;
  onClick: () => void;
  children?: ReactNode;
  pressed?: boolean;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={pressed}
      disabled={disabled}
      onClick={onClick}
      className={`inline-flex h-7 shrink-0 items-center gap-1.5 rounded-sm px-1.5 transition-colors hover:bg-muted hover:text-foreground disabled:pointer-events-none disabled:opacity-35 ${pressed ? 'bg-primary/15 text-primary ring-1 ring-primary/40' : 'text-foreground'}`}
    >
      <Icon className="size-4" />
      {children}
    </button>
  );
}

export function Toolbar(props: ToolbarProps) {
  return (
    <header className="flex h-11 shrink-0 items-center gap-2 border-b border-border px-2">
      <ToolButton icon={FolderOpen} label="Open game folder (Ctrl+O)" onClick={props.onOpenFolder}>
        <span className="text-xs">Open</span>
      </ToolButton>
      <span className="h-5 w-px bg-muted" />
      <ToolButton icon={ArrowLeft} label="Back (Alt+←)" disabled={!props.canBack} onClick={props.onBack} />
      <ToolButton icon={ArrowRight} label="Forward (Alt+→)" disabled={!props.canForward} onClick={props.onForward} />
      <ToolButton icon={ArrowUp} label="Up one level (Alt+↑)" disabled={!props.canUp} onClick={props.onUp} />
      {props.indexLabel !== null && (
        <>
          <span className="h-5 w-px bg-muted" />
          {props.indexing ? (
            <ToolButton icon={Square} label="Stop indexing after this archive" onClick={props.onStopIndex}>
              <span className="text-xs">{props.indexLabel}</span>
            </ToolButton>
          ) : (
            <ToolButton
              icon={Database}
              label="Scan every archive into the index, so that search finds what they hold (minutes the first time)"
              onClick={props.onIndex}
            >
              <span className="text-xs">{props.indexLabel}</span>
            </ToolButton>
          )}
        </>
      )}

      <nav
        aria-label="Path"
        className="flex h-7 min-w-0 flex-1 items-center gap-0.5 overflow-hidden rounded-sm border border-border bg-background px-2"
      >
        <span className="mr-1 text-accent-gradient font-display text-base">OpenVI</span>
        {props.steps.map((step, index) => {
          const last = index === props.steps.length - 1;
          return (
            <span key={step.key} className="flex min-w-0 items-center gap-0.5">
              <ChevronRight className="size-3.5 shrink-0 text-input" />
              {step.onSelect ? (
                <button
                  type="button"
                  title={step.title}
                  onClick={step.onSelect}
                  className={`truncate rounded-sm px-1 hover:bg-muted ${last ? 'text-foreground' : 'text-muted-foreground'}`}
                >
                  {step.name}
                </button>
              ) : (
                <span aria-current={last ? 'page' : undefined} title={step.title} className="truncate px-1">
                  {step.name}
                </span>
              )}
            </span>
          );
        })}
      </nav>

      <div className="flex h-7 w-80 shrink items-center gap-2 rounded-sm border border-border bg-background pr-1 pl-2 focus-within:border-primary/60">
        <Search className="size-3.5 shrink-0 text-muted-foreground" />
        <input
          ref={props.filterRef}
          aria-label={props.filterHint}
          value={props.filter}
          onChange={(event) => props.onFilter(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter') props.onSearch?.();
            if (event.key === 'Escape' && props.filter) {
              event.stopPropagation();
              props.onFilter('');
            }
          }}
          placeholder={props.filterHint}
          title={props.onSearch ? 'Type to filter; Enter searches every indexed archive (Ctrl+F)' : 'Ctrl+F'}
          spellCheck={false}
          className="min-w-0 flex-1 bg-transparent text-sm text-foreground outline-none placeholder:text-muted-foreground"
        />
        {props.filter && (
          <button
            type="button"
            aria-label="Clear the filter"
            title="Clear the filter (Esc)"
            onClick={() => props.onFilter('')}
            className="grid size-5 shrink-0 place-items-center rounded-sm text-muted-foreground hover:bg-muted hover:text-foreground"
          >
            <X className="size-3.5" />
          </button>
        )}
        {props.onSearch && (
          <button
            type="button"
            disabled={!props.filter.trim()}
            title="Search every indexed archive (Enter)"
            onClick={props.onSearch}
            className="h-5 shrink-0 rounded-sm bg-muted px-1.5 text-xs text-foreground hover:bg-input disabled:text-muted-foreground"
          >
            Search all
          </button>
        )}
      </div>
      <ToolButton
        icon={props.editMode ? Package : Shield}
        label={props.editMode ? 'Edit Mode is on · Manage imports' : 'Enter Edit Mode'}
        pressed={props.editMode}
        disabled={!props.onMods}
        onClick={() => props.onMods?.()}
      >
        <span className={props.editMode ? 'text-xs text-primary' : 'text-xs'}>Edit Mode</span>
      </ToolButton>
      <ToolButton icon={CircleHelp} label="Help and shortcuts (F1)" onClick={props.onHelp} />
    </header>
  );
}
