import {
  workspaceHref,
  workspaceRoutes,
  type WorkspaceRoute,
} from "../../features/workspace/navigation";
import type { WorkspaceTheme } from "../../features/workspace/useWorkspaceTheme";
import { controlFocus } from "../ui/WorkspaceButtons";

interface SidebarProps {
  route: WorkspaceRoute;
  theme: WorkspaceTheme;
  collapsed: boolean;
}

export function AppSidebar({ route, theme, collapsed }: SidebarProps) {
  return (
    <aside
      id="workspace-sidebar"
      className={`relative z-10 flex min-h-0 flex-col rounded-2xl border border-workspace-border bg-workspace-panel ${collapsed ? "p-1.5" : "p-2.5"}`}
    >
      <a
        href={workspaceHref("/")}
        title="RowBeacon overview"
        aria-label="RowBeacon overview"
        className={`flex h-9 shrink-0 items-center rounded-lg ${collapsed ? "justify-center" : "justify-start gap-1 px-2.5"} ${controlFocus}`}
      >
        <img
          src="/icons/signal-dark.svg"
          alt=""
          width={34}
          height={30}
          className="h-auto w-8"
        />
        {!collapsed && (
          <img
            src={`/logos/wordmark-${theme}.svg`}
            alt=""
            width={98}
            height={22}
            className="h-auto w-[98px]"
          />
        )}
      </a>

      <nav
        aria-label="Workspace navigation"
        className={`min-h-0 flex-1 overflow-y-auto p-0.5 ${collapsed ? "mt-3" : "mt-6"}`}
      >
        {(["Workspace", "Manage"] as const).map((group) => (
          <div
            key={group}
            className={
              group === "Manage"
                ? `border-t border-workspace-border/70 ${collapsed ? "mt-2 pt-2" : "mt-2.5 pt-3.5"}`
                : undefined
            }
          >
            {!collapsed && (
              <p className="px-2.5 pb-2 text-[11px] font-semibold tracking-[0.09em] text-workspace-secondary uppercase">
                {group}
              </p>
            )}
            <ul className="space-y-px">
              {workspaceRoutes
                .filter((item) => item.group === group)
                .map((item) => {
                  const active = item.path === route.path;
                  return (
                    <li key={item.path}>
                      <a
                        href={workspaceHref(item.path)}
                        title={item.label}
                        aria-current={active ? "page" : undefined}
                        className={`flex h-9 items-center rounded-[9px] text-[13px] ${collapsed ? "justify-center" : "justify-start gap-3 px-3"} ${active ? "bg-workspace-accent font-semibold text-workspace-on-accent" : "hover:bg-workspace-elevated"} ${controlFocus}`}
                      >
                        <item.icon
                          size={16}
                          strokeWidth={1.75}
                          className="shrink-0"
                          aria-hidden="true"
                        />
                        <span className={collapsed ? "sr-only" : "truncate"}>
                          {item.label}
                        </span>
                      </a>
                    </li>
                  );
                })}
            </ul>
          </div>
        ))}
      </nav>

      <div
        title="RowBeacon SQL Workspace"
        className={`mt-2 flex shrink-0 items-center border-t border-workspace-border/70 pt-2 pb-1 ${collapsed ? "justify-center" : "justify-start gap-3 px-2.5 pt-3.5 pb-1.5"}`}
      >
        <span
          aria-hidden="true"
          className="grid size-9 shrink-0 place-items-center rounded-full bg-workspace-emerald/20 text-[11px] font-semibold"
        >
          RB
        </span>
        {!collapsed && (
          <div className="min-w-0 leading-tight">
            <p className="truncate text-xs font-semibold">RowBeacon</p>
            <p className="mt-0.5 truncate text-[11px] text-workspace-secondary">
              SQL Workspace
            </p>
          </div>
        )}
      </div>
    </aside>
  );
}
