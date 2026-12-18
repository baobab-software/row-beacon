import { ChevronDown, LogOut, UserRound } from "lucide-react";
import type { HubUser } from "../../features/collaboration/service";
import { settingsHref } from "../../features/settings/settingsModel";
import { AccountAvatar } from "../ui/AccountAvatar";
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
  account?: HubUser;
  accountBusy: boolean;
  onSignOut: () => Promise<void>;
}

export function AppSidebar({
  route,
  theme,
  collapsed,
  account,
  accountBusy,
  onSignOut,
}: SidebarProps) {
  const accountName = account?.name ?? "Local workspace";
  const accountLabel = account?.githubUsername
    ? `@${account.githubUsername}`
    : account
      ? "GitHub"
      : "Not signed in";
  const menuItem = `flex w-full cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-left text-xs hover:bg-workspace-elevated ${controlFocus}`;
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
                        className={`flex h-9 items-center rounded-[9px] text-[13px] [@media(max-height:900px)]:h-8 ${collapsed ? "justify-center" : "justify-start gap-3 px-3"} ${active ? "bg-workspace-accent font-semibold text-workspace-on-accent" : "hover:bg-workspace-elevated"} ${controlFocus}`}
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

      <details
        className="group relative mt-2 shrink-0 border-t border-workspace-border/70 pt-2"
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget))
            event.currentTarget.open = false;
        }}
        onKeyDown={(event) => {
          if (event.key !== "Escape" || !event.currentTarget.open) return;
          event.stopPropagation();
          event.currentTarget.open = false;
          event.currentTarget.querySelector("summary")?.focus();
        }}
      >
        <summary
          aria-label={`Account: ${accountName}, ${accountLabel}`}
          title={`${accountName} · ${accountLabel}`}
          className={`flex min-h-10 w-full cursor-pointer list-none items-center gap-2.5 rounded-lg hover:bg-workspace-elevated [&::-webkit-details-marker]:hidden ${collapsed ? "justify-center" : "px-1.5"} ${controlFocus}`}
        >
          <AccountAvatar user={account} size="small" />
          {!collapsed && (
            <>
              <div className="min-w-0 flex-1 leading-tight">
                <p className="truncate text-xs font-semibold">{accountName}</p>
                <p className="mt-0.5 truncate text-[11px] text-workspace-secondary">
                  {accountLabel}
                </p>
              </div>
              <ChevronDown
                size={15}
                aria-hidden="true"
                className="shrink-0 group-open:rotate-180"
              />
            </>
          )}
        </summary>
        <div className="absolute bottom-full left-0 z-20 mb-1 min-w-44 rounded-xl border border-workspace-border bg-workspace-card p-1.5 shadow-lg">
          <a
            className={menuItem}
            href={settingsHref("account")}
            onClick={(event) => {
              const menu = event.currentTarget.closest("details");
              if (menu) menu.open = false;
            }}
          >
            <UserRound size={15} aria-hidden="true" /> Account settings
          </a>
          {account && (
            <button
              type="button"
              className={menuItem}
              disabled={accountBusy}
              onClick={(event) => {
                const menu = event.currentTarget.closest("details");
                if (menu) {
                  menu.open = false;
                  menu.querySelector("summary")?.focus();
                }
                void onSignOut();
              }}
            >
              <LogOut size={15} aria-hidden="true" /> Sign out
            </button>
          )}
        </div>
      </details>
    </aside>
  );
}
