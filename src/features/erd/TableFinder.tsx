import { Search } from "lucide-react";
import { useId, useMemo, useState } from "react";
import { fieldControl } from "../../components/ui/WorkspaceControls";
import { qualifiedName, searchTables, type DiagramIndex } from "./model";

export function TableFinder({
  index,
  select,
}: {
  index: DiagramIndex;
  select: (id: string) => void;
}) {
  const id = useId();
  const [query, setQuery] = useState("");
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const matches = useMemo(() => searchTables(index, query), [index, query]);
  const results = matches.slice(0, 50);

  function choose(id: string) {
    select(id);
    setOpen(false);
    setActive(-1);
  }

  return (
    <div className="relative min-w-36">
      <Search
        size={14}
        aria-hidden="true"
        className="pointer-events-none absolute left-2.5 top-2.5 text-workspace-secondary"
      />
      <input
        role="combobox"
        aria-label="Find a table"
        aria-autocomplete="list"
        aria-expanded={open}
        aria-controls={`${id}-results`}
        aria-activedescendant={
          open && active >= 0 && results[active] ? `${id}-${active}` : undefined
        }
        className={`${fieldControl} h-8 min-h-8 w-48 bg-workspace-panel pl-8 text-xs`}
        placeholder="Find a table…"
        value={query}
        onFocus={() => setOpen(true)}
        onBlur={() => {
          setOpen(false);
          setActive(-1);
        }}
        onChange={(event) => {
          setQuery(event.target.value);
          setOpen(true);
          setActive(-1);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            setOpen(false);
            setActive(-1);
          } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            setOpen(true);
            const next =
              event.key === "ArrowDown"
                ? Math.min(active + 1, results.length - 1)
                : Math.max(0, active - 1);
            setActive(next);
            document
              .getElementById(`${id}-${next}`)
              ?.scrollIntoView({ block: "nearest" });
          } else if (
            event.key === "Enter" &&
            open &&
            results[active < 0 ? 0 : active]
          ) {
            event.preventDefault();
            choose(results[active < 0 ? 0 : active].id);
          }
        }}
      />
      {open && (
        <div className="absolute top-full left-0 mt-1 w-[min(20rem,65vw)] overflow-hidden rounded-lg border border-workspace-border bg-workspace-panel shadow-xl">
          <ul
            id={`${id}-results`}
            role="listbox"
            aria-label="Matching tables"
            className="max-h-56 overflow-auto p-1"
          >
            {results.map(({ id: key, object }, position) => (
              <li
                role="option"
                aria-selected={position === active}
                key={key}
                id={`${id}-${position}`}
                className="grid cursor-pointer grid-cols-[1fr_auto] gap-2 rounded px-2 py-1.5 text-xs hover:bg-workspace-elevated aria-selected:bg-workspace-elevated"
                onPointerDown={(event) => event.preventDefault()}
                onClick={() => choose(key)}
                aria-label={qualifiedName(object)}
              >
                <strong className="truncate">{object.name}</strong>
                <span className="truncate text-workspace-secondary">
                  {object.schema}
                </span>
              </li>
            ))}
          </ul>
          {matches.length === 0 && (
            <p role="status" className="p-2 text-xs text-workspace-secondary">
              No matching tables
            </p>
          )}
          {matches.length > results.length && (
            <p className="px-3 pb-2 text-xs text-workspace-secondary">
              Showing {results.length} of {matches.length} matches. Refine your
              search to see more.
            </p>
          )}
        </div>
      )}
    </div>
  );
}
