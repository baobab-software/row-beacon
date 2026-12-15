import { Check, Circle, Rows2 } from "lucide-react";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import { WorkspaceSelect } from "../../components/ui/WorkspaceControls";
import type { WorkspaceThemePreference } from "../workspace/useWorkspaceTheme";
import {
  SettingsCard,
  SettingsRow,
  type Preferences,
} from "./SettingsControls";

const themes = [
  { value: "dark", label: "Dark" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
] as const;

function ThemePreview({ mode }: { mode: WorkspaceThemePreference }) {
  const dark = mode === "dark";
  return (
    <span
      aria-hidden="true"
      className={`mx-auto block h-16 w-full max-w-36 @min-[64rem]:h-20 overflow-hidden rounded-md border ${dark ? "border-[#28443e] bg-[#0d201d]" : "border-[#c3cfd2] bg-[#e0e8ed]"}`}
    >
      <span
        className={`block h-2.5 border-b ${mode === "light" ? "border-[#c4cfd4] bg-[#f5f7f8]" : "border-[#2b413f] bg-[#091414]"}`}
      />
      <span className="grid h-[calc(100%-0.625rem)] grid-cols-[1fr_3fr]">
        <span
          className={`flex flex-col gap-1 border-r p-1.5 ${dark ? "border-[#243c36] bg-[#102b24]" : "border-[#bbc9d0] bg-[#d5dfe4]"}`}
        >
          <span
            className={`h-1.5 rounded-sm ${dark ? "bg-[#a3e765]" : "bg-[#78968b]"}`}
          />
          <span
            className={`h-1.5 w-2/3 rounded-sm ${dark ? "bg-[#45645d]" : "bg-[#adbec6]"}`}
          />
        </span>
        <span
          className={`space-y-1.5 p-2 ${mode === "system" ? "bg-[#85949d]" : ""}`}
        >
          <span
            className={`block h-1.5 w-3/4 rounded-sm ${dark ? "bg-[#3d6256]" : "bg-[#f6f8f9]"}`}
          />
          <span
            className={`block h-1.5 w-1/2 rounded-sm ${dark ? "bg-[#274d40]" : "bg-[#b5c6cf]"}`}
          />
          <span
            className={`block h-2 w-full rounded-sm ${dark ? "bg-[#16342b]" : "bg-[#c7d3da]"}`}
          />
        </span>
      </span>
    </span>
  );
}

export function AppearanceSettings({
  theme,
  onThemeChange,
  preferences,
}: {
  theme: WorkspaceThemePreference;
  onThemeChange: (theme: WorkspaceThemePreference) => void;
  preferences: Preferences;
}) {
  const density = preferences.get("density", "Comfortable");
  const fontSize = Math.min(20, Math.max(11, preferences.get("font-size", 14)));

  return (
    <>
      <SettingsCard
        plain
        title="Theme"
        description="Choose your preferred theme or follow your system setting."
      >
        <fieldset className="grid grid-cols-3 gap-2 py-3 sm:gap-3 @min-[64rem]:mx-6">
          <legend className="sr-only">Color theme</legend>
          {themes.map(({ value, label }) => (
            <label
              key={value}
              className={`cursor-pointer rounded-xl border px-2 py-3 text-center has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-workspace-emerald ${theme === value ? "border-workspace-accent bg-workspace-emerald/8 ring-1 ring-workspace-accent" : "border-workspace-border bg-workspace-panel hover:bg-workspace-elevated"}`}
            >
              <input
                className="sr-only"
                type="radio"
                name="workspace-color-theme"
                value={value}
                checked={theme === value}
                onChange={() => onThemeChange(value)}
              />
              <ThemePreview mode={value} />
              <span className="mt-2 block text-xs font-semibold">{label}</span>
            </label>
          ))}
        </fieldset>
      </SettingsCard>
      <SettingsCard
        plain
        title="Density"
        description="Choose how much space to leave between workspace controls."
      >
        <fieldset className="grid gap-2.5 py-2 @min-[32rem]:grid-cols-3">
          <legend className="sr-only">Interface density</legend>
          {["Comfortable", "Compact", "Spacious"].map((value) => (
            <label
              key={value}
              className={`flex min-h-9 cursor-pointer items-center gap-2 rounded-lg border px-2.5 text-xs font-semibold has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-workspace-emerald ${density === value ? "border-workspace-accent bg-workspace-emerald/8" : "border-workspace-border bg-workspace-panel hover:bg-workspace-elevated"}`}
            >
              <input
                className="sr-only"
                type="radio"
                name="workspace-density"
                value={value}
                checked={density === value}
                onChange={() => preferences.set("density", value)}
              />
              <Rows2
                size={14}
                aria-hidden="true"
                className="text-workspace-secondary"
              />
              <span className="flex-1 truncate">{value}</span>
              {density === value ? (
                <Check
                  size={14}
                  className="text-workspace-emerald"
                  aria-hidden="true"
                />
              ) : (
                <Circle
                  size={13}
                  className="text-workspace-muted"
                  aria-hidden="true"
                />
              )}
            </label>
          ))}
        </fieldset>
      </SettingsCard>
      <SettingsCard title="Fonts" plain>
        <div className="grid gap-1 @min-[37rem]:grid-cols-2 @min-[37rem]:gap-5">
          {[
            {
              key: "editor-font",
              label: "Editor font",
              options: ["JetBrains Mono", "System monospace"],
            },
            {
              key: "ui-font",
              label: "UI font",
              options: ["Inter", "System default"],
            },
          ].map(({ key, label, options }) => (
            <SettingsRow key={key} label={label}>
              {(id, labelId) => (
                <WorkspaceSelect
                  id={id}
                  aria-labelledby={labelId}
                  className="w-40 max-w-full"
                  value={preferences.get(key, options[0])}
                  onChange={(event) => preferences.set(key, event.target.value)}
                >
                  {options.map((option) => (
                    <option key={option}>{option}</option>
                  ))}
                </WorkspaceSelect>
              )}
            </SettingsRow>
          ))}
        </div>
        <SettingsRow label="Font size">
          {(id, labelId) => (
            <div className="flex min-w-0 flex-1 basis-44 items-center gap-3 @min-[32rem]:basis-2/3">
              <input
                id={id}
                type="range"
                min={11}
                max={20}
                step={1}
                aria-labelledby={labelId}
                aria-valuetext={`${fontSize} pixels`}
                value={fontSize}
                onChange={(event) =>
                  preferences.set("font-size", event.target.valueAsNumber)
                }
                className={`min-w-0 flex-1 cursor-pointer accent-workspace-accent ${controlFocus}`}
              />
              <output
                htmlFor={id}
                className="w-14 shrink-0 rounded-md border border-workspace-border bg-workspace-panel px-2 py-1.5 text-center text-xs tabular-nums"
              >
                {fontSize} px
              </output>
            </div>
          )}
        </SettingsRow>
      </SettingsCard>
    </>
  );
}
