import { ChevronDown, Database, Plus } from "lucide-react";
import { controlFocus } from "../ui/WorkspaceButtons";
import { toolbarMotion } from "./toolbarAppearance";

export function WorkspaceSwitcher({
  name,
  count,
}: {
  name: string;
  count: number;
}) {
  const caption = `Local · ${count} ${count === 1 ? "connection" : "connections"}`;
  return (
    <details
      data-tauri-drag-region="false"
      className="group relative min-w-0 shrink-0"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget))
          event.currentTarget.open = false;
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || !event.currentTarget.open) return;
        event.stopPropagation();
        event.currentTarget.open = false;
        event.currentTarget.querySelector("summary")?.focus();
      }}
    >
      <summary
        aria-label={`Workspace: ${name}`}
        title={`${name} · ${caption}`}
        className={`flex h-8 cursor-pointer list-none items-center gap-1 rounded-lg px-1.5 text-toolbar-text hover:bg-toolbar-glass [&::-webkit-details-marker]:hidden min-[1200px]:gap-2 min-[1200px]:px-2 ${toolbarMotion} ${controlFocus}`}
      >
        <Database size={17} className="shrink-0" aria-hidden="true" />
        <span className="hidden max-w-36 truncate text-xs font-semibold min-[1200px]:block">
          {name}
        </span>
        <ChevronDown
          size={12}
          className="shrink-0 group-open:rotate-180"
          aria-hidden="true"
        />
      </summary>
      <div className="absolute top-full left-0 z-20 mt-2 w-52 rounded-xl border border-workspace-border bg-workspace-card p-1.5 shadow-lg max-sm:-left-16">
        <div className="rounded-md bg-workspace-elevated px-2.5 py-2">
          <p className="truncate text-xs font-semibold text-workspace-text">
            {name}
            <span className="sr-only"> (current workspace)</span>
          </p>
          <p className="mt-0.5 text-[11px] text-workspace-secondary">
            {caption}
          </p>
        </div>
        <button
          type="button"
          disabled
          title="Creating workspaces is unavailable"
          className="mt-1 flex w-full cursor-not-allowed items-center gap-2 rounded-md px-2.5 py-2 text-left text-xs text-workspace-muted"
        >
          <Plus size={14} aria-hidden="true" /> New Workspace
        </button>
      </div>
    </details>
  );
}
