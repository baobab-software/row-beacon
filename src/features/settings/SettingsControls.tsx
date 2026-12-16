import { useId, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import {
  controlFocus,
  secondaryButton,
} from "../../components/ui/WorkspaceButtons";
import {
  fieldControl,
  WorkspaceSelect,
} from "../../components/ui/WorkspaceControls";
import type { SettingGroup } from "./settingsModel";
import type { useSettingsPreferences } from "./useSettingsPreferences";

export type Preferences = ReturnType<typeof useSettingsPreferences>;

export function SettingsCard({
  title,
  description,
  actions,
  icon: Icon,
  plain = false,
  children,
}: {
  title: string;
  description?: string;
  actions?: ReactNode;
  icon?: LucideIcon;
  plain?: boolean;
  children: ReactNode;
}) {
  const id = useId();
  return (
    <section
      aria-labelledby={id}
      className={
        plain
          ? "min-w-0"
          : "min-w-0 rounded-xl border border-workspace-border bg-workspace-card/65 px-3 py-2.5 sm:px-4"
      }
    >
      <div className="flex flex-wrap items-start justify-between gap-x-3 gap-y-2">
        <div>
          <h2
            id={id}
            className={`flex items-center gap-2 font-semibold ${plain ? "text-[15px] @min-[64rem]:text-[17px]" : "text-sm"}`}
          >
            {Icon && (
              <Icon
                size={17}
                className="text-workspace-emerald"
                aria-hidden="true"
              />
            )}
            {title}
          </h2>
          {description && (
            <p className="mt-0.5 text-xs text-workspace-secondary">
              {description}
            </p>
          )}
        </div>
        {actions}
      </div>
      <div
        className={`mt-1 divide-y divide-workspace-border/70 ${plain ? "border-t border-workspace-border/75" : ""}`}
      >
        {children}
      </div>
    </section>
  );
}

export function UnavailableButton({
  icon: Icon,
  children,
  danger = false,
}: {
  icon: LucideIcon;
  children: string;
  danger?: boolean;
}) {
  return (
    <button
      type="button"
      disabled
      title="Unavailable in this version"
      className={`${secondaryButton} shrink-0 cursor-not-allowed opacity-65 disabled:hover:bg-transparent ${danger ? "border-workspace-destructive/45 text-workspace-destructive" : ""}`}
    >
      <Icon size={13} aria-hidden="true" /> {children}
    </button>
  );
}

export function SettingsRow({
  label,
  description,
  children,
}: {
  label: string;
  description?: string;
  children: (id: string, labelId: string, descriptionId?: string) => ReactNode;
}) {
  const id = useId();
  const labelId = `${id}-label`;
  const descriptionId = description ? `${id}-description` : undefined;
  return (
    <div className="flex min-w-0 flex-wrap items-center justify-between gap-x-4 gap-y-2 px-0.5 py-1.5 @min-[35rem]:flex-nowrap @min-[64rem]:px-3 @min-[64rem]:py-2.5">
      <div className="min-w-0 flex-1 basis-36">
        <p id={labelId} className="text-[13px] leading-snug font-semibold">
          {label}
        </p>
        {description && (
          <p
            id={descriptionId}
            className="mt-0.5 text-[11px] leading-snug text-workspace-secondary"
          >
            {description}
          </p>
        )}
      </div>
      {children(id, labelId, descriptionId)}
    </div>
  );
}

function Toggle({
  id,
  labelId,
  descriptionId,
  checked,
  onChange,
}: {
  id: string;
  labelId: string;
  descriptionId?: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-labelledby={labelId}
      aria-describedby={descriptionId}
      onClick={() => onChange(!checked)}
      className={`flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full border p-0.5 ${checked ? "justify-end border-workspace-accent bg-workspace-accent" : "justify-start border-workspace-border bg-workspace-elevated"} ${controlFocus}`}
    >
      <span
        className={`size-3.5 rounded-full ${checked ? "bg-white" : "bg-workspace-muted"}`}
      />
    </button>
  );
}

export function PreferenceGroup({
  group,
  preferences,
  children,
  leading,
  plain,
}: {
  group: SettingGroup;
  preferences: Preferences;
  children?: ReactNode;
  leading?: ReactNode;
  plain?: boolean;
}) {
  return (
    <SettingsCard title={group.title} plain={plain}>
      {leading}
      {group.rows.map((row) => (
        <SettingsRow
          key={row.key}
          label={row.label}
          description={row.description}
        >
          {(id, labelId, descriptionId) => {
            const accessibility = {
              id,
              "aria-labelledby": labelId,
              "aria-describedby": descriptionId,
            };
            if (row.kind === "toggle") {
              return (
                <Toggle
                  id={id}
                  labelId={labelId}
                  descriptionId={descriptionId}
                  checked={preferences.get(row.key, row.initial)}
                  onChange={(value) => preferences.set(row.key, value)}
                />
              );
            }
            if (row.kind === "select") {
              const options = row.options.map((option) =>
                typeof option === "string"
                  ? { value: option, label: option }
                  : option,
              );
              const current = preferences.get(row.key, row.initial);
              return (
                <WorkspaceSelect
                  {...accessibility}
                  className="w-44 max-w-full @min-[48rem]:w-56"
                  triggerClassName="h-8"
                  value={
                    options.some(({ value }) => value === current)
                      ? current
                      : row.initial
                  }
                  onChange={(event) =>
                    preferences.set(row.key, event.target.value)
                  }
                >
                  {options.map(({ value, label }) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </WorkspaceSelect>
              );
            }
            return (
              <input
                {...accessibility}
                type="text"
                maxLength={80}
                value={preferences.get(row.key, row.initial)}
                onChange={(event) =>
                  preferences.set(row.key, event.target.value)
                }
                className={`h-8! w-44 max-w-full @min-[48rem]:w-56 ${fieldControl}`}
              />
            );
          }}
        </SettingsRow>
      ))}
      {children}
    </SettingsCard>
  );
}
