import { Check, Download, Info, Upload } from "lucide-react";
import {
  PreferenceGroup,
  SettingsCard,
  UnavailableButton,
  type Preferences,
} from "./SettingsControls";
import type { SettingGroup } from "./settingsModel";

const transferOptions: SettingGroup = {
  title: "Export / Import Options",
  rows: [
    {
      key: "transfer-format",
      label: "File format",
      description: "The format used for workspace files.",
      kind: "select",
      initial: "rbw",
      options: [{ value: "rbw", label: "RowBeacon (*.rbw)" }],
    },
    {
      key: "transfer-history",
      label: "Include query history",
      description: "Include query history in workspace transfers.",
      kind: "toggle",
      initial: true,
    },
    {
      key: "transfer-settings",
      label: "Include application settings",
      description: "Include appearance and other application preferences.",
      kind: "toggle",
      initial: true,
    },
  ],
};

export function WorkspaceTransfer({
  preferences,
}: {
  preferences: Preferences;
}) {
  const history = preferences.get("transfer-history", true);
  const settings = preferences.get("transfer-settings", true);

  return (
    <>
      <div className="grid gap-3 @min-[40rem]:grid-cols-2">
        <SettingsCard
          title="Export"
          icon={Upload}
          actions={
            <UnavailableButton icon={Download}>
              Export Workspace
            </UnavailableButton>
          }
        >
          <div className="space-y-2.5 pt-1 pb-1.5">
            <div>
              <p className="text-[13px] font-semibold">Export workspace data</p>
              <p className="text-xs text-workspace-secondary">
                Save your connections, queries, and settings to a file.
              </p>
            </div>
            <div>
              <p className="text-xs font-semibold">Includes</p>
              <ul className="mt-1 space-y-1 text-xs text-workspace-secondary">
                {[
                  "Database connections (without passwords)",
                  "Saved queries",
                  ...(history ? ["Query history"] : []),
                  ...(settings ? ["Application settings"] : []),
                ].map((item) => (
                  <li key={item} className="flex items-center gap-1.5">
                    <Check
                      size={14}
                      aria-hidden="true"
                      className="shrink-0 text-workspace-emerald"
                    />
                    {item}
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </SettingsCard>
        <SettingsCard
          title="Import"
          icon={Download}
          actions={
            <UnavailableButton icon={Upload}>
              Import Workspace
            </UnavailableButton>
          }
        >
          <div className="space-y-3 pt-1">
            <div>
              <p className="text-[13px] font-semibold">Import workspace data</p>
              <p className="text-xs text-workspace-secondary">
                Import connections, queries, and settings from a file.
              </p>
            </div>
            <p className="flex items-start gap-2 rounded-lg border border-sky-500/35 bg-sky-500/10 p-2.5 text-xs leading-relaxed text-workspace-secondary">
              <Info
                size={16}
                aria-hidden="true"
                className="mt-0.5 shrink-0 text-workspace-secondary"
              />
              Workspace import and export are unavailable in this version. You
              can set your preferred options below.
            </p>
          </div>
        </SettingsCard>
      </div>
      <PreferenceGroup group={transferOptions} preferences={preferences} />
    </>
  );
}
