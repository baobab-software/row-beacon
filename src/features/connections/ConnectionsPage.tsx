import {
  Database,
  Ellipsis,
  LayoutGrid,
  List,
  Link,
  Plus,
  Search,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import {
  controlFocus,
  NewConnectionButton,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  EmptyState,
  Feedback,
  fieldControl,
  workspacePanel,
  WorkspaceDialog,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import { formatActivity } from "../workspace/workspaceState";
import { useDatabaseWorkspace } from "../database/context";
import {
  connectionLocation,
  engineOptions,
  engines,
  environmentOptions,
  environments,
} from "../database/engines";
import { databaseService, operationMessage } from "../database/service";
import type { ConnectionProfile, Engine, Environment } from "../database/types";

type ViewMode = "grid" | "list";
type SortOrder = "recent" | "name" | "created";
const viewPreference = "rowbeacon.connections.view";

function initialView(): ViewMode {
  try {
    return localStorage.getItem(viewPreference) === "list" ? "list" : "grid";
  } catch {
    return "grid";
  }
}

interface ProfileItemProps {
  profile: ConnectionProfile;
  view: ViewMode;
  busy: boolean;
  open: () => void;
  actions: { label: string; run: () => void; destructive?: boolean }[];
}

function ProfileItem({ profile, view, busy, open, actions }: ProfileItemProps) {
  const engine = engines[profile.config.engine];
  const environment = environments[profile.environment];
  const location = connectionLocation(profile.config);
  const lastUsed = profile.lastConnectedAt
    ? formatActivity(Date.parse(profile.lastConnectedAt), new Date())
    : "Never used";
  const connected = profile.sessionStatus === "connected";
  const connecting =
    profile.sessionStatus === "connecting" ||
    profile.sessionStatus === "disconnecting";
  const compact = view === "list";
  return (
    <li
      className={`${workspacePanel} relative p-4 ${compact ? "flex flex-wrap items-center gap-x-5 gap-y-3" : ""}`}
    >
      <div
        className={`flex min-w-0 items-center gap-3 ${compact ? "flex-1 basis-42" : "pr-8"}`}
      >
        <span className="grid size-10 shrink-0 place-items-center rounded-lg border border-workspace-border bg-workspace-elevated">
          <img src={engine.logo} alt="" className="size-6 object-contain" />
        </span>
        <div className="min-w-0">
          <h2 className="truncate text-sm font-semibold" title={profile.name}>
            {profile.name}
          </h2>
          <p
            className="truncate text-xs text-workspace-secondary"
            title={location}
          >
            {location}
          </p>
        </div>
      </div>
      <div
        className={`flex flex-wrap items-center gap-x-3 gap-y-1 text-[11px] text-workspace-secondary ${compact ? "" : "mt-3.5"}`}
      >
        <span>{engine.label}</span>
        <span
          className={`rounded-md px-2 py-1 font-semibold ${environment.style}`}
        >
          {environment.label}
        </span>
        {connected && (
          <span className="inline-flex items-center gap-1 rounded-md bg-workspace-emerald/12 px-2 py-1 font-semibold text-workspace-emerald">
            <span className="size-1.5 rounded-full bg-workspace-emerald" />
            Connected
          </span>
        )}
        {connecting && (
          <span className="rounded-md bg-workspace-warning/12 px-2 py-1 font-semibold text-workspace-warning">
            {profile.sessionStatus === "connecting"
              ? "Connecting…"
              : "Disconnecting…"}
          </span>
        )}
        {profile.color && (
          <span
            aria-label="Connection colour"
            className="size-2.5 rounded-full"
            style={{ backgroundColor: profile.color }}
          />
        )}
      </div>
      <div
        className={`flex items-center justify-between gap-3 ${compact ? "ml-auto" : "mt-4 border-t border-workspace-border pt-3"}`}
      >
        <span className="text-[11px] text-workspace-muted">{lastUsed}</span>
        <button
          type="button"
          disabled={busy || connecting}
          onClick={open}
          className={`cursor-pointer disabled:opacity-50 ${secondaryButton}`}
        >
          {connected ? "Disconnect" : connecting ? "Working…" : "Open"}
        </button>
        <details
          className={compact ? "relative" : "absolute top-4 right-4"}
          onBlur={(event) => {
            if (!event.currentTarget.contains(event.relatedTarget))
              event.currentTarget.open = false;
          }}
          onKeyDown={(event) => {
            if (event.key !== "Escape") return;
            event.currentTarget.open = false;
            event.currentTarget.querySelector("summary")?.focus();
          }}
        >
          <summary
            aria-label={`Actions for ${profile.name}`}
            className={`grid size-8 cursor-pointer list-none place-items-center rounded-lg border border-workspace-border hover:bg-workspace-elevated [&::-webkit-details-marker]:hidden ${controlFocus}`}
          >
            <Ellipsis size={16} aria-hidden="true" />
          </summary>
          <div className="absolute top-full right-0 z-20 mt-1 w-40 rounded-lg border border-workspace-border bg-workspace-elevated p-1.5 shadow-lg">
            {actions.map((action) => (
              <button
                key={action.label}
                type="button"
                disabled={busy}
                onClick={(event) => {
                  event.currentTarget
                    .closest("details")
                    ?.removeAttribute("open");
                  action.run();
                }}
                className={`block w-full cursor-pointer rounded-md px-2.5 py-2 text-left text-xs hover:bg-workspace-panel disabled:opacity-50 ${action.destructive ? "text-workspace-destructive" : ""} ${controlFocus}`}
              >
                {action.label}
              </button>
            ))}
          </div>
        </details>
      </div>
    </li>
  );
}

export default function ConnectionsPage() {
  const workspace = useDatabaseWorkspace();
  const [query, setQuery] = useState("");
  const [environment, setEnvironment] = useState<Environment | "">("");
  const [engine, setEngine] = useState<Engine | "">("");
  const [sort, setSort] = useState<SortOrder>("recent");
  const [view, setView] = useState(initialView);
  const [message, setMessage] = useState<{ text: string; error?: boolean }>();
  const [busy, setBusy] = useState<string>();
  const [remove, setRemove] = useState<ConnectionProfile>();
  const search = query.trim().toLowerCase();
  const profiles = workspace.profiles
    .filter(
      (profile) =>
        (!environment || profile.environment === environment) &&
        (!engine || profile.config.engine === engine) &&
        (!search ||
          [
            profile.name,
            connectionLocation(profile.config),
            engines[profile.config.engine].label,
          ].some((value) => value.toLowerCase().includes(search))),
    )
    .sort((a, b) => {
      if (sort === "name") return a.name.localeCompare(b.name);
      if (sort === "created")
        return Date.parse(b.createdAt) - Date.parse(a.createdAt);
      return (
        (b.lastConnectedAt ? Date.parse(b.lastConnectedAt) : 0) -
          (a.lastConnectedAt ? Date.parse(a.lastConnectedAt) : 0) ||
        a.name.localeCompare(b.name)
      );
    });

  function changeView(mode: ViewMode) {
    setView(mode);
    try {
      localStorage.setItem(viewPreference, mode);
    } catch {
      /* Use the current preference for this session. */
    }
  }

  async function act(profile: ConnectionProfile, action: () => Promise<void>) {
    if (busy) return;
    setBusy(profile.id);
    setMessage(undefined);
    try {
      await action();
    } catch (error) {
      setMessage({
        text: operationMessage(error, "The connection operation failed."),
        error: true,
      });
    } finally {
      setBusy(undefined);
    }
  }

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <header>
          <p className="text-[11px] font-semibold tracking-[0.08em] text-workspace-emerald uppercase">
            Connections
          </p>
          <h1 className="mt-0.5 text-[28px] font-semibold tracking-[-0.042em]">
            Database connections
          </h1>
          <p className="text-[13px] text-workspace-secondary">
            Manage your saved database connections and environments.
          </p>
        </header>
        <NewConnectionButton />
      </div>
      <div className="flex flex-wrap items-center gap-2.5 pt-2 @min-[48rem]:gap-4">
        <label className="relative min-w-44 flex-1 @min-[48rem]:mr-auto @min-[48rem]:max-w-[24rem]">
          <span className="sr-only">Search connections</span>
          <Search
            size={15}
            className="absolute top-2.5 left-3 text-workspace-secondary"
            aria-hidden="true"
          />
          <input
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            className={`w-full pl-9 ${fieldControl}`}
            placeholder="Search connections..."
          />
        </label>
        <WorkspaceSelect
          aria-label="Filter by environment"
          value={environment}
          onChange={(event) =>
            setEnvironment(event.target.value as Environment | "")
          }
        >
          <option value="">All environments</option>
          {environmentOptions.map((value) => (
            <option key={value} value={value}>
              {environments[value].label}
            </option>
          ))}
        </WorkspaceSelect>
        <WorkspaceSelect
          aria-label="Filter by database engine"
          value={engine}
          onChange={(event) => setEngine(event.target.value as Engine | "")}
        >
          <option value="">All types</option>
          {engineOptions.map((value) => (
            <option key={value} value={value}>
              {engines[value].label}
            </option>
          ))}
        </WorkspaceSelect>
        <WorkspaceSelect
          aria-label="Sort connections"
          value={sort}
          onChange={(event) => setSort(event.target.value as SortOrder)}
        >
          <option value="recent">Sort: Last used</option>
          <option value="name">Sort: Name</option>
          <option value="created">Sort: Created</option>
        </WorkspaceSelect>
        <div
          role="group"
          aria-label="Connection view"
          className="flex rounded-[10px] border border-workspace-border"
        >
          {(
            [
              { mode: "grid", Icon: LayoutGrid },
              { mode: "list", Icon: List },
            ] as const
          ).map(({ mode, Icon }) => (
            <button
              key={mode}
              type="button"
              aria-label={`${mode === "grid" ? "Grid" : "List"} view`}
              aria-pressed={view === mode}
              onClick={() => changeView(mode)}
              className={`grid size-[34px] cursor-pointer place-items-center rounded-[8px] aria-pressed:bg-workspace-emerald/15 aria-pressed:text-workspace-emerald hover:bg-workspace-elevated ${controlFocus}`}
            >
              <Icon size={16} />
            </button>
          ))}
        </div>
      </div>
      <div className="flex flex-wrap gap-2" aria-label="Database types">
        {(["", ...engineOptions] as const).map((value) => (
          <button
            key={value}
            type="button"
            onClick={() => setEngine(value)}
            aria-pressed={engine === value}
            className={`inline-flex min-h-8 cursor-pointer items-center gap-2 rounded-[10px] border border-workspace-border bg-workspace-card px-2.5 text-xs hover:bg-workspace-elevated aria-pressed:border-workspace-emerald/55 aria-pressed:bg-workspace-emerald/10 aria-pressed:text-workspace-emerald ${controlFocus}`}
          >
            {value && (
              <img
                src={engines[value].logo}
                alt=""
                className="size-4 object-contain"
              />
            )}
            {value ? engines[value].label : "All"}
          </button>
        ))}
      </div>
      {message && <Feedback message={message.text} error={message.error} />}
      {profiles.length === 0 ? (
        <section className={workspacePanel}>
          {workspace.profiles.length === 0 &&
          !search &&
          !engine &&
          !environment ? (
            <EmptyState
              icon={Database}
              title="No connections yet."
              description="Connect to a database to get started."
              spacious
            >
              <NewConnectionButton />
              <button
                type="button"
                onClick={() => workspace.showWizard({ mode: "import" })}
                className={`cursor-pointer ${secondaryButton}`}
              >
                <Link size={15} /> Import from URL
              </button>
            </EmptyState>
          ) : (
            <EmptyState
              icon={Search}
              title="No matching connections."
              description="Try another search or clear your filters."
              spacious
            >
              <button
                type="button"
                className={secondaryButton}
                onClick={() => {
                  setQuery("");
                  setEngine("");
                  setEnvironment("");
                }}
              >
                Clear filters
              </button>
            </EmptyState>
          )}
        </section>
      ) : (
        <ul
          className={`grid gap-3 ${view === "grid" ? "@min-[34rem]:grid-cols-2 @min-[53rem]:grid-cols-3" : ""}`}
        >
          {profiles.map((profile) => (
            <ProfileItem
              key={profile.id}
              profile={profile}
              view={view}
              busy={busy !== undefined}
              open={() =>
                void act(profile, async () => {
                  if (profile.sessionStatus === "connected") {
                    await workspace.disconnectConnection(profile.id);
                    setMessage({ text: `${profile.name} · Disconnected.` });
                  } else {
                    await workspace.openConnection(profile.id);
                  }
                })
              }
              actions={[
                {
                  label: "Edit",
                  run: () => workspace.showWizard({ mode: "edit", profile }),
                },
                {
                  label: "Test Connection",
                  run: () =>
                    void act(profile, async () => {
                      const result = await databaseService.test({
                        id: profile.id,
                        config: profile.config,
                      });
                      if (!result.success) {
                        throw new Error(
                          result.error?.message ??
                            "The connection test failed.",
                        );
                      }
                      setMessage({
                        text: `${profile.name} · Connection successful · ${result.connectionLatencyMs} ms${result.serverVersion ? ` · ${result.serverVersion}` : ""}`,
                      });
                    }),
                },
                {
                  label: "Explore Data",
                  run: () =>
                    void act(profile, () =>
                      workspace.openConnection(profile.id, "/data-explorer"),
                    ),
                },
                {
                  label: "Duplicate",
                  run: () =>
                    workspace.showWizard({ mode: "duplicate", profile }),
                },
                {
                  label: "Remove",
                  run: () => setRemove(profile),
                  destructive: true,
                },
              ]}
            />
          ))}
        </ul>
      )}
      {workspace.profiles.length > 0 && (
        <button
          type="button"
          onClick={() => workspace.showWizard({ mode: "import" })}
          className={`cursor-pointer ${secondaryButton}`}
        >
          <Plus size={14} /> Import from URL
        </button>
      )}
      {remove && (
        <WorkspaceDialog
          title="Remove connection?"
          description={`Remove “${remove.name}” and its saved password from this workspace. The database will remain available.`}
          close={() => setRemove(undefined)}
        >
          <div className="flex justify-end gap-2 px-5 py-4">
            <button
              type="button"
              autoFocus
              className={secondaryButton}
              onClick={() => setRemove(undefined)}
            >
              Cancel
            </button>
            <button
              type="button"
              className={`inline-flex items-center gap-1.5 rounded-lg bg-workspace-destructive px-3 py-2 text-xs font-semibold text-white ${controlFocus}`}
              onClick={() => {
                const profile = remove;
                setRemove(undefined);
                void act(profile, async () => {
                  await databaseService.remove(profile.id);
                  await workspace.refresh();
                  setMessage({ text: "Connection removed." });
                });
              }}
            >
              <Trash2 size={14} /> Remove connection
            </button>
          </div>
        </WorkspaceDialog>
      )}
    </div>
  );
}
