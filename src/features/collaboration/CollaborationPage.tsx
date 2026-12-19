import { useCallback, useEffect, useRef, useState } from "react";
import {
  Field,
  Feedback,
  WorkspaceSelect,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { errorCode, operationMessage } from "../database/service";
import {
  workspace,
  type RecordItem,
  type RecordDetail,
  type Kind,
  type Activity,
  type Provider,
} from "./service";
import { validateSharedInput } from "./validation";

import { GitHubSignIn } from "../startup/WelcomeScreen";
import type { HubAuthentication } from "../startup/useHubAuthentication";

const kinds: Kind[] = ["finding", "comment", "review", "evidence", "report"];
const choices: Partial<Record<Kind, string[]>> = {
  investigation: ["open", "review", "closed"],
  finding: ["medium", "low", "high", "critical"],
  review: ["changes_requested", "approved"],
};
const card =
  "grid min-w-0 content-start gap-3 rounded-xl border border-workspace-border p-4";

export default function CollaborationPage({
  auth,
}: {
  auth: HubAuthentication;
}) {
  const { session } = auth;
  const [selected, setActive] = useState("");
  const team =
    session?.workspaces.find(({ id }) => id === selected) ??
    session?.workspaces[0];
  const active = team?.id ?? "";

  return (
    <section className="grid min-w-0 content-start gap-4 p-5">
      <header>
        <h1 className="text-3xl font-semibold tracking-tight">Collaboration</h1>
        <p className="text-workspace-secondary">
          Connect to your organization’s RowBeacon Hub to share investigations.
        </p>
      </header>
      {session && auth.error && <Feedback message={auth.error} error />}
      {session && auth.notice && <Feedback message={auth.notice} />}
      {!session ? (
        <div className={card + " max-w-lg"}>
          <GitHubSignIn auth={auth} />
        </div>
      ) : (
        <>
          <div className="flex flex-wrap items-end gap-3">
            <Field label={`Workspace · ${session.user.name}`}>
              <WorkspaceSelect
                value={active}
                onChange={(event) => setActive(event.target.value)}
              >
                {!session.workspaces.length && (
                  <option value="">No workspaces</option>
                )}
                {session.workspaces.map(({ id, name }) => (
                  <option key={id} value={id}>
                    {name}
                  </option>
                ))}
              </WorkspaceSelect>
            </Field>
            <button
              type="button"
              className={secondaryButton}
              onClick={() => void auth.openBrowser()}
            >
              Manage account
            </button>
            <button
              type="button"
              disabled={auth.busy}
              className={secondaryButton}
              onClick={() => void auth.refresh()}
            >
              Refresh workspaces
            </button>
            <button
              type="button"
              disabled={auth.busy}
              className={secondaryButton}
              onClick={() => void auth.disconnect()}
            >
              Sign out
            </button>
          </div>
          {team && (
            <SharedWorkspace
              key={team.id + ":" + team.role}
              id={team.id}
              userId={session.user.id}
              roles={team.role}
            />
          )}
        </>
      )}
    </section>
  );
}

type ItemPage = { items: RecordItem[]; next: string | null };
type Feed = { changes: Activity[]; next: string; more: boolean };
type Member = { id: string; name: string; role: string };

function visibleRecord(detail: RecordDetail): RecordItem | undefined {
  if (detail.deleted || !detail.data) return undefined;
  return {
    id: detail.id,
    parentId: detail.parentId,
    authorId: detail.authorId,
    kind: detail.kind,
    version: detail.version,
    data: detail.data,
  };
}

function reconcileRecord(
  items: RecordItem[],
  id: string,
  latest: RecordItem | undefined,
): RecordItem[] {
  if (!latest) return items.filter((item) => item.id !== id);
  if (!items.some((item) => item.id === id)) return [...items, latest];
  return items.map((item) => (item.id === id ? latest : item));
}

function SharedWorkspace({
  id,
  userId,
  roles,
}: {
  id: string;
  userId: string;
  roles: string;
}) {
  const roleSet = new Set(roles.split(","));
  const manager = roleSet.has("admin") || roleSet.has("owner");
  const canReview = manager || roleSet.has("reviewer");
  const canWrite =
    canReview || roleSet.has("member") || roleSet.has("investigator");
  const canEdit = (item: RecordItem) =>
    canWrite &&
    (manager || item.authorId === userId) &&
    (item.kind !== "review" || canReview);
  const [providers, setProviders] = useState<Provider[]>([]);
  const [delivery, setDelivery] = useState<Provider>();
  const [deliveryResult, setDeliveryResult] = useState<{
    investigationId: string;
    provider: Provider;
    revision: number;
  }>();
  const deliveryRevision = useRef(0);
  const deliveryRef = useRef(delivery);
  useEffect(() => {
    deliveryRef.current = delivery;
  }, [delivery]);
  useEffect(() => {
    let live = true;
    if (manager)
      void workspace<Provider[]>(id, { type: "integrations" }).then(
        (values) => {
          if (live) setProviders(values);
        },
        () => {
          if (live) setProviders([]);
        },
      );
    return () => {
      live = false;
    };
  }, [id, manager]);
  const [items, setItems] = useState<RecordItem[]>([]);
  const [next, setNext] = useState<string | null>();
  const [feed, setFeed] = useState<Feed>();
  const [members, setMembers] = useState<Member[]>([]);
  const [selected, setSelected] = useState<RecordItem>();
  const [editor, setEditor] = useState<{
    kind: Kind;
    item?: RecordItem;
    parentId: string | null;
    key: string;
  }>();
  const [editorFeedback, setEditorFeedback] = useState<{
    key: string;
    message: string;
  }>();
  const [editorConflict, setEditorConflict] = useState<{
    key: string;
    item: RecordItem;
  }>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [showActivity, setShowActivity] = useState(false);
  const [refreshWarning, setRefreshWarning] = useState(false);
  const readRevision = useRef({
    items: 0,
    feed: 0,
    members: 0,
    selection: 0,
  });
  const currentData = useRef({ items, feed, selected });
  useEffect(() => {
    currentData.current = { items, feed, selected };
  }, [feed, items, selected]);
  const live = useRef(true);
  async function update(task: () => Promise<unknown>) {
    setBusy(true);
    setError("");
    try {
      await task();
    } catch (failure) {
      setError(
        operationMessage(failure, "Could not update the shared workspace."),
      );
    } finally {
      setBusy(false);
    }
  }
  const loadItems = useCallback(
    async (preserveRange: boolean) => {
      const revision = ++readRevision.current.items;
      const loadedThrough = preserveRange
        ? currentData.current.items[currentData.current.items.length - 1]?.id
        : undefined;
      const selection = preserveRange
        ? currentData.current.selected
        : undefined;
      const selectionRevision = selection && ++readRevision.current.selection;

      const [list, detail] = await Promise.allSettled([
        (async () => {
          let page = await workspace<ItemPage>(id, { type: "items" });
          const loaded = [...page.items];
          while (
            loadedThrough &&
            page.next &&
            page.next.localeCompare(loadedThrough) < 0
          ) {
            page = await workspace<ItemPage>(id, {
              type: "items",
              after: page.next,
            });
            loaded.push(...page.items);
          }
          return { items: loaded, next: page.next };
        })(),
        selection &&
          workspace<RecordDetail>(id, { type: "item", id: selection.id }),
      ]);
      if (!live.current || revision !== readRevision.current.items) return true;

      let reconcile: { id: string; item?: RecordItem } | undefined;
      let detailFailed = false;
      if (selection && selectionRevision === readRevision.current.selection) {
        if (detail.status === "fulfilled" && detail.value) {
          reconcile = { id: selection.id, item: visibleRecord(detail.value) };
        } else if (detail.status === "rejected") {
          if (errorCode(detail.reason) === "SHARED_ITEM_UNAVAILABLE") {
            reconcile = { id: selection.id };
          } else {
            setError(
              operationMessage(
                detail.reason,
                "Could not refresh the selected item.",
              ),
            );
            detailFailed = true;
          }
        }
      }

      if (reconcile) {
        const { id, item } = reconcile;
        setSelected((current) => (current?.id === id ? item : current));
      }
      if (list.status === "fulfilled") {
        const { items: loaded, next } = list.value;
        setItems(
          reconcile
            ? reconcileRecord(loaded, reconcile.id, reconcile.item)
            : loaded,
        );
        setNext(next);
      } else {
        if (reconcile) {
          const { id, item } = reconcile;
          setItems((current) => reconcileRecord(current, id, item));
        }
        if (!detailFailed) {
          setError(
            operationMessage(
              list.reason,
              "Could not load shared workspace items.",
            ),
          );
        }
      }
      return list.status === "fulfilled" && !detailFailed;
    },
    [id],
  );
  const loadFeed = useCallback(
    async (preservePosition: boolean) => {
      const revision = ++readRevision.current.feed;
      const loadedThrough = preservePosition
        ? (currentData.current.feed?.next ?? "0")
        : "0";
      try {
        let page = await workspace<Feed>(id, {
          type: "changes",
          after: "0",
        });
        const changes = [...page.changes];
        while (page.more && BigInt(page.next) < BigInt(loadedThrough)) {
          page = await workspace<Feed>(id, {
            type: "changes",
            after: page.next,
          });
          changes.push(...page.changes);
        }
        if (live.current && revision === readRevision.current.feed)
          setFeed({ ...page, changes });
        return true;
      } catch (failure) {
        if (live.current && revision === readRevision.current.feed)
          setError(
            operationMessage(failure, "Could not load workspace activity."),
          );
        return false;
      }
    },
    [id],
  );
  const loadMembers = useCallback(async () => {
    const revision = ++readRevision.current.members;
    try {
      const people = await workspace<Member[]>(id, { type: "members" });
      if (live.current && revision === readRevision.current.members)
        setMembers(people);
      return true;
    } catch (failure) {
      if (live.current && revision === readRevision.current.members)
        setError(
          operationMessage(failure, "Could not load workspace members."),
        );
      return false;
    }
  }, [id]);
  const refresh = useCallback(async () => {
    setError("");
    const results = await Promise.all([
      loadItems(true),
      loadFeed(true),
      loadMembers(),
    ]);
    const success = results.every(Boolean);
    if (success) setRefreshWarning(false);
    return success;
  }, [loadFeed, loadItems, loadMembers]);
  useEffect(() => {
    live.current = true;
    void loadItems(false);
    void loadFeed(false);
    void loadMembers();
    const revisions = readRevision.current;
    return () => {
      live.current = false;
      revisions.items++;
      revisions.feed++;
      revisions.members++;
      revisions.selection++;
    };
  }, [loadFeed, loadItems, loadMembers]);
  function selectItem(item?: RecordItem) {
    readRevision.current.selection++;
    deliveryRevision.current++;
    setDeliveryResult(undefined);
    setSelected(item);
  }
  function edit(kind: Kind, parentId: string | null, item?: RecordItem) {
    setEditor({ kind, parentId, item, key: crypto.randomUUID() });
    setEditorFeedback(undefined);
    setEditorConflict(undefined);
  }
  async function save(input: Save, editorKey: string) {
    setBusy(true);
    setError("");
    setEditorFeedback(undefined);
    setRefreshWarning(false);
    try {
      await workspace(id, input);
    } catch (failure) {
      let message = operationMessage(failure, "Could not save shared content.");
      if (errorCode(failure) === "SHARED_ITEM_CONFLICT") {
        try {
          const latest = await workspace<RecordDetail>(id, {
            type: "item",
            id: input.id,
          });
          const currentItem = visibleRecord(latest);
          if (!currentItem) {
            message =
              "This item was deleted by another member. Your draft is still open.";
          } else {
            setEditorConflict({
              key: editorKey,
              item: currentItem,
            });
            message =
              "This item changed in the Hub. Compare the current version or reload it before saving.";
          }
        } catch (readFailure) {
          message =
            errorCode(readFailure) === "SHARED_ITEM_UNAVAILABLE"
              ? "This item is no longer available. Your draft is still open."
              : "This item changed, but its current version could not be loaded. Your draft is still open.";
        }
      }
      setEditorFeedback({ key: editorKey, message });
      setBusy(false);
      return;
    }
    setEditor((current) => (current?.key === editorKey ? undefined : current));
    setEditorFeedback((current) =>
      current?.key === editorKey ? undefined : current,
    );
    setEditorConflict((current) =>
      current?.key === editorKey ? undefined : current,
    );
    try {
      if (!(await refresh())) setRefreshWarning(true);
    } finally {
      setBusy(false);
    }
  }
  function reloadConflict(editorKey: string, latest: RecordItem) {
    if (
      !window.confirm(
        "Reloading the current version will replace this draft. Continue?",
      )
    )
      return;
    setEditor((current) =>
      current?.key === editorKey
        ? { ...current, item: latest, key: crypto.randomUUID() }
        : current,
    );
    setEditorFeedback(undefined);
    setEditorConflict(undefined);
  }
  return (
    <>
      {error && <Feedback message={error} error />}
      {refreshWarning && (
        <div className="flex flex-wrap items-center gap-2" role="status">
          <p>Saved, but could not refresh the shared workspace.</p>
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void update(async () => {
                if (!(await refresh())) setRefreshWarning(true);
              })
            }
          >
            Retry refresh
          </button>
        </div>
      )}
      <nav className="flex flex-wrap gap-2" aria-label="Shared workspace views">
        <button
          type="button"
          className={secondaryButton}
          aria-pressed={!showActivity}
          onClick={() => setShowActivity(false)}
        >
          Shared work
        </button>
        <button
          type="button"
          className={secondaryButton}
          aria-pressed={showActivity}
          onClick={() => setShowActivity(true)}
        >
          Activity and notifications
        </button>
        <button
          type="button"
          className={secondaryButton}
          disabled={busy}
          onClick={() =>
            void update(async () => {
              await refresh();
            })
          }
        >
          Refresh
        </button>
      </nav>
      <div className={showActivity ? card : "hidden"}>
        {feed?.changes.map((entry) => (
          <p key={entry.cursor}>
            {entry.kind} ·{" "}
            {entry.deleted ? "removed" : `version ${entry.version}`} ·{" "}
            {new Date(entry.createdAt).toLocaleString()}
            {entry.unread ? " · Unread" : ""}
          </p>
        ))}
        {feed && !feed.changes.length && <p>No workspace activity yet.</p>}
        {feed?.more && (
          <button
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void update(async () => {
                const page = await workspace<Feed>(id, {
                  type: "changes",
                  after: feed.next,
                });
                setFeed({
                  ...page,
                  changes: [...feed.changes, ...page.changes],
                });
              })
            }
          >
            Load more activity
          </button>
        )}
        {feed?.changes.some((entry) => entry.unread) && (
          <button
            className={secondaryButton}
            disabled={busy}
            onClick={() =>
              void update(async () => {
                await workspace(id, {
                  type: "mark_read",
                  through: feed.next,
                });
                setFeed({
                  ...feed,
                  changes: feed.changes.map((entry) => ({
                    ...entry,
                    unread: false,
                  })),
                });
              })
            }
          >
            Mark loaded activity as read
          </button>
        )}
      </div>
      <div className={showActivity ? "hidden" : "grid gap-4 lg:grid-cols-2"}>
        <div className={card}>
          {canWrite && (
            <div className="flex flex-wrap gap-2">
              <button
                className={secondaryButton}
                disabled={busy}
                onClick={() => edit("investigation", null)}
              >
                New investigation
              </button>
              <button
                className={secondaryButton}
                disabled={busy}
                onClick={() => edit("playbook", null)}
              >
                Share playbook
              </button>
            </div>
          )}
          {items
            .filter((item) => !item.parentId)
            .map((item) => (
              <button
                type="button"
                key={item.id}
                className={secondaryButton}
                aria-pressed={selected?.id === item.id}
                onClick={() => {
                  selectItem(item);
                  setEditor(undefined);
                }}
              >
                {String(item.data.title ?? item.kind)}
              </button>
            ))}
          {next && (
            <button
              className={secondaryButton}
              disabled={busy}
              onClick={() =>
                void update(async () => {
                  const page = await workspace<ItemPage>(id, {
                    type: "items",
                    after: next,
                  });
                  setItems((current) => [...current, ...page.items]);
                  setNext(page.next);
                })
              }
            >
              Load more shared work
            </button>
          )}
        </div>
        {editor ? (
          <SharedEditor
            key={editor.key}
            kind={editor.kind}
            item={editor.item}
            parentId={editor.parentId}
            members={members}
            busy={busy}
            error={
              editorFeedback?.key === editor.key
                ? editorFeedback.message
                : undefined
            }
            conflict={
              editorConflict?.key === editor.key
                ? editorConflict.item
                : undefined
            }
            submit={(input) => void save(input, editor.key)}
            reloadConflict={(latest) => reloadConflict(editor.key, latest)}
            cancel={() => {
              setEditor(undefined);
              setEditorFeedback(undefined);
              setEditorConflict(undefined);
            }}
          />
        ) : (
          selected && (
            <article className={card}>
              <h2 className="font-semibold">
                {String(selected.data.title ?? selected.kind)}
              </h2>
              <p className="whitespace-pre-wrap break-words">
                {String(selected.data.description ?? "")}
              </p>
              {Array.isArray(selected.data.steps) && (
                <ol className="list-decimal pl-5">
                  {selected.data.steps.map((step, index) => (
                    <li key={index}>
                      {String(step.title)} · {String(step.instructions)}
                    </li>
                  ))}
                </ol>
              )}
              {canEdit(selected) && (
                <button
                  className={secondaryButton}
                  disabled={busy}
                  onClick={() => edit(selected.kind, null, selected)}
                >
                  Edit shared {selected.kind}
                </button>
              )}
              {selected.kind === "investigation" && providers.length > 0 && (
                <details>
                  <summary className="cursor-pointer">
                    Send investigation reference
                  </summary>
                  <div className="grid gap-2 pt-2">
                    <Field label="Provider">
                      <WorkspaceSelect
                        value={delivery ?? ""}
                        onChange={(event) => {
                          setDelivery(
                            (event.target.value || undefined) as
                              Provider | undefined,
                          );
                          deliveryRevision.current++;
                          setDeliveryResult(undefined);
                        }}
                      >
                        <option value="">Select a configured provider</option>
                        {providers.map((provider) => (
                          <option key={provider} value={provider}>
                            {provider}
                          </option>
                        ))}
                      </WorkspaceSelect>
                    </Field>
                    <p className="text-xs text-workspace-secondary">
                      The configured destination receives the investigation
                      identifier and version.
                    </p>
                    <button
                      className={secondaryButton}
                      disabled={!delivery || busy}
                      onClick={() => {
                        if (delivery) {
                          const submittedProvider = delivery;
                          const submittedId = selected.id;
                          const revision = ++deliveryRevision.current;
                          setDeliveryResult(undefined);
                          void update(async () => {
                            await workspace(id, {
                              type: "notify_provider",
                              investigationId: submittedId,
                              provider: submittedProvider,
                              approved: true,
                            });
                            if (
                              deliveryRevision.current === revision &&
                              currentData.current.selected?.id ===
                                submittedId &&
                              deliveryRef.current === submittedProvider
                            )
                              setDeliveryResult({
                                investigationId: submittedId,
                                provider: submittedProvider,
                                revision,
                              });
                          });
                        }
                      }}
                    >
                      Send reference
                    </button>
                    {deliveryResult?.revision === deliveryRevision.current &&
                      deliveryResult.investigationId === selected.id &&
                      deliveryResult.provider === delivery && (
                        <p role="status">Investigation reference delivered.</p>
                      )}
                  </div>
                </details>
              )}
              {selected.kind === "investigation" && (
                <>
                  {canWrite && (
                    <div className="flex flex-wrap gap-2">
                      {kinds
                        .filter(
                          (kind) =>
                            kind !== "review" ||
                            (canReview && selected.authorId !== userId),
                        )
                        .map((kind) => (
                          <button
                            key={kind}
                            className={secondaryButton}
                            disabled={busy}
                            onClick={() => edit(kind, selected.id)}
                          >
                            Add {kind}
                          </button>
                        ))}
                    </div>
                  )}
                  {items
                    .filter((item) => item.parentId === selected.id)
                    .map((item) => (
                      <article key={item.id} className={card}>
                        <strong>{String(item.data.title ?? item.kind)}</strong>
                        <p className="whitespace-pre-wrap break-words">
                          {String(item.data.body ?? "")}
                        </p>
                        {item.kind === "review" && (
                          <p>
                            Decision:{" "}
                            {String(item.data.decision ?? "unknown").replace(
                              /_/g,
                              " ",
                            )}
                          </p>
                        )}
                        {canEdit(item) && (
                          <button
                            className={secondaryButton}
                            disabled={busy}
                            onClick={() => edit(item.kind, selected.id, item)}
                          >
                            Edit {item.kind}
                          </button>
                        )}
                      </article>
                    ))}
                </>
              )}
            </article>
          )
        )}
      </div>
    </>
  );
}

