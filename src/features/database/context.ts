import { createContext, useContext } from "react";
import type { ConnectionProfile } from "./types";

export type WizardRequest =
  | { mode: "new" | "import" }
  | { mode: "edit" | "duplicate"; profile: ConnectionProfile };

interface DatabaseWorkspace {
  profiles: ConnectionProfile[];
  activeId: string;
  selectConnection: (id: string) => void;
  showWizard: (request: WizardRequest) => void;
  refresh: () => Promise<void>;
  openConnection: (
    id: string,
    page?: "/sql-editor" | "/data-explorer",
  ) => Promise<void>;
}

export const DatabaseContext = createContext<DatabaseWorkspace | null>(null);

export function useDatabaseWorkspace() {
  const workspace = useContext(DatabaseContext);
  if (!workspace) throw new Error("Database workspace context is missing.");
  return workspace;
}
