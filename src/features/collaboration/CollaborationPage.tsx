import { useEffect, useState } from "react";
import {
  Field,
  Feedback,
  WorkspaceSelect,
  fieldControl,
  primaryButton,
} from "../../components/ui/WorkspaceControls";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { operationMessage } from "../database/service";
import {
  workspace,
  type RecordItem,
  type Kind,
  type Activity,
  type Provider,
} from "./service";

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
  const [confirmation, setConfirmation] = useState("");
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
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [showActivity, setShowActivity] = useState(false);
  useEffect(() => {
    let live = true;
    void Promise.all([
      workspace<ItemPage>(id, { type: "items" }),
      workspace<Feed>(id, { type: "changes", after: "0" }),
      workspace<Member[]>(id, { type: "members" }),
    ]).then(
      ([page, activity, people]) => {
        if (live) {
          setItems(page.items);
          setNext(page.next);
          setFeed(activity);
          setMembers(people);
        }
      },
      (failure) => {
        if (live)
          setError(
            operationMessage(failure, "Could not load the shared workspace."),
          );
      },
    );
    return () => {
      live = false;
    };
  }, [id]);
  async function update(task: () => Promise<void>) {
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
  async function refresh() {
    const [page, activity] = await Promise.all([
      workspace<ItemPage>(id, { type: "items" }),
      workspace<Feed>(id, { type: "changes", after: "0" }),
    ]);
    setItems(page.items);
    setNext(page.next);
    setFeed(activity);
    setSelected((previous) =>
      page.items.find((item) => item.id === previous?.id),
    );
  }
  function edit(kind: Kind, parentId: string | null, item?: RecordItem) {
    setEditor({ kind, parentId, item, key: crypto.randomUUID() });
  }
  return (
    <>
      {error && <Feedback message={error} error />}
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
          onClick={() => void update(refresh)}
        >
          Refresh
        </button>
      </nav>
      {showActivity ? (
        <div className={card}>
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
      ) : (
        <div className="grid gap-4 lg:grid-cols-2">
          <div className={card}>
            {canWrite && (
              <div className="flex flex-wrap gap-2">
                <button
                  className={secondaryButton}
                  onClick={() => edit("investigation", null)}
                >
                  New investigation
                </button>
                <button
                  className={secondaryButton}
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
                    setSelected(item);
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
                    setItems([...items, ...page.items]);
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
              submit={(input) =>
                void update(async () => {
                  await workspace(id, input);
                  setEditor(undefined);
                  await refresh();
                })
              }
              cancel={() => setEditor(undefined)}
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
                            setConfirmation("");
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
                          if (delivery)
                            void update(async () => {
                              await workspace(id, {
                                type: "notify_provider",
                                investigationId: selected.id,
                                provider: delivery,
                                approved: true,
                              });
                              setConfirmation(
                                "Investigation reference delivered.",
                              );
                            });
                        }}
                      >
                        Send reference
                      </button>
                      {confirmation && <p role="status">{confirmation}</p>}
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
                          <strong>
                            {String(item.data.title ?? item.kind)}
                          </strong>
                          <p className="whitespace-pre-wrap break-words">
                            {String(item.data.body ?? "")}
                          </p>
                          {canEdit(item) && (
                            <button
                              className={secondaryButton}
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
      )}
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
  submit,
  cancel,
}: {
  kind: Kind;
  item?: RecordItem;
  parentId: string | null;
  members: Member[];
  busy: boolean;
  submit: (value: Save) => void;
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
  return (
    <form
      className={card}
      onSubmit={(event) => {
        event.preventDefault();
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
      {kind !== "review" && kind !== "comment" && (
        <Field label="Title">
          <input
            className={fieldControl}
            required
            maxLength={160}
            value={title}
            onChange={(event) => setTitle(event.target.value)}
          />
        </Field>
      )}
      <Field label={kind === "evidence" ? "Evidence text" : "Content"}>
        <textarea
          className={fieldControl}
          rows={5}
          required={kind !== "investigation" && kind !== "playbook"}
          maxLength={8000}
          value={body}
          onChange={(event) => setBody(event.target.value)}
        />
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
                  maxLength={160}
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
              </Field>
              <Field label="Instructions">
                <textarea
                  className={fieldControl}
                  required
                  rows={3}
                  maxLength={1000}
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
              </Field>
              <button
                type="button"
                disabled={steps.length === 1}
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
            disabled={steps.length >= 12}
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
          checked={shared}
          onChange={(event) => setShared(event.target.checked)}
        />{" "}
        Share this content with workspace members
      </label>
      <div className="flex gap-2">
        <button className={primaryButton} disabled={busy || !shared}>
          Save shared content
        </button>
        <button type="button" className={secondaryButton} onClick={cancel}>
          Cancel
        </button>
      </div>
    </form>
  );
}
