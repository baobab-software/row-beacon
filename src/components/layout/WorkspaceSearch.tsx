import { ArrowUpRight, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  workspaceHref,
  workspaceRoutes,
} from "../../features/workspace/navigation";
import { controlFocus, IconButton } from "../ui/WorkspaceButtons";

import { searchShortcut, toolbarMotion } from "./toolbarAppearance";

export function WorkspaceSearch() {
  const dialog = useRef<HTMLDialogElement>(null);
  const [query, setQuery] = useState("");
  const results = workspaceRoutes.filter(({ label }) =>
    label.toLowerCase().includes(query.trim().toLowerCase()),
  );

  useEffect(() => {
    const openWithShortcut = (event: KeyboardEvent) => {
      if (
        !(event.metaKey || event.ctrlKey) ||
        event.altKey ||
        event.shiftKey ||
        event.key.toLowerCase() !== "k"
      )
        return;
      event.preventDefault();
      if (!dialog.current?.open) dialog.current?.showModal();
    };
    window.addEventListener("keydown", openWithShortcut);
    return () => window.removeEventListener("keydown", openWithShortcut);
  }, []);

  return (
    <>
      <button
        type="button"
        onClick={() => dialog.current?.showModal()}
        aria-haspopup="dialog"
        aria-keyshortcuts="Control+K Meta+K"
        title={`Search across RowBeacon (${searchShortcut})`}
        data-tauri-drag-region="false"
        className={`flex h-9 w-8 cursor-pointer items-center justify-center gap-2.5 rounded-[11px] border border-toolbar-border bg-toolbar-glass text-left text-xs text-toolbar-secondary hover:border-workspace-emerald/45 focus-visible:border-workspace-emerald sm:w-[clamp(12rem,29vw,27.5rem)] sm:justify-start sm:px-3 min-[70rem]:w-[clamp(340px,29vw,440px)] ${toolbarMotion} ${controlFocus}`}
      >
        <Search
          size={15}
          className="shrink-0 text-toolbar-text"
          aria-hidden="true"
        />
        <span className="sr-only min-w-0 flex-1 truncate sm:not-sr-only">
          Search across RowBeacon...
        </span>
        <kbd className="hidden shrink-0 rounded bg-toolbar-glass px-1.5 py-0.5 font-sans text-[10px] text-toolbar-text md:inline">
          {searchShortcut}
        </kbd>
      </button>

      <dialog
        ref={dialog}
        data-tauri-drag-region="false"
        aria-label="Search RowBeacon"
        onClose={() => setQuery("")}
        className="fixed inset-x-0 top-[min(10vh,5rem)] mx-auto max-h-[80dvh] w-[calc(100%_-_2rem)] max-w-lg overflow-auto rounded-2xl border border-workspace-border bg-workspace-panel p-3 text-workspace-text shadow-xl backdrop:bg-black/55"
      >
        <form
          role="search"
          onSubmit={(event) => {
            event.preventDefault();
            if (!results[0]) return;
            window.location.hash = workspaceHref(results[0].path);
            dialog.current?.close();
          }}
          className="flex items-center gap-2"
        >
          <Search
            size={18}
            className="ml-1 text-workspace-emerald"
            aria-hidden="true"
          />
          <input
            autoFocus
            type="search"
            aria-label="Filter workspace pages"
            placeholder="Search workspace pages..."
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            className={`min-w-0 flex-1 rounded-lg border border-workspace-border bg-workspace-card px-3 py-2 text-sm placeholder:text-workspace-muted ${controlFocus}`}
          />
          <IconButton
            icon={X}
            label="Close search"
            onClick={() => dialog.current?.close()}
          />
        </form>
        <ul className="mt-2 space-y-0.5">
          {results.map((route) => (
            <li key={route.path}>
              <a
                href={workspaceHref(route.path)}
                onClick={() => dialog.current?.close()}
                className={`flex items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm hover:bg-workspace-elevated ${controlFocus}`}
              >
                <route.icon
                  size={16}
                  className="text-workspace-secondary"
                  aria-hidden="true"
                />
                <span className="flex-1">{route.label}</span>
                <ArrowUpRight
                  size={14}
                  className="text-workspace-muted"
                  aria-hidden="true"
                />
              </a>
            </li>
          ))}
        </ul>
        {results.length === 0 && (
          <p
            role="status"
            className="px-2.5 py-3 text-sm text-workspace-secondary"
          >
            No matching workspace pages.
          </p>
        )}
      </dialog>
    </>
  );
}
