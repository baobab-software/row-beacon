import { Menu } from "lucide-react";
import { useRef } from "react";
import type { WorkspaceTheme } from "../../features/workspace/useWorkspaceTheme";
import { useWindowControls } from "../../hooks/useWindowControls";
import { controlFocus } from "../ui/WorkspaceButtons";
import { HeaderActions } from "./HeaderActions";
import { applePlatform, toolbarMotion } from "./toolbarAppearance";
import { WindowControls } from "./window/WindowControls";
import { WorkspaceSearch } from "./WorkspaceSearch";
import { WorkspaceSwitcher } from "./WorkspaceSwitcher";

interface WorkspaceToolbar {
  name: string;
  connectionCount: number;
  sidebarCollapsed: boolean;
  onToggleSidebar: () => void;
  onToggleTheme: () => void;
  notice?: string;
  profile?: string;
}

function isDragTarget(target: EventTarget) {
  return (
    target instanceof Element &&
    !target.closest(
      "button, a, summary, input, [data-tauri-drag-region='false']",
    )
  );
}

export function ApplicationHeader({
  theme,
  workspace,
  compact = false,
}: {
  theme: WorkspaceTheme;
  workspace?: WorkspaceToolbar;
  compact?: boolean;
}) {
  const controls = useWindowControls();
  const nativeTrafficLights = controls.available && applePlatform;
  const dragStart = useRef<{ x: number; y: number } | null>(null);

  return (
    <header
      aria-label="Application toolbar"
      data-tauri-drag-region={nativeTrafficLights ? "deep" : undefined}
      onPointerDown={(event) => {
        if (
          !nativeTrafficLights &&
          controls.available &&
          event.button === 0 &&
          isDragTarget(event.target)
        ) {
          dragStart.current = { x: event.clientX, y: event.clientY };
        }
      }}
      onPointerMove={(event) => {
        const start = dragStart.current;
        if (!start || event.buttons !== 1) return;
        // Let clicks reach the webview before handing movement to the window manager.
        if (Math.hypot(event.clientX - start.x, event.clientY - start.y) < 4)
          return;
        dragStart.current = null;
        void controls.startDragging();
      }}
      onPointerUp={() => {
        dragStart.current = null;
      }}
      onPointerCancel={() => {
        dragStart.current = null;
      }}
      onPointerLeave={() => {
        dragStart.current = null;
      }}
      onDoubleClick={(event) => {
        if (!nativeTrafficLights && isDragTarget(event.target))
          void controls.toggleMaximize();
      }}
      className={`relative z-40 grid shrink-0 grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-1.5 border-b px-2 text-toolbar-text select-none sm:gap-2 sm:px-3.5 ${compact ? "h-[2.875rem] border-[#183633] bg-[#092222]" : "h-16 border-toolbar-border bg-toolbar-background/90 backdrop-blur-md lg:px-4.5"} ${controls.maximized ? "" : "rounded-t-2xl"}`}
    >
      {!compact && (
        <>
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 -z-10 overflow-hidden rounded-[inherit] bg-[radial-gradient(ellipse_at_31%_110%,var(--color-toolbar-glow),transparent_62%),linear-gradient(110deg,transparent_48%,var(--color-toolbar-teal)_75%,transparent_92%)]"
          />
          <div
            aria-hidden="true"
            className="pointer-events-none absolute inset-0 -z-10 hidden overflow-hidden rounded-[inherit] min-[1000px]:block"
          >
            <div className="absolute -top-24 left-[55%] h-36 w-[45%] -rotate-12 rounded-[50%] bg-[radial-gradient(ellipse_at_50%_100%,var(--color-toolbar-edge),transparent_68%)] blur-[6px]" />
          </div>
        </>
      )}
      <div className="flex h-full min-w-0 items-center gap-1 sm:gap-2 lg:gap-2.5">
        {nativeTrafficLights ? (
          <div
            aria-hidden="true"
            data-tauri-drag-region="false"
            className="w-16 shrink-0 sm:w-17"
          />
        ) : (
          <WindowControls {...controls} />
        )}
        <div
          className={`flex min-w-0 shrink-0 items-center ${compact ? "ml-3 gap-2.5" : "gap-1.5 xl:ml-1"}`}
        >
          <img
            src="/icons/signal-dark.svg"
            alt=""
            width={30}
            height={27}
            className={compact ? "h-6 w-auto" : "h-5 w-auto sm:h-7"}
          />
          {compact ? (
            <span className="text-base font-semibold">RowBeacon</span>
          ) : (
            <>
              <img
                src={`/logos/wordmark-${theme}.svg`}
                width={92}
                height={21}
                alt="RowBeacon"
                className="hidden h-auto w-[92px] min-[900px]:block"
              />
              <span className="sr-only min-[900px]:hidden">RowBeacon</span>
            </>
          )}
        </div>
        {workspace && (
          <>
            <span
              aria-hidden="true"
              className="hidden h-5 shrink-0 border-l border-toolbar-border lg:block"
            />
            <WorkspaceSwitcher
              name={workspace.name}
              count={workspace.connectionCount}
            />
            <button
              type="button"
              aria-label={
                workspace.sidebarCollapsed
                  ? "Expand sidebar"
                  : "Collapse sidebar"
              }
              title={
                workspace.sidebarCollapsed
                  ? "Expand sidebar"
                  : "Collapse sidebar"
              }
              aria-expanded={!workspace.sidebarCollapsed}
              aria-controls="workspace-sidebar"
              onClick={workspace.onToggleSidebar}
              className={`grid size-6 shrink-0 cursor-pointer place-items-center rounded-md text-toolbar-secondary hover:bg-toolbar-glass hover:text-toolbar-text sm:size-7 ${toolbarMotion} ${controlFocus}`}
            >
              <Menu size={15} aria-hidden="true" />
            </button>
          </>
        )}
      </div>

      {workspace && (
        <>
          <WorkspaceSearch />
          <HeaderActions
            theme={theme}
            onToggleTheme={workspace.onToggleTheme}
            notice={workspace.notice}
            profile={workspace.profile}
          />
        </>
      )}
      {controls.error && (
        <span role="alert" className="sr-only">
          {controls.error}
        </span>
      )}
    </header>
  );
}
