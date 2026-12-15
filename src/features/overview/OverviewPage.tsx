import {
  getWorkspaceOverview,
  type WorkspaceState,
} from "../workspace/workspaceState";
import { QuickActions } from "./QuickActions";
import { RecentConnections } from "./RecentConnections";
import { WorkspaceMetrics } from "./WorkspaceMetrics";

export function OverviewPage({ workspace }: { workspace: WorkspaceState }) {
  const now = new Date();
  const overview = getWorkspaceOverview(workspace, now);

  return (
    <div className="space-y-5 @min-[48rem]:space-y-6">
      <header>
        <p className="text-[11px] font-semibold tracking-[0.08em] text-workspace-emerald uppercase">
          Workspace
        </p>
        <h1 className="mt-0.5 text-[26px] leading-tight font-semibold tracking-[-0.045em] @min-[48rem]:text-[28px]">
          Workspace overview
        </h1>
        <p className="mt-1 text-[13px] text-workspace-secondary">
          Manage your database connections, queries and workspace activity.
        </p>
      </header>
      <WorkspaceMetrics overview={overview} now={now} />
      <div className="grid gap-3 @min-[48rem]:grid-cols-[minmax(0,1.85fr)_minmax(0,1fr)] @min-[48rem]:gap-4">
        <RecentConnections connections={overview.recentConnections} now={now} />
        <QuickActions />
      </div>
    </div>
  );
}
