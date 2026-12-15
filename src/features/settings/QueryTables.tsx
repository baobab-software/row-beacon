import {
  ArrowRight,
  ArrowUpRight,
  Download,
  Ellipsis,
  FolderInput,
  Plus,
  Search,
  Star,
  Trash2,
} from "lucide-react";
import { useState, type ReactNode } from "react";
import {
  controlFocus,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  Field,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
} from "../../components/ui/WorkspaceControls";
import type { WorkspaceData } from "../database/types";
import { workspaceHref } from "../workspace/navigation";
import { SettingsCard, UnavailableButton } from "./SettingsControls";

const tableHeader =
  "whitespace-nowrap border-b border-workspace-border px-2.5 py-2 font-semibold";
const tableCell = "border-b border-workspace-border/55 px-2.5 py-1.5";

function TableSearch({
  label,
  placeholder,
  value,
  setValue,
}: {
  label: string;
  placeholder: string;
  value: string;
  setValue: (value: string) => void;
}) {
  return (
    <label className="relative min-w-0 max-w-full">
      <Search
        size={14}
        className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-workspace-secondary"
        aria-hidden="true"
      />
      <input
        type="search"
        aria-label={label}
        placeholder={placeholder}
        value={value}
        onChange={(event) => setValue(event.target.value)}
        className={`h-8! w-45 max-w-full pl-8! ${fieldControl}`}
      />
    </label>
  );
}

