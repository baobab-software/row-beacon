import { useEffect, useRef, type ReactNode } from "react";
import type { WorkspaceRoute } from "../../features/workspace/navigation";
import type { WorkspaceTheme } from "../../features/workspace/useWorkspaceTheme";
import type { WorkspaceState } from "../../features/workspace/workspaceState";
import type { HubUser } from "../../features/collaboration/service";
import { ApplicationHeader } from "./ApplicationHeader";
import { AppSidebar } from "./AppSidebar";

interface AppShellProps {
  route: WorkspaceRoute;
  workspace: WorkspaceState;
  theme: WorkspaceTheme;
  onToggleTheme: () => void;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  notice?: string;
  account?: HubUser;
  accountBusy: boolean;
  onSignOut: () => Promise<void>;
  children: ReactNode;
  overlay?: ReactNode;
  contentKey?: string;
}

export function AppShell({
  route,
  workspace,
  theme,
  onToggleTheme,
  sidebarCollapsed,
  onToggleSidebar,
  notice,
  account,
  accountBusy,
  onSignOut,
  children,
  overlay,
  contentKey,
}: AppShellProps) {
  const content = useRef<HTMLElement>(null);

  useEffect(() => {
    if (content.current) content.current.scrollTop = 0;
  }, [route.path, contentKey]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <ApplicationHeader
        theme={theme}
        workspace={{
          name: workspace.name,
          connectionCount: workspace.connections.length,
          sidebarCollapsed,
          onToggleSidebar,
          onToggleTheme,
          notice,
          profile: account?.name,
        }}
      />
      <div
        className={`grid min-h-0 flex-1 overflow-hidden bg-workspace-background p-2.5 text-[13px] text-workspace-text lg:p-3 ${sidebarCollapsed ? "grid-cols-[3.5rem_minmax(0,1fr)]" : "grid-cols-[clamp(12rem,16.5vw,15rem)_minmax(0,1fr)]"} gap-2.5`}
      >
        <AppSidebar
          route={route}
          theme={theme}
          collapsed={sidebarCollapsed}
          account={account}
          accountBusy={accountBusy}
          onSignOut={onSignOut}
        />
        <main
          ref={content}
          tabIndex={0}
          aria-label={`${route.label} content`}
          className={`@container min-w-0 rounded-2xl border border-workspace-border bg-workspace-panel focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-workspace-emerald ${route.path === "/ask-data" ? "flex min-h-0 flex-col overflow-hidden" : route.path === "/erd" ? "flex min-h-0 flex-col overflow-auto p-3" : "overflow-y-auto p-4 lg:p-5"}`}
        >
          {children}
        </main>
      </div>
      {overlay}
    </div>
  );
}
