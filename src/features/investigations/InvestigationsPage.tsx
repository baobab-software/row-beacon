import VerificationPage from "../verification/VerificationPage";
import { askHref } from "../ai/service";
import { useEffect, useState } from "react";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import {
  Feedback,
  fieldControl,
  primaryButton,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { useDatabaseWorkspace } from "../database/context";
import { databaseService, operationMessage } from "../database/service";
import { useWorkspaceHash } from "../workspace/navigation";
import { InvestigationEntries } from "./InvestigationEntries";
import { InvestigationQueries } from "./InvestigationQueries";
import { InvestigationRecords } from "./InvestigationRecords";
import {
  categories,
  investigations,
  label,
  priorities,
  statuses,
  type Details,
  type Investigation,
  type Priority,
  type RecordRef,
  type Status,
} from "./service";

const sections = [
  "Overview",
  "Queries",
  "Records",
  "Timeline",
  "Bookmarks",
  "Notes",
  "Findings",
  "Activity",
  "Verification",
] as const;
type Section = (typeof sections)[number];

export default function InvestigationsPage() {
  const workspace = useDatabaseWorkspace();
  const id = useWorkspaceHash().split("/")[2] ?? "";
  const [items, setItems] = useState<Investigation[]>([]);
  const [detail, setDetail] = useState<Investigation>();
  const [filter, setFilter] = useState("");
  const [status, setStatus] = useState("");
  const [order, setOrder] = useState("recent");
  const [offset, setOffset] = useState(0);
  const [section, setSection] = useState<Section>("Overview");
  const [record, setRecord] = useState<RecordRef>();
  const [editor, setEditor] = useState<Investigation | "new">();
  const [deleting, setDeleting] = useState(false);
  const [version, setVersion] = useState(0);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const item = detail?.id === id ? detail : undefined;
  const connection = workspace.profiles.find(
    ({ id }) => id === item?.connectionId,
  );
  const session = workspace.sessions.find(
    ({ connectionId }) => connection?.id === connectionId,
  );
  const readOnly = workspace.profiles.filter(
    (profile) =>
      profile.config.readOnly &&
      workspace.engineCapabilities(profile.config.engine)
        ?.supportsInvestigations,
  );

  useEffect(() => {
    let live = true;
    if (id) {
      void investigations.get(id).then(
        (value) => {
          if (live) setDetail(value);
        },
        (failure) => {
          if (live)
            setError(
              operationMessage(failure, "Could not open investigation."),
            );
        },
      );
    } else {
      void investigations.list(offset).then(
        (value) => {
          if (live) setItems(value);
        },
        (failure) => {
          if (live)
            setError(
              operationMessage(failure, "Could not load investigations."),
            );
        },
      );
    }
    return () => {
      live = false;
    };
  }, [id, offset, version, workspace.workspace.id]);

  async function save(details: Details) {
    setBusy(true);
    setError(undefined);
    try {
      const saved = await investigations.save({
        ...details,
        id: editor === "new" ? undefined : editor?.id,
      });
      setDetail(saved);
      setEditor(undefined);
      setVersion((value) => value + 1);
      if (!id) setSection("Overview");
      window.location.hash = `#/investigations/${saved.id}`;
    } catch (failure) {
      setError(operationMessage(failure, "Could not save investigation."));
    } finally {
      setBusy(false);
    }
  }

  async function connect() {
    if (!connection || busy) return;
    setBusy(true);
    setError(undefined);
    try {
      await databaseService.open(connection.id);
      await workspace.refresh();
    } catch (failure) {
      setError(operationMessage(failure, "Could not connect."));
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    setBusy(true);
    try {
      await investigations.remove(id);
      setDeleting(false);
      setVersion((value) => value + 1);
      window.location.hash = "#/investigations";
    } catch (failure) {
      setDeleting(false);
      setError(operationMessage(failure, "Could not delete investigation."));
    } finally {
      setBusy(false);
    }
  }

  const visible = items.filter(
    (entry) =>
      (!status || entry.status === status) &&
      [entry.title, entry.reference, entry.category, ...entry.tags].some(
        (value) => value.toLowerCase().includes(filter.toLowerCase()),
      ),
  );
  if (order === "title") visible.sort((a, b) => a.title.localeCompare(b.title));
  if (order === "priority")
    visible.sort(
      (a, b) => priorities.indexOf(b.priority) - priorities.indexOf(a.priority),
    );

  return (
    <div className="grid min-w-0 gap-4">
      <header className="flex flex-wrap items-end justify-between gap-2">
        <div>
          <p className="text-xs font-semibold tracking-wide text-workspace-emerald">
            INVESTIGATIONS · READ-ONLY
          </p>
          <h1 className="text-3xl font-semibold tracking-tight">
            {item?.title ?? "Investigations"}
          </h1>
          {item && (
            <p className="text-xs text-workspace-secondary">
              {item.reference} · {label(item.status)} ·{" "}
              {item.connectionName ?? "No connection"}
              {item.environment && ` · ${item.environment}`}
            </p>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          {id ? (
            <a href="#/investigations" className={secondaryButton}>
              All investigations
            </a>
          ) : (
            <button
              type="button"
              className={primaryButton}
              onClick={() => {
                setEditor("new");
                setError(undefined);
              }}
            >
              New investigation
            </button>
          )}
          {item && (
            <a
              href={askHref("investigation", { investigationId: item.id })}
              className={secondaryButton}
            >
              Ask AI
            </a>
          )}
          {item && (
            <button
              type="button"
              className={secondaryButton}
              onClick={() => {
                setEditor(item);
                setError(undefined);
              }}
            >
              Edit details
            </button>
          )}
        </div>
      </header>
      {error && !editor && <Feedback message={error} error />}
      {!id && (
        <>
          <div className="flex flex-wrap gap-2">
            <input
              type="search"
              aria-label="Search investigations"
              placeholder="Search investigations"
              className={fieldControl}
              value={filter}
              onChange={(event) => setFilter(event.target.value)}
            />
            <WorkspaceSelect
              aria-label="Filter status"
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="">All statuses</option>
              {statuses.map((value) => (
                <option value={value} key={value}>
                  {label(value)}
                </option>
              ))}
            </WorkspaceSelect>
            <WorkspaceSelect
              aria-label="Sort investigations"
              value={order}
              onChange={(event) => setOrder(event.target.value)}
            >
              <option value="recent">Last updated</option>
              <option value="title">Title</option>
              <option value="priority">Priority</option>
            </WorkspaceSelect>
          </div>
          <div className="overflow-x-auto rounded-xl border border-workspace-border">
            <table className="w-full min-w-160 text-left text-xs">
              <thead className="bg-workspace-card">
                <tr>
                  {[
                    "Title",
                    "Status",
                    "Priority",
                    "Connection",
                    "Findings",
                    "Last updated",
                  ].map((value) => (
                    <th key={value} scope="col" className="p-3">
                      {value}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {visible.map((entry) => (
                  <tr
                    key={entry.id}
                    className="border-t border-workspace-border"
                  >
                    <td className="p-3">
                      <a
                        className="font-semibold text-workspace-emerald hover:underline"
                        href={`#/investigations/${entry.id}`}
                        onClick={() => {
                          setSection("Overview");
                          setRecord(undefined);
                        }}
                      >
                        {entry.title}
                      </a>
                      <p
                        className="mt-1 text-workspace-muted"
                        title={entry.reference}
                      >
                        {entry.reference.slice(0, 16)} · {entry.category}
                      </p>
                    </td>
                    <td className="p-3 capitalize">{label(entry.status)}</td>
                    <td className="p-3 capitalize">{entry.priority}</td>
                    <td className="p-3">
                      {entry.connectionName ?? "Unassigned"}
                    </td>
                    <td className="p-3">{entry.findingCount}</td>
                    <td className="p-3">
                      {new Date(entry.updatedAt).toLocaleString()}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {!visible.length && (
              <p className="p-4 text-sm text-workspace-secondary">
                No matching investigations.
              </p>
            )}
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              className={secondaryButton}
              disabled={!offset}
              onClick={() => setOffset(offset - 100)}
            >
              Previous
            </button>
            <button
              type="button"
              className={secondaryButton}
              disabled={items.length < 100}
              onClick={() => setOffset(offset + 100)}
            >
              Next
            </button>
          </div>
        </>
      )}
      {item && (
        <>
          <nav
            aria-label="Investigation sections"
            className="flex flex-wrap gap-1 border-b border-workspace-border pb-2"
          >
            {sections.map((value) => (
              <button
                key={value}
                type="button"
                aria-pressed={section === value}
                className={`${secondaryButton} aria-pressed:text-workspace-emerald`}
                onClick={() => setSection(value)}
              >
                {value}
              </button>
            ))}
          </nav>
          {connection && !session && item.status !== "archived" && (
            <button
              type="button"
              disabled={busy || !connection.config.readOnly}
              className={`w-fit ${secondaryButton}`}
              onClick={() => void connect()}
            >
              Connect to {connection.name}
            </button>
          )}
          {section === "Verification" && (
            <VerificationPage key={item.id} investigationId={item.id} />
          )}
          {section === "Overview" && (
            <div className="grid gap-3 rounded-xl border border-workspace-border bg-workspace-card p-4">
              <h2 className="font-semibold">Objective</h2>
              <p className="whitespace-pre-wrap text-sm">
                {item.objective || "No objective recorded."}
              </p>
              {item.description && (
                <p className="whitespace-pre-wrap text-sm text-workspace-secondary">
                  {item.description}
                </p>
              )}
              <p className="text-xs capitalize text-workspace-secondary">
                {item.priority} priority · {item.category}
                {item.tags.length > 0 && ` · ${item.tags.join(", ")}`}
              </p>
              <button
                type="button"
                onClick={() => setDeleting(true)}
                className={`w-fit ${secondaryButton}`}
              >
                Delete investigation
              </button>
            </div>
          )}
          <div hidden={section !== "Queries"}>
            <InvestigationQueries
              key={item.id}
              item={item}
              connected={!!session}
            />
          </div>
          {(section === "Records" || section === "Timeline") && (
            <InvestigationRecords
              key={`${item.id}/${section}/${JSON.stringify(record)}`}
              item={item}
              mode={section === "Records" ? "records" : "timeline"}
              connected={!!session && item.status !== "archived"}
              databaseName={
                session?.databaseName ?? connection?.config.database ?? ""
              }
              initial={section === "Records" ? record : undefined}
            />
          )}
          {(section === "Bookmarks" ||
            section === "Notes" ||
            section === "Findings" ||
            section === "Activity") && (
            <InvestigationEntries
              key={`${item.id}/${section}`}
              item={item}
              kind={
                section === "Bookmarks"
                  ? "bookmark"
                  : section === "Notes"
                    ? "note"
                    : section === "Findings"
                      ? "finding"
                      : "activity"
              }
              openRecord={(record) => {
                setRecord(record);
                setSection("Records");
              }}
            />
          )}
        </>
      )}
      {editor && (
        <WorkspaceDialog
          title={editor === "new" ? "New investigation" : "Edit investigation"}
          close={() => !busy && setEditor(undefined)}
          busy={busy}
        >
          <form
            className="grid gap-3 p-4"
            onSubmit={(event) => {
              event.preventDefault();
              const fields = new FormData(event.currentTarget);
              const value = (name: string) =>
                String(fields.get(name) ?? "").trim();
              void save({
                title: value("title"),
                description: value("description"),
                objective: value("objective"),
                status: (value("status") || "open") as Status,
                priority: value("priority") as Priority,
                category: value("category"),
                connectionId: value("connection") || null,
                tags: value("tags")
                  .split(",")
                  .map((tag) => tag.trim())
                  .filter(Boolean)
                  .slice(0, 20),
              });
            }}
          >
            {error && <Feedback message={error} error />}
            <label className="grid gap-1 text-xs">
              Title
              <input
                autoFocus
                required
                name="title"
                maxLength={160}
                defaultValue={editor === "new" ? "" : editor.title}
                className={fieldControl}
              />
            </label>
            <label className="grid gap-1 text-xs">
              Objective
              <input
                name="objective"
                maxLength={4096}
                defaultValue={editor === "new" ? "" : editor.objective}
                className={fieldControl}
              />
            </label>
            <label className="grid gap-1 text-xs">
              Description
              <textarea
                name="description"
                maxLength={8192}
                defaultValue={editor === "new" ? "" : editor.description}
                className={`min-h-16 ${fieldControl}`}
              />
            </label>
            <label className="grid gap-1 text-xs">
              Read-only connection
              <WorkspaceSelect
                name="connection"
                defaultValue={
                  editor === "new" ? "" : (editor.connectionId ?? "")
                }
              >
                <option value="">Unassigned</option>
                {readOnly.map((value) => (
                  <option key={value.id} value={value.id}>
                    {value.name}
                  </option>
                ))}
              </WorkspaceSelect>
            </label>
            {!readOnly.length && (
              <p className="text-xs text-workspace-secondary">
                Create a read-only connection with a least-privilege role to
                investigate live data.
              </p>
            )}
            <div className="grid gap-2 sm:grid-cols-2">
              <label className="grid gap-1 text-xs">
                Priority
                <WorkspaceSelect
                  name="priority"
                  defaultValue={editor === "new" ? "medium" : editor.priority}
                >
                  {priorities.map((value) => (
                    <option key={value}>{value}</option>
                  ))}
                </WorkspaceSelect>
              </label>
              <label className="grid gap-1 text-xs">
                Category
                <WorkspaceSelect
                  name="category"
                  defaultValue={
                    editor === "new" ? categories[0] : editor.category
                  }
                >
                  {categories.map((value) => (
                    <option key={value}>{value}</option>
                  ))}
                </WorkspaceSelect>
              </label>
            </div>
            {editor !== "new" && (
              <label className="grid gap-1 text-xs">
                Status
                <WorkspaceSelect name="status" defaultValue={editor.status}>
                  {statuses.map((value) => (
                    <option key={value} value={value}>
                      {label(value)}
                    </option>
                  ))}
                </WorkspaceSelect>
              </label>
            )}
            <label className="grid gap-1 text-xs">
              Tags
              <input
                name="tags"
                placeholder="Separate tags with commas"
                defaultValue={editor === "new" ? "" : editor.tags.join(", ")}
                className={fieldControl}
              />
            </label>
            <button
              type="submit"
              disabled={busy}
              className={`w-fit ${primaryButton}`}
            >
              Save investigation
            </button>
          </form>
        </WorkspaceDialog>
      )}
      {deleting && (
        <WorkspaceDialog
          title="Delete investigation?"
          description="This also removes locally stored notes, findings, bookmarks and execution history."
          close={() => !busy && setDeleting(false)}
          busy={busy}
        >
          <div className="flex justify-end p-4">
            <button
              type="button"
              disabled={busy}
              className={secondaryButton}
              onClick={() => void remove()}
            >
              Delete investigation
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </div>
  );
}
