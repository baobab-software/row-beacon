import {
  ArrowRight,
  CodeXml,
  Database,
  MessageSquare,
  Network,
  PanelLeftClose,
  Plus,
  Search,
} from "lucide-react";
import { useState } from "react";
import {
  controlFocus,
  fieldControl,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import type { Task } from "./service";

const starters = [
  {
    icon: Database,
    title: "Explore the schema",
    description: "See tables, columns, and data types.",
    question: "What tables are in this schema and what do they store?",
    task: "schema",
  },
  {
    icon: Network,
    title: "Show table relationships",
    description: "View how tables are connected.",
    question: "Which tables are linked by foreign keys?",
    task: "schema",
  },
  {
    icon: Search,
    title: "Find missing values",
    description: "Check for nulls in key columns.",
    question: "Help me check for missing values in key columns.",
    task: "ask",
  },
  {
    icon: CodeXml,
    title: "Draft a SQL query",
    description: "Turn a question into a SQL statement.",
    question: "Help me write a query to ",
    task: "sql",
  },
] as const;

export function AskDataStart({
  onSelect,
  disabled,
}: {
  onSelect: (task: Task, question: string) => void;
  disabled: boolean;
}) {
  return (
    <div className="mx-auto grid min-h-full w-full max-w-3xl content-center justify-items-center px-1 py-6">
      <div className="mb-4 grid size-[4.5rem] place-items-center rounded-2xl bg-workspace-elevated">
        <img
          src="/icons/signal-dark.svg"
          alt=""
          className="size-12 object-contain"
        />
      </div>
      <h2 className="text-center text-2xl font-semibold tracking-tight @min-[46rem]:text-[28px]">
        What would you like to ask?
      </h2>
      <p className="mt-1 text-center text-sm text-workspace-secondary">
        Explore your schema and draft SQL in plain language.
      </p>
      <div className="mt-6 grid w-full gap-2.5 @min-[48rem]:grid-cols-2">
        {starters.map(({ icon: Icon, title, description, question, task }) => (
          <button
            key={title}
            type="button"
            disabled={disabled}
            className={`group flex min-w-0 items-center gap-3 rounded-xl border border-workspace-border bg-workspace-card/35 p-3 text-left hover:border-workspace-emerald/50 hover:bg-workspace-card disabled:opacity-55 ${controlFocus}`}
            onClick={() => onSelect(task, question)}
          >
            <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-workspace-emerald/12 text-workspace-emerald">
              <Icon size={20} aria-hidden="true" />
            </span>
            <span className="grid flex-1 gap-1">
              <span className="font-semibold">{title}</span>
              <span className="text-xs text-workspace-secondary">
                {description}
              </span>
            </span>
            <ArrowRight
              size={15}
              className="shrink-0 text-workspace-secondary group-hover:text-workspace-emerald"
              aria-hidden="true"
            />
          </button>
        ))}
      </div>
    </div>
  );
}

export function Conversations({
  chats,
  activeId,
  disabled,
  onNew,
  onSelect,
  onClose,
}: {
  chats: { id: string; title: string; updated: number }[];
  activeId: string;
  disabled: boolean;
  onNew: () => void;
  onSelect: (id: string) => void;
  onClose: () => void;
}) {
  const [search, setSearch] = useState("");
  const visible = chats.filter(({ title }) =>
    title.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()),
  );
  return (
    <aside
      aria-label="Conversations"
      className="flex min-h-0 min-w-0 flex-col gap-3 border-b border-workspace-border bg-workspace-card/30 p-3 @min-[49rem]:border-r @min-[49rem]:border-b-0"
    >
      <div className="flex items-center justify-between gap-2">
        <h2 className="text-base font-semibold">Conversations</h2>
        <button
          type="button"
          aria-label="Hide conversations"
          className={secondaryButton}
          onClick={onClose}
        >
          <PanelLeftClose size={15} />
        </button>
      </div>
      <label className="relative grid">
        <span className="sr-only">Search conversations</span>
        <Search
          aria-hidden="true"
          size={14}
          className="pointer-events-none absolute top-3 left-3 text-workspace-muted"
        />
        <input
          className={`${fieldControl} pl-8`}
          type="search"
          placeholder="Search conversations…"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
        />
      </label>
      <button
        type="button"
        disabled={disabled}
        className={`${secondaryButton} border-workspace-emerald/60 text-workspace-emerald disabled:opacity-45`}
        onClick={onNew}
      >
        <Plus size={15} aria-hidden="true" /> New chat
      </button>
      <div className="max-h-40 min-h-0 overflow-y-auto @min-[49rem]:max-h-none">
        {visible.length ? (
          <ul className="grid gap-1">
            {visible.map(({ id, title, updated }) => (
              <li key={id} className="min-w-0">
                <button
                  type="button"
                  aria-current={activeId === id ? "true" : undefined}
                  disabled={disabled}
                  title={title}
                  onClick={() => onSelect(id)}
                  className={`flex w-full min-w-0 items-center gap-2 rounded-lg px-2.5 py-2 text-left hover:bg-workspace-elevated aria-[current=true]:bg-workspace-emerald/15 ${controlFocus}`}
                >
                  <MessageSquare
                    aria-hidden="true"
                    size={15}
                    className="shrink-0 text-workspace-secondary"
                  />
                  <span className="grid min-w-0">
                    <span className="truncate">{title}</span>
                    <time
                      className="text-[11px] text-workspace-muted"
                      dateTime={new Date(updated).toISOString()}
                    >
                      {new Date(updated).toLocaleTimeString(undefined, {
                        hour: "numeric",
                        minute: "2-digit",
                      })}
                    </time>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        ) : (
          <p className="px-1 text-xs text-workspace-muted">
            {search ? "No matching conversations." : "No conversations yet."}
          </p>
        )}
      </div>
    </aside>
  );
}
