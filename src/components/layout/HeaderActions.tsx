import { Bell, CircleHelp, Moon, Sun, type LucideIcon } from "lucide-react";
import { useState, type MouseEvent } from "react";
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
}: {
  theme: WorkspaceTheme;
  onToggleTheme: () => void;
  notice?: string;
}) {
  const [panel, setPanel] = useState<"notifications" | "help">();
  const [readNotice, setReadNotice] = useState<string>();
  const dark = theme === "dark";
  const unread = Boolean(notice && notice !== readNotice);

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
      <NewConnectionButton toolbar />
      {panel === "notifications" && (
        <WorkspaceDialog
          title="Notifications"
          close={() => setPanel(undefined)}
        >
          <p className="p-4 text-sm text-workspace-secondary">
            {notice ?? "You’re all caught up."}
          </p>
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
