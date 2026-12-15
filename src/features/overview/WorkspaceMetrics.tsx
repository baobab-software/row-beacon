import {
  Bookmark,
  Clock,
  CodeXml,
  Database,
  type LucideIcon,
} from "lucide-react";
import {
  formatActivity,
  getWorkspaceOverview,
} from "../workspace/workspaceState";

interface MetricCardProps {
  icon: LucideIcon;
  label: string;
  value: number | string;
  description: string;
}

function MetricCard({
  icon: Icon,
  label,
  value,
  description,
}: MetricCardProps) {
  return (
    <div className="min-w-0 rounded-xl border border-workspace-border bg-workspace-card px-3 py-3.5 @min-[36rem]:px-4 @min-[48rem]:px-5 @min-[48rem]:py-4">
      <dt className="flex items-center gap-2.5 text-xs font-semibold @min-[48rem]:gap-4">
        <Icon
          size={21}
          strokeWidth={1.8}
          className="shrink-0 text-workspace-emerald"
          aria-hidden="true"
        />
        {label}
      </dt>
      <dd className="mt-2.5 text-[clamp(1.15rem,2.1vw,1.75rem)] leading-tight font-semibold tracking-[-0.04em]">
        {value}
      </dd>
      <dd className="mt-1 text-xs leading-snug text-workspace-secondary">
        {description}
      </dd>
    </div>
  );
}

export function WorkspaceMetrics({
  overview,
  now,
}: {
  overview: ReturnType<typeof getWorkspaceOverview>;
  now: Date;
}) {
  const lastActivity =
    overview.lastActivity === undefined
      ? "No activity"
      : formatActivity(overview.lastActivity, now);

  return (
    <dl
      aria-label="Workspace metrics"
      className="grid grid-cols-2 gap-2.5 @min-[44rem]:grid-cols-4 @min-[48rem]:gap-3"
    >
      <MetricCard
        icon={Database}
        label="Connections"
        value={overview.connectionCount}
        description="Saved connections"
      />
      <MetricCard
        icon={CodeXml}
        label="Query history"
        value={overview.monthlyQueryCount}
        description="Queries this month"
      />
      <MetricCard
        icon={Bookmark}
        label="Saved queries"
        value={overview.savedQueryCount}
        description="Reusable queries"
      />
      <MetricCard
        icon={Clock}
        label="Last activity"
        value={lastActivity}
        description="Most recent connection"
      />
    </dl>
  );
}
