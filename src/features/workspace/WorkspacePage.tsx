import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { AppShell } from "../../components/layout/AppShell";
import { secondaryButton } from "../../components/ui/WorkspaceButtons";
import { Feedback } from "../../components/ui/WorkspaceControls";
import { ConnectionWizard } from "../connections/ConnectionWizard";
import { DatabaseContext, type WizardRequest } from "../database/context";
import {
  databaseService,
  errorCode,
  operationMessage,
} from "../database/service";
import type { ConnectionProfile, WorkspaceData } from "../database/types";
import { OverviewPage } from "../overview/OverviewPage";
import type { OpenQuery } from "../sql-editor/SqlEditorPage";
import type { QueryDraft } from "../settings/QueryTables";
import { useSettingsPreferences } from "../settings/useSettingsPreferences";
import { getSettingsSection } from "../settings/settingsModel";
import {
  useWorkspaceHash,
  useWorkspaceRoute,
  workspaceHref,
} from "./navigation";
import type {
  WorkspaceTheme,
  WorkspaceThemePreference,
} from "./useWorkspaceTheme";
import type { HubAuthentication } from "../startup/useHubAuthentication";
import { toWorkspaceState } from "./workspaceState";

const ConnectionsPage = lazy(() => import("../connections/ConnectionsPage"));
const VerificationPage = lazy(() => import("../verification/VerificationPage"));
const InvestigationsPage = lazy(
  () => import("../investigations/InvestigationsPage"),
);
const CollaborationPage = lazy(
  () => import("../collaboration/CollaborationPage"),
);
const AutomationPage = lazy(() => import("../automation/AutomationPage"));
const AskDataPage = lazy(() => import("../ai/AskDataPage"));
const EvidencePage = lazy(() => import("../evidence/EvidencePage"));
const ReportsPage = lazy(() => import("../reports/ReportsPage"));
const BundlesPage = lazy(() => import("../bundles/BundlesPage"));
const StoragePage = lazy(() => import("../evidence/StoragePage"));
const SqlEditorPage = lazy(() => import("../sql-editor/SqlEditorPage"));
const ErdPage = lazy(() => import("../erd/ErdPage"));
const DataExplorerPage = lazy(
  () => import("../data-explorer/DataExplorerPage"),
);
const SettingsPage = lazy(() => import("../settings/SettingsPage"));
const HistoryTable = lazy(() =>
  import("../settings/QueryTables").then(({ HistoryTable }) => ({
    default: HistoryTable,
  })),
);
const QueryLibrary = lazy(() =>
  import("../settings/QueryTables").then(({ QueryLibrary }) => ({
    default: QueryLibrary,
  })),
);

interface WorkspacePageProps {
  auth: HubAuthentication;
  initial: WorkspaceData;
  theme: WorkspaceTheme;
  themePreference: WorkspaceThemePreference;
  onThemeChange: (theme: WorkspaceThemePreference) => void;
  onToggleTheme: () => void;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
}

