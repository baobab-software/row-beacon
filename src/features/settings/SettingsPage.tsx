import { Download, RefreshCw, ShieldCheck, Trash2, Upload } from "lucide-react";
import { Fragment } from "react";
import type { WorkspaceThemePreference } from "../workspace/useWorkspaceTheme";
import { AppearanceSettings } from "./AppearanceSettings";
import type { WorkspaceData } from "../database/types";
import {
  PreferenceGroup,
  SettingsCard,
  SettingsRow,
  UnavailableButton,
  type Preferences,
} from "./SettingsControls";
import { HistoryTable, QueryLibrary, type QueryDraft } from "./QueryTables";
import { WorkspaceTransfer } from "./WorkspaceTransfer";
import { sectionGroups, type SettingsSection } from "./settingsModel";
import { AboutSettings } from "./AboutSettings";
import { SettingsSidebar } from "./SettingsSidebar";

export default function SettingsPage({
  section,
  themePreference,
  onThemeChange,
  preferences,
  history,
  drafts,
  setDrafts,
}: {
  section: SettingsSection;
  themePreference: WorkspaceThemePreference;
  onThemeChange: (theme: WorkspaceThemePreference) => void;
  preferences: Preferences;
  history: WorkspaceData["queryHistory"];
  drafts: QueryDraft[];
  setDrafts: (drafts: QueryDraft[]) => void;
}) {
  const id = section.id;

  return (
    <div className="grid gap-5 @min-[64rem]:gap-6">
      <header className="px-0.5">
        <p className="text-xs font-semibold tracking-wider text-workspace-emerald">
          SETTINGS
        </p>
        <h1 className="mt-1 text-[28px] leading-tight font-semibold tracking-[-0.035em] @min-[64rem]:text-[34px]">
          Settings
        </h1>
        <p className="mt-1 text-[13px] text-workspace-secondary @min-[64rem]:text-[15px]">
          Customize RowBeacon to fit your workflow.
        </p>
      </header>
      <div className="grid min-w-0 gap-3 @min-[42rem]:grid-cols-[clamp(10rem,23%,18.75rem)_minmax(0,1fr)] @min-[64rem]:gap-5">
        <SettingsSidebar active={id} />
        <section
          aria-label={section.label + " settings"}
          className={`grid min-w-0 content-start gap-4 @min-[64rem]:gap-5 ${id === "about" ? "" : "rounded-2xl border border-workspace-border bg-workspace-card/65 p-3 @min-[42rem]:p-4 @min-[64rem]:p-6"}`}
        >
          {id !== "about" && (
            <header className="border-b border-workspace-border pb-3 @min-[64rem]:pb-4">
              <h2 className="text-xl leading-tight font-semibold tracking-[-0.025em] @min-[64rem]:text-2xl">
                {section.label}
              </h2>
              <p className="mt-1 text-[13px] text-workspace-secondary @min-[64rem]:text-[15px]">
                {section.description}
              </p>
            </header>
          )}
          {id === "about" && <AboutSettings />}
          {id === "appearance" && (
            <AppearanceSettings
              theme={themePreference}
              onThemeChange={onThemeChange}
              preferences={preferences}
            />
          )}
          {id === "import-export" && (
            <WorkspaceTransfer preferences={preferences} />
          )}
          {id !== "appearance" &&
            id !== "import-export" &&
            id !== "about" &&
            sectionGroups[id].map((group) => (
              <Fragment key={group.title}>
                {id === "query-history" && group.title === "Privacy" && (
                  <HistoryTable history={history} preview />
                )}
                <PreferenceGroup
                  group={group}
                  preferences={preferences}
                  plain
                  leading={
                    id === "privacy-security" &&
                    group.title === "Security" && (
                      <SettingsRow
                        label="Store credentials securely"
                        description="Use the operating system’s credential store for saved passwords."
                      >
                        {() => (
                          <span className="inline-flex items-center gap-1.5 rounded-lg border border-workspace-border bg-workspace-panel px-2.5 py-1.5 text-xs text-workspace-emerald">
                            <ShieldCheck size={14} aria-hidden="true" /> System
                            keyring
                          </span>
                        )}
                      </SettingsRow>
                    )
                  }
                >
                  {group.title === "Updates" && (
                    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-0.5 pt-3 @min-[64rem]:px-3">
                      <UnavailableButton icon={RefreshCw}>
                        Check for updates
                      </UnavailableButton>
                      <span className="text-xs text-workspace-secondary">
                        Update checks unavailable
                      </span>
                    </div>
                  )}
                  {id === "query-history" && group.title === "Privacy" && (
                    <SettingsRow
                      label="Clear history"
                      description="Remove query history from this workspace."
                    >
                      {() => (
                        <UnavailableButton icon={Trash2} danger>
                          Clear history
                        </UnavailableButton>
                      )}
                    </SettingsRow>
                  )}
                </PreferenceGroup>
              </Fragment>
            ))}
          {id === "saved-queries" && (
            <>
              <SettingsCard title="Storage" plain>
                <SettingsRow
                  label="Export queries"
                  description="Save your queries to a file for backup or sharing."
                >
                  {() => (
                    <UnavailableButton icon={Download}>
                      Export queries
                    </UnavailableButton>
                  )}
                </SettingsRow>
                <SettingsRow
                  label="Import queries"
                  description="Import queries from a previously exported file."
                >
                  {() => (
                    <UnavailableButton icon={Upload}>
                      Import queries
                    </UnavailableButton>
                  )}
                </SettingsRow>
              </SettingsCard>
              <QueryLibrary
                drafts={drafts}
                onChange={setDrafts}
                tagsEnabled={preferences.get("query-tags", true)}
                descriptionsEnabled={preferences.get(
                  "query-descriptions",
                  true,
                )}
              />
            </>
          )}
        </section>
      </div>
    </div>
  );
}
