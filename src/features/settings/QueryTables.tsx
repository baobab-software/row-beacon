import {
  ArrowRight,
  ArrowUpRight,
  Copy,
  FileCode2,
  Download,
  Ellipsis,
  FolderInput,
  Plus,
  Search,
  Star,
  Trash2,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import {
  controlFocus,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  Field,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { databaseService, operationMessage } from "../database/service";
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
  const { openQuery, refresh, profiles } = useDatabaseWorkspace();
  const [search, setSearch] = useState("");
  const [connection, setConnection] = useState("");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [page, setPage] = useState(0);
  const [notice, setNotice] = useState<{ text: string; error?: boolean }>();
  const [deleteId, setDeleteId] = useState<string>();
  const [listing, setListing] = useState<{
    key: string;
    rows: WorkspaceData["queryHistory"];
    total: number;
    error?: string;
  }>();
  const query = search.trim().toLocaleLowerCase();
  const key = JSON.stringify([query, connection, from, to, page]);
  const filtered = history.filter((entry) =>
    [
      entry.sql,
      entry.status,
      entry.connectionName,
      entry.database,
      entry.executedAt,
    ].some((value) => value?.toLocaleLowerCase().includes(query)),
  );
  const loading = !preview && listing?.key !== key;
  const rows = preview
    ? filtered.slice(0, 5)
    : loading
      ? []
      : (listing?.rows ?? []);
  const total = preview ? filtered.length : (listing?.total ?? 0);

  useEffect(() => {
    if (preview) return;
    let live = true;
    const timer = window.setTimeout(() => {
      const dateBoundary = (value: string, last = false) => {
        if (!value) return undefined;
        const date = new Date(`${value}T00:00:00`);
        if (last) date.setDate(date.getDate() + 1);
        return date.toISOString();
      };
      void databaseService
        .history({
          search: query,
          connectionId: connection || undefined,
          from: dateBoundary(from),
          until: dateBoundary(to, true),
          offset: page * 50,
        })
        .then(
          (data) => {
            if (!live) return;
            if (page > 0 && data.total <= page * 50)
              setPage(Math.max(0, Math.ceil(data.total / 50) - 1));
            else setListing({ key, ...data });
          },
          (error) => {
            if (live)
              setListing({
                key,
                rows: [],
                total: 0,
                error: operationMessage(error, "Could not load query history."),
              });
          },
        );
    }, 120);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [preview, query, connection, from, to, page, key, history]);

  async function deleteHistory() {
    try {
      await databaseService.deleteHistory(deleteId);
      setDeleteId(undefined);
      await refresh();
    } catch (error) {
      setNotice({
        text: operationMessage(error, "Could not delete history."),
        error: true,
      });
    }
  }

  return (
    <SettingsCard
      title={preview ? "History preview" : "Recent queries"}
      description="Query executions saved on this device."
      actions={
        <div className="flex flex-wrap items-center gap-2">
          <TableSearch
            label="Search history"
            placeholder="Search history…"
            value={search}
            setValue={(text) => {
              setSearch(text);
              setPage(0);
            }}
          />
          {preview ? (
            <a
              href={workspaceHref("/query-history")}
              aria-label="Open full query history"
              className={secondaryButton}
            >
              <ArrowUpRight size={15} />
            </a>
          ) : (
            <button
              type="button"
              className={secondaryButton}
              disabled={!history.length}
              onClick={() => setDeleteId("")}
            >
              <Trash2 size={14} /> Clear history
            </button>
          )}
        </div>
      }
    >
      {!preview && (
        <div className="flex flex-wrap gap-2 text-xs">
          <select
            aria-label="Filter history by connection"
            value={connection}
            onChange={(event) => {
              setConnection(event.target.value);
              setPage(0);
            }}
            className={fieldControl}
          >
            <option value="">All connections</option>
            {profiles.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </select>
          <label className="flex items-center gap-1">
            From{" "}
            <input
              type="date"
              value={from}
              className={fieldControl}
              onChange={(event) => {
                setFrom(event.target.value);
                setPage(0);
              }}
            />
          </label>
          <label className="flex items-center gap-1">
            To{" "}
            <input
              type="date"
              value={to}
              className={fieldControl}
              onChange={(event) => {
                setTo(event.target.value);
                setPage(0);
              }}
            />
          </label>
        </div>
      )}
      {notice && <Feedback message={notice.text} error={notice.error} />}
      {!preview && !loading && listing?.error && (
        <Feedback message={listing.error} error />
      )}
      <QueryTable
        label="Query history entries"
        headers={
          preview
            ? ["Time", "Connection", "Query", "Duration", "Rows"]
            : [
                "Time",
                "Connection",
                "Query",
                "Duration",
                "Rows",
                "Status",
                "Actions",
              ]
        }
      >
        {rows.length ? (
          rows.map((entry) => (
            <tr
              key={entry.id}
              className="last:[&>td]:border-b-0 hover:bg-workspace-elevated/40"
            >
              <td className={`${tableCell} whitespace-nowrap`}>
                <time dateTime={entry.executedAt}>
                  {historyTime.format(new Date(entry.executedAt))}
                </time>
              </td>
              <td className={tableCell}>
                {entry.connectionName ?? "Deleted connection"}
                {entry.database ? ` · ${entry.database}` : ""}
              </td>
              <td
                className={`${tableCell} max-w-64 truncate font-mono`}
                title={entry.sql}
              >
                {entry.sql}
              </td>
              <td className={tableCell}>{entry.elapsedMs} ms</td>
              <td className={tableCell}>
                {entry.returnedRows}
                {entry.affectedRows > 0
                  ? ` / ${entry.affectedRows} affected`
                  : ""}
              </td>
              {!preview && (
                <>
                  <td
                    className={`${tableCell} capitalize`}
                    title={entry.errorCode ?? undefined}
                  >
                    {entry.status}
                  </td>
                  <td className={`${tableCell} whitespace-nowrap`}>
                    <button
                      type="button"
                      aria-label="Open SQL in editor"
                      title="Open SQL in editor"
                      className={secondaryButton}
                      disabled={entry.sql.startsWith("[SQL withheld")}
                      onClick={() =>
                        openQuery(
                          entry.sql,
                          entry.connectionId,
                          entry.database,
                          entry.schema,
                        )
                      }
                    >
                      <FileCode2 size={14} />
                    </button>
                    <button
                      type="button"
                      aria-label="Copy SQL"
                      title="Copy SQL"
                      className={secondaryButton}
                      disabled={entry.sql.startsWith("[SQL withheld")}
                      onClick={() =>
                        void navigator.clipboard.writeText(entry.sql).then(
                          () => setNotice({ text: "SQL copied." }),
                          () =>
                            setNotice({
                              text: "Could not copy SQL.",
                              error: true,
                            }),
                        )
                      }
                    >
                      <Copy size={14} />
                    </button>
                    <button
                      type="button"
                      aria-label="Delete history entry"
                      title="Delete history entry"
                      className={secondaryButton}
                      onClick={() => setDeleteId(entry.id)}
                    >
                      <Trash2 size={14} />
                    </button>
                  </td>
                </>
              )}
            </tr>
          ))
        ) : (
          <EmptyRow count={preview ? 5 : 7}>
            {loading
              ? "Loading query history…"
              : history.length
                ? "No history entries match your filters."
                : "No query history yet."}
          </EmptyRow>
        )}
      </QueryTable>
      {preview ? (
        <div className="flex justify-end py-1">
          <a
            href={workspaceHref("/query-history")}
            className={`inline-flex items-center gap-1 rounded text-xs font-semibold text-workspace-emerald hover:underline ${controlFocus}`}
          >
            View full history <ArrowRight size={13} />
          </a>
        </div>
      ) : (
        total > 50 && (
          <div className="flex items-center gap-2 text-xs">
            <button
              type="button"
              className={secondaryButton}
              disabled={!page || loading}
              onClick={() => setPage(page - 1)}
            >
              Previous
            </button>
            <span>
              {page * 50 + 1}–{page * 50 + rows.length} of {filtered.length}
            </span>
            <button
              type="button"
              className={secondaryButton}
              disabled={loading || (page + 1) * 50 >= total}
              onClick={() => setPage(page + 1)}
            >
              Next
            </button>
          </div>
        )
      )}
      {deleteId !== undefined && (
        <WorkspaceDialog
          title={deleteId ? "Delete history entry?" : "Clear query history?"}
          close={() => setDeleteId(undefined)}
        >
          <div className="flex justify-end gap-2 p-4">
            <button
              type="button"
              className={secondaryButton}
              onClick={() => setDeleteId(undefined)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={`${secondaryButton} text-workspace-destructive`}
              onClick={() => void deleteHistory()}
            >
              Delete
            </button>
          </div>
        </WorkspaceDialog>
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
  createdAt?: string;
  connectionId?: string | null;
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
  const { profiles, openQuery } = useDatabaseWorkspace();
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
      description="Create and manage reusable queries in this workspace."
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
                {profiles.find(({ id }) => id === draft.connectionId)?.name ??
                  "Unassigned"}
              </td>
              <td className={`${tableCell} whitespace-nowrap`}>
                <time dateTime={draft.updatedAt}>
                  {historyTime.format(new Date(draft.updatedAt))}
                </time>
              </td>
              <td className={`${tableCell} whitespace-nowrap`}>
                <button
                  type="button"
                  aria-label={`Open ${draft.name} in SQL Editor`}
                  title="Open in SQL Editor"
                  className={secondaryButton}
                  onClick={() => openQuery(draft.sql, draft.connectionId)}
                >
                  <FileCode2 size={14} />
                </button>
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
              : "No saved queries yet. Select New Query to get started."}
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
          title="Delete selected queries?"
          description={`Remove ${selected.length} selected ${selected.length === 1 ? "draft" : "drafts"} from this workspace.`}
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
              Delete queries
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
  const { profiles } = useDatabaseWorkspace();
  return (
    <WorkspaceDialog
      title={draft ? "Edit Query" : "New Query"}
      description="Save SQL for reuse in this workspace."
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
            connectionId: read("connectionId") || null,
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
        <Field label="Connection">
          <select
            name="connectionId"
            defaultValue={draft?.connectionId ?? ""}
            className={fieldControl}
          >
            <option value="">Unassigned</option>
            {profiles.map((profile) => (
              <option key={profile.id} value={profile.id}>
                {profile.name}
              </option>
            ))}
          </select>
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
            Save query
          </button>
        </div>
      </form>
    </WorkspaceDialog>
  );
}
