import {
  automation,
  type Notification,
  time,
} from "../../features/automation/service";
import {
  Bell,
  CircleHelp,
  Moon,
  Sun,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState, type MouseEvent } from "react";
import { settingsHref } from "../../features/settings/settingsModel";
import { workspaceHref } from "../../features/workspace/navigation";
import type { WorkspaceTheme } from "../../features/workspace/useWorkspaceTheme";
import {
  controlFocus,
  NewConnectionButton,
  secondaryButton,
} from "../ui/WorkspaceButtons";
import { WorkspaceDialog } from "../ui/WorkspaceControls";
import { searchShortcut, toolbarMotion } from "./toolbarAppearance";

function UtilityButton({
  icon: Icon,
  label,
  action,
  unread = false,
  dialog = false,
}: {
  icon: LucideIcon;
  label: string;
  action: () => void;
  unread?: boolean;
  dialog?: boolean;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-haspopup={dialog ? "dialog" : undefined}
      onClick={action}
      className={`relative grid size-8 shrink-0 cursor-pointer place-items-center rounded-full border border-toolbar-border bg-toolbar-glass text-toolbar-text hover:border-workspace-emerald/45 hover:bg-workspace-emerald/12 active:scale-95 motion-reduce:active:scale-100 sm:size-9 ${toolbarMotion} ${controlFocus}`}
    >
      <Icon size={16} aria-hidden="true" />
      {unread && (
        <span
          aria-hidden="true"
          className="absolute top-0 right-0 size-2 rounded-full bg-workspace-emerald ring-2 ring-toolbar-background"
        />
      )}
    </button>
  );
}

export function HeaderActions({
  theme,
  onToggleTheme,
  notice,
  profile,
}: {
  theme: WorkspaceTheme;
  onToggleTheme: () => void;
  notice?: string;
  profile?: string;
}) {
  const [panel, setPanel] = useState<"notifications" | "help" | "profile">();
  const [readNotice, setReadNotice] = useState<string>();
  const [notifications, setNotifications] = useState<Notification[]>([]);
  useEffect(() => {
    let live = true;
    function refresh() {
      void automation.notifications().then(
        (entries) => {
          if (live) setNotifications(entries);
        },
        () => {},
      );
    }
    refresh();
    const timer = window.setInterval(refresh, 5000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [panel]);
  const dark = theme === "dark";
  const unread =
    Boolean(notice && notice !== readNotice) ||
    notifications.some((entry) => entry.readAt == null);

  function followHelpLink(event: MouseEvent<HTMLAnchorElement>) {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)
      return;
    event.preventDefault();
    window.location.hash = event.currentTarget.hash;
    setPanel(undefined);
  }

  return (
    <div className="flex min-w-0 items-center justify-end gap-1 sm:gap-2 lg:gap-3">
      <UtilityButton
        icon={dark ? Sun : Moon}
        label={`Switch to ${dark ? "light" : "dark"} mode`}
        action={onToggleTheme}
      />
      <UtilityButton
        icon={Bell}
        label={unread ? "Notifications, unread" : "Notifications"}
        unread={unread}
        dialog
        action={() => {
          setReadNotice(notice);
          setPanel("notifications");
        }}
      />
      <UtilityButton
        icon={CircleHelp}
        label="Help"
        dialog
        action={() => setPanel("help")}
      />
      {profile && (
        <UtilityButton
          icon={UserRound}
          label={`Profile · ${profile}`}
          dialog
          action={() => setPanel("profile")}
        />
      )}
      <NewConnectionButton toolbar />
      {panel === "profile" && (
        <WorkspaceDialog title="Hub profile" close={() => setPanel(undefined)}>
          <div className="grid gap-3 p-4">
            <p className="font-semibold">{profile}</p>
            <a
              className={secondaryButton}
              href={workspaceHref("/collaboration")}
              onClick={followHelpLink}
            >
              Manage account and workspaces
            </a>
          </div>
        </WorkspaceDialog>
      )}
      {panel === "notifications" && (
        <WorkspaceDialog
          title="Notifications"
          close={() => setPanel(undefined)}
        >
          <div className="grid gap-3 p-4">
            {notice && (
              <p className="text-sm text-workspace-secondary">{notice}</p>
            )}
            {!notice && !notifications.length && (
              <p className="text-sm text-workspace-secondary">
                You’re all caught up.
              </p>
            )}
            {notifications.slice(0, 5).map((entry) => (
              <a
                key={entry.id}
                className={secondaryButton}
                href={
                  entry.incidentId
                    ? `#/automation?view=Incidents&incident=${entry.incidentId}`
                    : entry.runId
                      ? `#/automation?view=History&run=${entry.runId}`
                      : "#/automation?view=Notifications"
                }
                onClick={(event) => {
                  followHelpLink(event);
                  void automation.markRead(entry.id).catch(() => {});
                }}
              >
                {entry.event.replace(/[._]/g, " ")} · {time(entry.createdAt)}
              </a>
            ))}
            <a
              className={secondaryButton}
              href="#/automation?view=Notifications"
              onClick={followHelpLink}
            >
              All automation notifications
            </a>
          </div>
        </WorkspaceDialog>
      )}
      {panel === "help" && (
        <WorkspaceDialog
          title="RowBeacon Help"
          close={() => setPanel(undefined)}
        >
          <div className="grid gap-3 p-4 text-sm">
            <p className="text-workspace-secondary">
              Use{" "}
              <kbd className="font-semibold text-workspace-text">
                {searchShortcut}
              </kbd>{" "}
              to find workspace pages. Create a connection to explore a database
              or run SQL.
            </p>
            <div className="flex flex-wrap gap-2">
              <a
                href={workspaceHref("/connections")}
                onClick={followHelpLink}
                className={secondaryButton}
              >
                Connections
              </a>
              <a
                href={settingsHref("about")}
                onClick={followHelpLink}
                className={secondaryButton}
              >
                Documentation and resources
              </a>
            </div>
          </div>
        </WorkspaceDialog>
      )}
    </div>
  );
}
