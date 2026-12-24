import { createContext, useContext } from "react";
import type {
  ConnectionProfile,
  EngineDefinition,
  SessionInfo,
  Workspace,
} from "./types";

export type WizardRequest =
  | { mode: "new" | "import" }
  | { mode: "edit" | "duplicate"; profile: ConnectionProfile };

interface DatabaseWorkspace {
  profiles: ConnectionProfile[];
  engines: EngineDefinition[];
  workspace: Workspace;
  sessions: SessionInfo[];
  activeId: string;
  selectConnection: (id: string) => void;
  showWizard: (request: WizardRequest) => void;
  refresh: () => Promise<void>;
  openQuery: (
    sql: string,
    connectionId?: string | null,
    database?: string | null,
    schema?: string | null,
  ) => void;
  openConnection: (
    id: string,
    page?: "/sql-editor" | "/data-explorer",
  ) => Promise<void>;
  disconnectConnection: (id: string) => Promise<void>;
}

export const DatabaseContext = createContext<DatabaseWorkspace | null>(null);

export function useDatabaseWorkspace() {
  const workspace = useContext(DatabaseContext);
  if (!workspace) throw new Error("Database workspace context is missing.");
  return workspace;
}
