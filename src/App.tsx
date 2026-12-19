import { useEffect, useState } from "react";
import { ApplicationHeader } from "./components/layout/ApplicationHeader";
import { SplashScreen } from "./features/startup/SplashScreen";
import { WelcomeScreen } from "./features/startup/WelcomeScreen";
import { useHubAuthentication } from "./features/startup/useHubAuthentication";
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
  const auth = useHubAuthentication(ready);
  const workspaceOpen = !!auth.session || auth.guest;
  const displayTheme = ready && !workspaceOpen ? "dark" : theme;

  useEffect(() => {
    const mediaQuery = window.matchMedia("(min-width: 1024px)");
    const updateViewport = () => setWideViewport(mediaQuery.matches);
    mediaQuery.addEventListener("change", updateViewport);
    return () => mediaQuery.removeEventListener("change", updateViewport);
  }, []);

  return (
    <div
      data-workspace-theme={displayTheme}
      className={`flex h-dvh flex-col overflow-hidden bg-workspace-background text-workspace-text ${displayTheme === "dark" ? "scheme-dark" : "scheme-light"}`}
    >
      {!workspaceOpen && (
        <ApplicationHeader theme={displayTheme} compact={ready} />
      )}
      <div className="min-h-0 flex-1">
        {ready && workspaceOpen ? (
          <WorkspacePage
            auth={auth}
            initial={initialization.data}
            theme={theme}
            themePreference={themePreference}
            onThemeChange={setTheme}
            onToggleTheme={toggleTheme}
            sidebarCollapsed={sidebarCollapsed}
            onToggleSidebar={() => setSidebarOverride(!sidebarCollapsed)}
          />
        ) : ready ? (
          <WelcomeScreen auth={auth} />
        ) : (
          <SplashScreen initialization={initialization} onRetry={retry} />
        )}
      </div>
    </div>
  );
}

export default App;
