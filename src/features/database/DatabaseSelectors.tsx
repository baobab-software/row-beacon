import { Database, Layers, Server } from "lucide-react";
import { WorkspaceSelect } from "../../components/ui/WorkspaceControls";
import type { useCatalog } from "./useCatalog";

type Catalog = ReturnType<typeof useCatalog>;

export function DatabaseSelectors({
  catalog,
  schema,
  setSchema,
  labels = false,
  allowSchema = true,
  allSchemas = false,
  schemaLabel = "Schema",
  disabled = false,
  connectionRef,
}: {
  catalog: Catalog;
  schema: string;
  setSchema: (schema: string) => void;
  labels?: boolean;
  allowSchema?: boolean;
  allSchemas?: boolean;
  schemaLabel?: string;
  disabled?: boolean;
  connectionRef?: React.Ref<HTMLButtonElement>;
}) {
  const databases = [
    ...new Set([catalog.database, ...catalog.databases].filter(Boolean)),
  ];
  const showSchema = catalog.capabilities?.supportsSchemas !== false;
  return (
    <div
      className={`grid gap-2.5 ${showSchema ? "@min-[31rem]:grid-cols-3" : "@min-[31rem]:grid-cols-2"} ${labels ? "" : "max-w-[46rem]"}`}
    >
      <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
        <span className={labels ? "" : "sr-only"}>Connection</span>
        <WorkspaceSelect
          icon={Database}
          triggerRef={connectionRef}
          value={catalog.profile?.id ?? ""}
          disabled={disabled}
          onChange={(event) => catalog.selectConnection(event.target.value)}
          triggerClassName="text-xs"
        >
          <option value="">Select connection...</option>
          {catalog.profiles.map((profile) => (
            <option key={profile.id} value={profile.id}>
              {profile.name}
            </option>
          ))}
        </WorkspaceSelect>
      </label>
      <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
        <span className={labels ? "" : "sr-only"}>Database</span>
        <WorkspaceSelect
          icon={Server}
          value={catalog.database}
          disabled={disabled || databases.length === 0}
          onChange={(event) => catalog.selectDatabase(event.target.value)}
          triggerClassName="text-xs"
        >
          <option value="" disabled>
            Select database...
          </option>
          {databases.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </WorkspaceSelect>
      </label>
      {showSchema && (
        <label className="grid min-w-0 gap-1 text-xs text-workspace-secondary">
          <span className={labels ? "" : "sr-only"}>{schemaLabel}</span>
          <WorkspaceSelect
            icon={Layers}
            value={schema}
            disabled={disabled || !allowSchema || catalog.schemas.length === 0}
            onChange={(event) => setSchema(event.target.value)}
            triggerClassName="text-xs"
          >
            <option value="">
              {allSchemas ? "All schemas" : "Select schema..."}
            </option>
            {catalog.schemas.map((name) => (
              <option key={name} value={name}>
                {name}
              </option>
            ))}
          </WorkspaceSelect>
        </label>
      )}
    </div>
  );
}
