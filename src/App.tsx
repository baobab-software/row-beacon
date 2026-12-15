import { useEffect, useState } from "react";
import { ApplicationHeader } from "./components/layout/ApplicationHeader";
import { SplashScreen } from "./features/startup/SplashScreen";
import { useAppInitialization } from "./features/startup/useAppInitialization";
import { useWorkspaceTheme } from "./features/workspace/useWorkspaceTheme";
import { WorkspacePage } from "./features/workspace/WorkspacePage";

function App() {
  const { initialization, retry } = useAppInitialization();
  const { theme, themePreference, setTheme, toggleTheme } = useWorkspaceTheme();
  const [sidebarOverride, setSidebarOverride] = useState<boolean>();
  const [wideViewport, setWideViewport] = useState(
    () => window.matchMedia("(min-width: 1024px)").matches,
  );
  const sidebarCollapsed = sidebarOverride ?? !wideViewport;
  const ready = initialization.status === "ready";

  useEffect(() => {
    const mediaQuery = window.matchMedia("(min-width: 1024px)");
    const updateViewport = () => setWideViewport(mediaQuery.matches);
    mediaQuery.addEventListener("change", updateViewport);
    return () => mediaQuery.removeEventListener("change", updateViewport);
  }, []);

  return (
    <div
      data-workspace-theme={theme}
      className={`flex h-dvh flex-col overflow-hidden bg-workspace-background text-workspace-text ${theme === "dark" ? "scheme-dark" : "scheme-light"}`}
    >
      {!ready && <ApplicationHeader theme={theme} />}
      <div className="min-h-0 flex-1">
        {ready ? (
          <WorkspacePage
            initial={initialization.data}
            theme={theme}
            themePreference={themePreference}
            onThemeChange={setTheme}
            onToggleTheme={toggleTheme}
            sidebarCollapsed={sidebarCollapsed}
            onToggleSidebar={() => setSidebarOverride(!sidebarCollapsed)}
          />
        ) : (
          <SplashScreen initialization={initialization} onRetry={retry} />
        )}
      </div>
    </div>
  );
}

export default App;
