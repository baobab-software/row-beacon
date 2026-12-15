import { ChevronDown, Database, Layers, Server } from "lucide-react";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import type { useCatalog } from "./useCatalog";

type Catalog = ReturnType<typeof useCatalog>;
const selector = `relative flex min-h-9 min-w-0 items-center rounded-lg border border-workspace-border bg-workspace-card ${controlFocus}`;
const select = `h-9 w-full min-w-0 cursor-pointer appearance-none rounded-lg bg-transparent pr-8 pl-9 text-xs disabled:cursor-default disabled:text-workspace-muted ${controlFocus}`;
const chevron =
  "pointer-events-none absolute right-2.5 text-workspace-secondary";

export function DatabaseSelectors({
  catalog,
  schema,
  setSchema,
  labels = false,
  allowSchema = true,
  disabled = false,
  connectionRef,
}: {
  catalog: Catalog;
  schema: string;
  setSchema: (schema: string) => void;
  labels?: boolean;
  allowSchema?: boolean;
  disabled?: boolean;
  connectionRef?: React.Ref<HTMLSelectElement>;
}) {
  const databases = [
    ...new Set([catalog.database, ...catalog.databases].filter(Boolean)),
  ];
  return (
    <div
      className={`grid gap-2.5 @min-[31rem]:grid-cols-3 ${labels ? "" : "max-w-[46rem]"}`}
    >
      <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
        <span className={labels ? "" : "sr-only"}>Connection</span>
        <span className={selector}>
          <Database
            size={16}
            className="pointer-events-none absolute left-3 text-workspace-emerald"
            aria-hidden="true"
          />
          <select
            ref={connectionRef}
            value={catalog.profile?.id ?? ""}
            disabled={disabled}
            onChange={(event) => catalog.selectConnection(event.target.value)}
            className={select}
          >
            <option value="">Select connection...</option>
            {catalog.profiles.map((profile) => (
              <option key={profile.id} value={profile.id}>
                {profile.name}
              </option>
            ))}
          </select>
          <ChevronDown size={14} className={chevron} aria-hidden="true" />
        </span>
      </label>
      <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
        <span className={labels ? "" : "sr-only"}>Database</span>
        <span className={selector}>
          <Server
            size={16}
            className="pointer-events-none absolute left-3"
            aria-hidden="true"
          />
          <select
            value={catalog.database}
            disabled={disabled || databases.length === 0}
            onChange={(event) => catalog.selectDatabase(event.target.value)}
            className={select}
          >
            <option value="" disabled>
              Select database...
            </option>
            {databases.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
          <ChevronDown size={14} className={chevron} aria-hidden="true" />
        </span>
      </label>
      <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
        <span className={labels ? "" : "sr-only"}>Schema</span>
        <span className={selector}>
          <Layers
            size={16}
            className="pointer-events-none absolute left-3"
            aria-hidden="true"
          />
          <select
            value={schema}
            disabled={disabled || !allowSchema || catalog.schemas.length === 0}
            onChange={(event) => setSchema(event.target.value)}
            className={select}
          >
            <option value="">Select schema...</option>
            {catalog.schemas.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </select>
          <ChevronDown size={14} className={chevron} aria-hidden="true" />
        </span>
      </label>
    </div>
  );
}