type Save = Extract<Parameters<typeof workspace>[1], { type: "save" }>;
function SharedEditor({
  kind,
  item,
  parentId,
  members,
  busy,
  error,
  conflict,
  submit,
  reloadConflict,
  cancel,
}: {
  kind: Kind;
  item?: RecordItem;
  parentId: string | null;
  members: Member[];
  busy: boolean;
  error?: string;
  conflict?: RecordItem;
  submit: (value: Save) => void;
  reloadConflict: (latest: RecordItem) => void;
  cancel: () => void;
}) {
  const [title, setTitle] = useState(String(item?.data.title ?? ""));
  const [body, setBody] = useState(
    String(item?.data.body ?? item?.data.description ?? ""),
  );
  const [steps, setSteps] = useState(() => {
    const saved = item?.data.steps;
    return Array.isArray(saved)
      ? saved.map((step) => ({
          id: crypto.randomUUID(),
          title: String(step.title ?? ""),
          instructions: String(step.instructions ?? ""),
        }))
      : [{ id: crypto.randomUUID(), title: "", instructions: "" }];
  });
  const [option, setOption] = useState(
    String(
      item?.data.status ??
        item?.data.severity ??
        item?.data.decision ??
        choices[kind]?.[0] ??
        "",
    ),
  );
  const [assignee, setAssignee] = useState(String(item?.data.assigneeId ?? ""));
  const [shared, setShared] = useState(false);
  const [id] = useState(() => item?.id ?? crypto.randomUUID());
  const [retry, setRetry] = useState<{ payload: string; mutationId: string }>();
  const [fieldErrors, setFieldErrors] = useState<
    ReturnType<typeof validateSharedInput>
  >({});
  return (
    <form
      className={card}
      onSubmit={(event) => {
        event.preventDefault();
        if (busy) return;
        const validation = validateSharedInput({ kind, title, body, steps });
        setFieldErrors(validation);
        if (Object.keys(validation).length) return;
        const payload = JSON.stringify([
          title,
          body,
          option,
          assignee,
          kind === "playbook" ? steps : null,
        ]);
        const mutationId =
          retry?.payload === payload ? retry.mutationId : crypto.randomUUID();
        setRetry({ payload, mutationId });
        submit({
          type: "save",
          id,
          parentId,
          mutationId,
          baseVersion: item?.version ?? 0,
          kind,
          title,
          body,
          option: option || null,
          assigneeId: assignee || null,
          explicitShare: shared,
          steps:
            kind === "playbook"
              ? steps.map(({ title, instructions }) => ({
                  title,
                  instructions,
                }))
              : undefined,
        });
      }}
    >
      <h2 className="font-semibold">
        {item ? "Edit" : "Share"} {kind}
      </h2>
      {error && <Feedback message={error} error />}
      {conflict && (
        <section className={card} aria-label="Current shared version">
          <h3 className="font-semibold">
            Current Hub version · {conflict.version}
          </h3>
          <p>
            {String(
              conflict.data.title ??
                conflict.data.decision ??
                conflict.data.kind ??
                conflict.kind,
            )}
          </p>
          <p className="whitespace-pre-wrap break-words">
            {String(
              conflict.data.body ??
                conflict.data.description ??
                conflict.data.instructions ??
                "",
            )}
          </p>
          {Array.isArray(conflict.data.steps) && (
            <ol className="grid list-decimal gap-2 pl-5">
              {conflict.data.steps.map((step, index) => (
                <li key={index}>
                  <p className="font-medium">{String(step.title ?? "")}</p>
                  <p className="whitespace-pre-wrap break-words">
                    {String(step.instructions ?? "")}
                  </p>
                </li>
              ))}
            </ol>
          )}
          <button
            type="button"
            className={secondaryButton}
            disabled={busy}
            onClick={() => reloadConflict(conflict)}
          >
            Reload current version and replace draft
          </button>
        </section>
      )}
      {kind !== "review" && kind !== "comment" && (
        <Field label="Title">
          <input
            className={fieldControl}
            required
            disabled={busy}
            value={title}
            onChange={(event) => setTitle(event.target.value)}
          />
          {fieldErrors.title && (
            <p role="alert" className="text-sm text-workspace-destructive">
              {fieldErrors.title}
            </p>
          )}
        </Field>
      )}
      <Field label={kind === "evidence" ? "Evidence text" : "Content"}>
        <textarea
          className={fieldControl}
          rows={5}
          required={kind !== "investigation" && kind !== "playbook"}
          disabled={busy}
          value={body}
          onChange={(event) => setBody(event.target.value)}
        />
        {fieldErrors.body && (
          <p role="alert" className="text-sm text-workspace-destructive">
            {fieldErrors.body}
          </p>
        )}
      </Field>
      {kind === "playbook" && (
        <div className="grid gap-2">
          {steps.map((step, index) => (
            <fieldset className={card} key={step.id}>
              <legend>Step {index + 1}</legend>
              <Field label="Step title">
                <input
                  className={fieldControl}
                  required
                  disabled={busy}
                  value={step.title}
                  onChange={(event) =>
                    setSteps(
                      steps.map((entry) =>
                        entry.id === step.id
                          ? { ...entry, title: event.target.value }
                          : entry,
                      ),
                    )
                  }
                />
                {fieldErrors[`steps.${index}.title`] && (
                  <p
                    role="alert"
                    className="text-sm text-workspace-destructive"
                  >
                    {fieldErrors[`steps.${index}.title`]}
                  </p>
                )}
              </Field>
              <Field label="Instructions">
                <textarea
                  className={fieldControl}
                  required
                  rows={3}
                  disabled={busy}
                  value={step.instructions}
                  onChange={(event) =>
                    setSteps(
                      steps.map((entry) =>
                        entry.id === step.id
                          ? { ...entry, instructions: event.target.value }
                          : entry,
                      ),
                    )
                  }
                />
                {fieldErrors[`steps.${index}.instructions`] && (
                  <p
                    role="alert"
                    className="text-sm text-workspace-destructive"
                  >
                    {fieldErrors[`steps.${index}.instructions`]}
                  </p>
                )}
              </Field>
              <button
                type="button"
                disabled={busy || steps.length === 1}
                className={secondaryButton}
                onClick={() =>
                  setSteps(steps.filter((entry) => entry.id !== step.id))
                }
              >
                Remove step
              </button>
            </fieldset>
          ))}
          <button
            type="button"
            disabled={busy || steps.length >= 12}
            className={secondaryButton}
            onClick={() =>
              setSteps([
                ...steps,
                { id: crypto.randomUUID(), title: "", instructions: "" },
              ])
            }
          >
            Add step
          </button>
        </div>
      )}
      {choices[kind] && (
        <Field
          label={
            kind === "investigation"
              ? "Status"
              : kind === "review"
                ? "Decision"
                : "Severity"
          }
        >
          <WorkspaceSelect
            disabled={busy}
            value={option}
            onChange={(event) => setOption(event.target.value)}
          >
            {choices[kind].map((value) => (
              <option key={value} value={value}>
                {value.replace(/_/g, " ")}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
      )}
      {kind === "investigation" && (
        <Field label="Assigned member">
          <WorkspaceSelect
            disabled={busy}
            value={assignee}
            onChange={(event) => setAssignee(event.target.value)}
          >
            <option value="">Unassigned</option>
            {members.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </WorkspaceSelect>
        </Field>
      )}
      <label className="workspace-choice">
        <input
          type="checkbox"
          disabled={busy}
          checked={shared}
          onChange={(event) => setShared(event.target.checked)}
        />{" "}
        Share this content with workspace members
      </label>
      <div className="flex gap-2">
        <button
          className={primaryButton}
          disabled={busy || !shared || !!conflict}
        >
          Save shared content
        </button>
        <button type="button" className={secondaryButton} onClick={cancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}