function QueryTable({
  label,
  headers,
  children,
}: {
  label: string;
  headers: ReactNode[];
  children: ReactNode;
}) {
  return (
    <div
      tabIndex={0}
      role="region"
      aria-label={label}
      className={`my-2 overflow-x-auto rounded-lg border border-workspace-border/70 ${controlFocus}`}
    >
      <table
        aria-label={label}
        className="w-full min-w-[30rem] border-collapse text-left text-xs"
      >
        <thead className="bg-workspace-elevated/85">
          <tr>
            {headers.map((header, index) => (
              <th key={index} scope="col" className={tableHeader}>
                {header}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>{children}</tbody>
      </table>
    </div>
  );
}

function EmptyRow({ count, children }: { count: number; children: ReactNode }) {
  return (
    <tr>
      <td
        colSpan={count}
        className="max-w-0 px-3 py-5 text-center text-xs text-workspace-secondary"
      >
        <span className="sticky left-3 inline-block max-w-[calc(100cqw_-_4.5rem)]">
          {children}
        </span>
      </td>
    </tr>
  );
}

const historyTime = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});

export function HistoryTable({
  history,
  preview = false,
}: {
  history: WorkspaceData["queryHistory"];
  preview?: boolean;
}) {
  const [search, setSearch] = useState("");
  const query = search.trim().toLocaleLowerCase();
  const entries = history.flatMap(({ executedAt }, index) => {
    const date = new Date(executedAt);
    if (!Number.isFinite(date.getTime())) return [];
    const label = historyTime.format(date);
    return !query ||
      label.toLocaleLowerCase().includes(query) ||
      executedAt.toLocaleLowerCase().includes(query)
      ? [{ executedAt, label, index }]
      : [];
  });
  const rows = preview ? entries.slice(0, 5) : entries;

  return (
    <SettingsCard
      title={preview ? "History preview" : "Recent queries"}
      description="Recent queries from your workspace (read-only)."
      actions={
        <div className="flex max-w-full flex-wrap items-center gap-2">
          <TableSearch
            label="Search history"
            placeholder="Search history…"
            value={search}
            setValue={setSearch}
          />
          {preview && (
            <a
              href={workspaceHref("/query-history")}
              aria-label="Open full query history"
              title="Open full query history"
              className={secondaryButton}
            >
              <ArrowUpRight size={15} aria-hidden="true" />
            </a>
          )}
        </div>
      }
    >
      <QueryTable
        label="Query history entries"
        headers={[
          "Time",
          "Connection",
          preview ? "Query (truncated)" : "Query",
          "Duration",
          "Rows",
        ]}
      >
        {rows.length ? (
          rows.map(({ executedAt, label, index }) => (
            <tr
              key={`${executedAt}/${index}`}
              className="last:[&>td]:border-b-0 hover:bg-workspace-elevated/40"
            >
              <td className={`${tableCell} whitespace-nowrap`}>
                <time dateTime={executedAt}>{label}</time>
              </td>
              {["Connection", "Query", "Duration", "Rows"].map((column) => (
                <td
                  key={column}
                  className={`${tableCell} text-workspace-muted`}
                >
                  <span aria-label={`${column} unavailable`}>—</span>
                </td>
              ))}
            </tr>
          ))
        ) : (
          <EmptyRow count={5}>
            {query
              ? "No history entries match your search."
              : "No query history yet."}
          </EmptyRow>
        )}
      </QueryTable>
      {preview && (
        <div className="flex justify-end border-t-0 py-1">
          <a
            href={workspaceHref("/query-history")}
            className={`inline-flex items-center gap-1 rounded text-xs font-semibold text-workspace-emerald hover:underline ${controlFocus}`}
          >
            View full history <ArrowRight size={13} aria-hidden="true" />
          </a>
        </div>
      )}
    </SettingsCard>
  );
}

export interface QueryDraft {
  id: string;
  name: string;
  description: string;
  tags: string[];
  sql: string;
  updatedAt: string;
  favorite: boolean;
}

export function QueryLibrary({
  drafts,
  onChange,
  tagsEnabled = true,
  descriptionsEnabled = true,
}: {
  drafts: QueryDraft[];
  onChange: (drafts: QueryDraft[]) => void;
  tagsEnabled?: boolean;
  descriptionsEnabled?: boolean;
}) {
  const [search, setSearch] = useState("");
  const [selection, setSelection] = useState<string[]>([]);
  const [editing, setEditing] = useState<QueryDraft | "new">();
  const [confirmDelete, setConfirmDelete] = useState(false);
  const query = search.trim().toLocaleLowerCase();
  const rows = drafts.filter((draft) =>
    [
      draft.name,
      ...(descriptionsEnabled ? [draft.description] : []),
      ...(tagsEnabled ? draft.tags : []),
    ].some((value) => value.toLocaleLowerCase().includes(query)),
  );
  const selected = rows
    .filter(({ id }) => selection.includes(id))
    .map(({ id }) => id);
  const allSelected = rows.length > 0 && selected.length === rows.length;
  const checkboxClass = `cursor-pointer accent-workspace-emerald disabled:opacity-45 ${controlFocus}`;

  return (
    <SettingsCard
      title="Query library"
      description="Create and manage query drafts for this session."
      actions={
        <div className="flex max-w-full flex-wrap items-center gap-2">
          <TableSearch
            label="Search saved queries"
            placeholder="Search saved queries…"
            value={search}
            setValue={setSearch}
          />
          <button
            type="button"
            onClick={() => setEditing("new")}
            className={`cursor-pointer ${secondaryButton}`}
          >
            <Plus size={14} aria-hidden="true" /> New Query
          </button>
        </div>
      }
    >
      <QueryTable
        label="Query library entries"
        headers={[
          <input
            type="checkbox"
            aria-label="Select all matching queries"
            checked={allSelected}
            ref={(node) => {
              if (node)
                node.indeterminate = selected.length > 0 && !allSelected;
            }}
            disabled={rows.length === 0}
            onChange={() =>
              setSelection(allSelected ? [] : rows.map(({ id }) => id))
            }
            className={checkboxClass}
          />,
          <span className="sr-only">Favorite</span>,
          "Name",
          "Tags",
          "Connection",
          "Last Modified",
          <span className="sr-only">Actions</span>,
        ]}
      >
        {rows.length ? (
          rows.map((draft) => (
            <tr
              key={draft.id}
              className="last:[&>td]:border-b-0 hover:bg-workspace-elevated/40"
            >
              <td className={tableCell}>
                <input
                  type="checkbox"
                  aria-label={`Select ${draft.name}`}
                  checked={selected.includes(draft.id)}
                  onChange={(event) =>
                    setSelection(
                      event.target.checked
                        ? [...selection, draft.id]
                        : selection.filter((id) => id !== draft.id),
                    )
                  }
                  className={checkboxClass}
                />
              </td>
              <td className={tableCell}>
                <button
                  type="button"
                  aria-label={`Favorite ${draft.name}`}
                  aria-pressed={draft.favorite}
                  onClick={() =>
                    onChange(
                      drafts.map((row) =>
                        row.id === draft.id
                          ? { ...row, favorite: !row.favorite }
                          : row,
                      ),
                    )
                  }
                  className={`cursor-pointer rounded p-0.5 ${draft.favorite ? "text-workspace-warning" : "text-workspace-muted"} ${controlFocus}`}
                >
                  <Star
                    size={14}
                    fill={draft.favorite ? "currentColor" : "none"}
                    aria-hidden="true"
                  />
                </button>
              </td>
              <td className={`${tableCell} max-w-48`}>
                <p className="truncate font-semibold" title={draft.name}>
                  {draft.name}
                </p>
                {descriptionsEnabled && draft.description && (
                  <p
                    className="truncate text-[11px] text-workspace-secondary"
                    title={draft.description}
                  >
                    {draft.description}
                  </p>
                )}
              </td>
              <td className={tableCell}>
                <div className="flex max-w-48 flex-wrap gap-1">
                  {tagsEnabled && draft.tags.length ? (
                    draft.tags.map((tag) => (
                      <span
                        key={tag}
                        className="max-w-24 truncate rounded-full border border-workspace-emerald/25 bg-workspace-emerald/10 px-1.5 py-0.5 text-[10px] text-workspace-emerald"
                        title={tag}
                      >
                        {tag}
                      </span>
                    ))
                  ) : (
                    <span className="text-workspace-muted">—</span>
                  )}
                </div>
              </td>
              <td className={`${tableCell} text-workspace-secondary`}>
                Unassigned
              </td>
              <td className={`${tableCell} whitespace-nowrap`}>
                <time dateTime={draft.updatedAt}>
                  {historyTime.format(new Date(draft.updatedAt))}
                </time>
              </td>
              <td className={tableCell}>
                <button
                  type="button"
                  title="Edit query"
                  aria-label={`Edit ${draft.name}`}
                  onClick={() => setEditing(draft)}
                  className={`cursor-pointer rounded p-0.5 hover:bg-workspace-elevated ${controlFocus}`}
                >
                  <Ellipsis size={16} aria-hidden="true" />
                </button>
              </td>
            </tr>
          ))
        ) : (
          <EmptyRow count={7}>
            {query
              ? "No queries match your search."
              : "No queries in this session. Select New Query to start a draft."}
          </EmptyRow>
        )}
      </QueryTable>
      <div className="flex flex-wrap items-center justify-between gap-2 border-t-0 py-1">
        <span role="status" className="text-xs text-workspace-secondary">
          {selected.length} selected
        </span>
        <div className="flex flex-wrap gap-2">
          <UnavailableButton icon={FolderInput}>Move to…</UnavailableButton>
          <UnavailableButton icon={Download}>Export</UnavailableButton>
          <button
            type="button"
            disabled={!selected.length}
            onClick={() => setConfirmDelete(true)}
            className={`${secondaryButton} cursor-pointer disabled:cursor-not-allowed disabled:opacity-65`}
          >
            <Trash2 size={13} aria-hidden="true" /> Delete
          </button>
        </div>
      </div>
      {editing && (
        <DraftEditor
          draft={editing === "new" ? undefined : editing}
          close={() => setEditing(undefined)}
          save={(draft) => {
            onChange(
              editing === "new"
                ? [draft, ...drafts]
                : drafts.map((item) => (item.id === draft.id ? draft : item)),
            );
            setEditing(undefined);
          }}
        />
      )}
      {confirmDelete && (
        <WorkspaceDialog
          title="Delete selected drafts?"
          description={`Remove ${selected.length} selected ${selected.length === 1 ? "draft" : "drafts"} from this session.`}
          close={() => setConfirmDelete(false)}
        >
          <div className="flex flex-wrap justify-end gap-2 p-4">
            <button
              type="button"
              autoFocus
              className={secondaryButton}
              onClick={() => setConfirmDelete(false)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={`${secondaryButton} text-workspace-destructive`}
              onClick={() => {
                onChange(drafts.filter(({ id }) => !selected.includes(id)));
                setSelection([]);
                setConfirmDelete(false);
              }}
            >
              Delete drafts
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </SettingsCard>
  );
}

function DraftEditor({
  draft,
  close,
  save,
}: {
  draft?: QueryDraft;
  close: () => void;
  save: (draft: QueryDraft) => void;
}) {
  return (
    <WorkspaceDialog
      title={draft ? "Edit Query" : "New Query"}
      description="Drafts are available until you close or reload RowBeacon."
      close={close}
    >
      <form
        className="grid gap-3 p-4"
        onSubmit={(event) => {
          event.preventDefault();
          const fields = new FormData(event.currentTarget);
          const read = (key: string) => String(fields.get(key) ?? "").trim();
          const name = read("name");
          if (!name) return;
          save({
            id: draft?.id ?? crypto.randomUUID(),
            name,
            description: read("description"),
            tags: [
              ...new Set(
                read("tags")
                  .split(",")
                  .map((tag) => tag.trim())
                  .filter(Boolean),
              ),
            ].slice(0, 8),
            sql: read("sql"),
            updatedAt: new Date().toISOString(),
            favorite: draft?.favorite ?? false,
          });
        }}
      >
        <Field label="Name">
          <input
            name="name"
            autoFocus
            required
            maxLength={100}
            defaultValue={draft?.name}
            className={fieldControl}
          />
        </Field>
        <Field label="Description">
          <input
            name="description"
            maxLength={200}
            defaultValue={draft?.description}
            className={fieldControl}
          />
        </Field>
        <Field label="Tags">
          <input
            name="tags"
            maxLength={160}
            placeholder="Separate tags with commas"
            defaultValue={draft?.tags.join(", ")}
            className={fieldControl}
          />
        </Field>
        <Field label="SQL">
          <textarea
            name="sql"
            rows={5}
            maxLength={100_000}
            defaultValue={draft?.sql}
            className={`h-auto! resize-y py-2 font-mono ${fieldControl}`}
          />
        </Field>
        <div className="flex flex-wrap justify-end gap-2">
          <button type="button" className={secondaryButton} onClick={close}>
            Cancel
          </button>
          <button type="submit" className={primaryButton}>
            Save draft
          </button>
        </div>
      </form>
    </WorkspaceDialog>
  );
}