export function WorkspacePage({
  auth,
  initial,
  theme,
  themePreference,
  onThemeChange,
  onToggleTheme,
  sidebarCollapsed,
  onToggleSidebar,
}: WorkspacePageProps) {
  const route = useWorkspaceRoute();
  const hash = useWorkspaceHash();
  const settings =
    route.path === "/settings" ? getSettingsSection(hash) : undefined;
  const showGlobalAuthFeedback =
    route.path !== "/collaboration" && settings?.id !== "account";
  const [data, setData] = useState(initial);
  const [drafts, setDrafts] = useState<QueryDraft[]>([]);
  const [requestedQuery, setRequestedQuery] = useState<OpenQuery>();
  const savedWrites = useRef(Promise.resolve());
  const savedRevision = useRef(0);
  const preferences = useSettingsPreferences();
  const [activeId, selectConnection] = useState("");
  const [wizard, showWizard] = useState<WizardRequest>();
  const [notice, setNotice] = useState<string>();
  const showEditor = route.path === "/sql-editor";
  const [editorMounted, setEditorMounted] = useState(showEditor);
  if (showEditor && !editorMounted) setEditorMounted(true);
  const workspace = { ...toWorkspaceState(data), savedQueries: drafts };
  const refreshRevision = useRef(0);

  const refresh = useCallback(async () => {
    const revision = ++refreshRevision.current;
    try {
      const snapshot = await databaseService.load();
      if (revision === refreshRevision.current) setData(snapshot);
    } catch (failure) {
      if (revision === refreshRevision.current)
        setNotice(
          operationMessage(failure, "Could not refresh the local workspace."),
        );
    }
  }, []);

  useEffect(() => {
    let live = true;
    const revision = savedRevision.current;
    void databaseService.savedQueries().then(
      (queries) => {
        if (live && revision === savedRevision.current) setDrafts(queries);
      },
      (error) => {
        if (live)
          setNotice(operationMessage(error, "Could not load saved queries."));
      },
    );
    return () => {
      live = false;
    };
  }, [data.workspace.id]);

  function saveDrafts(queries: QueryDraft[]) {
    const revision = ++savedRevision.current;
    setDrafts(queries);
    savedWrites.current = savedWrites.current.then(async () => {
      try {
        const saved = await databaseService.savedQueries(queries);
        if (revision === savedRevision.current) setDrafts(saved);
      } catch (error) {
        setNotice(operationMessage(error, "Could not save the query library."));
        if (revision === savedRevision.current) {
          const saved = await databaseService
            .savedQueries()
            .catch(() => undefined);
          if (saved && revision === savedRevision.current) setDrafts(saved);
        }
      }
    });
  }

  function openQuery(
    sql: string,
    connectionId?: string | null,
    database?: string | null,
    schema?: string | null,
  ) {
    if (connectionId && data.connections.some(({ id }) => id === connectionId))
      selectConnection(connectionId);
    setRequestedQuery({
      key: crypto.randomUUID(),
      sql,
      connectionId,
      database,
      schema,
    });
    window.location.hash = workspaceHref("/sql-editor");
  }

  async function openConnection(
    id: string,
    page: "/sql-editor" | "/data-explorer" = "/data-explorer",
  ) {
    if (!data.activeSessions.some(({ connectionId }) => connectionId === id)) {
      try {
        await databaseService.open(id);
      } catch (failure) {
        if (errorCode(failure) !== "SESSION_ALREADY_EXISTS") throw failure;
      }
    }
    selectConnection(id);
    window.location.hash = workspaceHref(page);
    await refresh();
  }

  async function disconnectConnection(id: string) {
    await databaseService.disconnect(id);
    await refresh();
  }

  async function onSaved(profile: ConnectionProfile, connect: boolean) {
    refreshRevision.current++;
    setData((current) => ({
      ...current,
      connections: [
        ...current.connections.filter(({ id }) => id !== profile.id),
        profile,
      ],
    }));
    showWizard(undefined);
    setNotice(undefined);
    if (route.path === "/ask-data" && wizard?.mode === "edit") {
      if (connect) {
        try {
          await databaseService.open(profile.id);
        } catch (failure) {
          if (errorCode(failure) !== "SESSION_ALREADY_EXISTS") {
            setNotice(
              `Connection saved. ${operationMessage(failure, "Could not open it.")}`,
            );
          }
        }
      }
      await refresh();
      return;
    }
    if (connect) {
      window.location.hash = workspaceHref("/connections");
      try {
        await openConnection(profile.id);
      } catch (failure) {
        setNotice(
          `Connection saved. ${operationMessage(failure, "Could not open it.")}`,
        );
      }
    } else {
      window.location.hash = workspaceHref("/connections");
    }
    await refresh();
  }

  return (
    <DatabaseContext.Provider
      value={{
        profiles: data.connections,
        workspace: data.workspace,
        sessions: data.activeSessions,
        engines: data.engines,
        engineCapabilities: (engine) =>
          data.engines.find(({ id }) => id === engine)?.capabilities,
        activeId,
        selectConnection,
        openQuery,
        showWizard,
        refresh,
        openConnection,
        disconnectConnection,
      }}
    >
      <AppShell
        account={auth.session?.user}
        accountBusy={auth.busy}
        onSignOut={auth.disconnect}
        route={route}
        workspace={workspace}
        theme={theme}
        onToggleTheme={onToggleTheme}
        sidebarCollapsed={sidebarCollapsed}
        onToggleSidebar={onToggleSidebar}
        notice={notice}
        contentKey={settings?.id}
        overlay={
          wizard && (
            <ConnectionWizard
              request={wizard}
              close={() => showWizard(undefined)}
              onSaved={onSaved}
            />
          )
        }
      >
        {showGlobalAuthFeedback && (auth.error || auth.notice) && (
          <div className="mb-3 grid gap-2">
            {auth.error && <Feedback message={auth.error} error />}
            {auth.notice && <Feedback message={auth.notice} />}
          </div>
        )}
        {notice && (
          <div className="mb-3">
            <Feedback message={notice} error />
          </div>
        )}
        <Suspense
          fallback={
            <p role="status" className="p-3 text-workspace-secondary">
              Opening {route.label}…
            </p>
          }
        >
          {route.path === "/" && <OverviewPage workspace={workspace} />}
          {route.path === "/connections" && <ConnectionsPage />}
          {route.path === "/ask-data" && (
            <AskDataPage key={data.workspace.id} />
          )}
          {editorMounted && (
            <div hidden={!showEditor}>
              <SqlEditorPage visible={showEditor} openQuery={requestedQuery} />
            </div>
          )}
          {route.path === "/data-explorer" && (
            <DataExplorerPage key={data.workspace.id} />
          )}
          {route.path === "/erd" && (
            <ErdPage key={data.workspace.id} theme={theme} />
          )}
          {route.path === "/investigations" && <InvestigationsPage />}
          {route.path === "/collaboration" && <CollaborationPage auth={auth} />}
          {route.path === "/automation" && (
            <AutomationPage key={data.workspace.id} />
          )}
          {route.path === "/verification" && <VerificationPage />}
          {route.path === "/evidence" && <EvidencePage />}
          {route.path === "/reports" && <ReportsPage />}
          {route.path === "/bundles" && <BundlesPage />}
          {route.path === "/storage" && <StoragePage />}
          {route.path === "/query-history" && (
            <div className="grid gap-3">
              <h1 className="text-[26px] font-semibold tracking-[-0.04em]">
                Query History
              </h1>
              <HistoryTable history={data.queryHistory} />
            </div>
          )}
          {route.path === "/saved-queries" && (
            <div className="grid gap-3">
              <h1 className="text-[26px] font-semibold tracking-[-0.04em]">
                Saved Queries
              </h1>
              <QueryLibrary
                drafts={drafts}
                onChange={saveDrafts}
                tagsEnabled={preferences.get("query-tags", true)}
                descriptionsEnabled={preferences.get(
                  "query-descriptions",
                  true,
                )}
              />
            </div>
          )}
          {route.path === "/import-export" && (
            <>
              <h1 className="text-[26px] font-semibold">Import / Export</h1>
              <button
                type="button"
                onClick={() => showWizard({ mode: "import" })}
                className={`mt-4 ${secondaryButton}`}
              >
                Import from URL
              </button>
            </>
          )}
          {settings && (
            <SettingsPage
              auth={auth}
              section={settings}
              preferences={preferences}
              history={data.queryHistory}
              drafts={drafts}
              setDrafts={saveDrafts}
              themePreference={themePreference}
              onThemeChange={onThemeChange}
            />
          )}
        </Suspense>
      </AppShell>
    </DatabaseContext.Provider>
  );
}
