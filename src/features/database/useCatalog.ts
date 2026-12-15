import { useEffect, useState } from "react";
import { useDatabaseWorkspace } from "./context";
import { databaseService, operationMessage } from "./service";
import type { DatabaseObject } from "./types";

interface CatalogData {
  schemas: string[];
  objects: DatabaseObject[];
}
interface Load<T> {
  key: string;
  data?: T;
  error?: string;
}

export function useCatalog(enabled = true) {
  const { profiles, activeId, selectConnection } = useDatabaseWorkspace();
  const profile = profiles.find(({ id }) => id === activeId);
  const id = profile?.id ?? "";
  const configKey = profile ? JSON.stringify(profile.config) : "";
  const initialDatabase =
    profile?.config.engine === "sqlite"
      ? "main"
      : profile?.config.database || "";
  const [choice, setChoice] = useState({ key: "", database: "" });
  const [catalogVersion, setCatalogVersion] = useState(0);
  const [names, setNames] = useState<Load<string[]>>({ key: "" });
  const [listing, setListing] = useState<Load<CatalogData>>({ key: "" });
  const connectionKey = `${id}/${configKey}`;
  const namesKey = JSON.stringify([connectionKey, catalogVersion]);
  const databases = names.key === namesKey ? (names.data ?? []) : [];
  const database =
    choice.key === connectionKey
      ? choice.database
      : initialDatabase || databases[0] || "";
  const catalogKey = JSON.stringify([connectionKey, database, catalogVersion]);
  const catalog = listing.key === catalogKey ? listing.data : undefined;

  useEffect(() => {
    if (!id || !enabled) return;
    let active = true;
    void databaseService.databases(id).then(
      (data) => {
        if (active) setNames({ key: namesKey, data });
      },
      (error) => {
        if (active)
          setNames({
            key: namesKey,
            error: operationMessage(error, "Could not load databases."),
          });
      },
    );
    return () => {
      active = false;
    };
  }, [id, namesKey, enabled]);

  useEffect(() => {
    if (!id || !database || !enabled) return;
    let active = true;
    void databaseService.objects(id, database).then(
      (data) => {
        if (active) setListing({ key: catalogKey, data });
      },
      (error) => {
        if (active)
          setListing({
            key: catalogKey,
            error: operationMessage(error, "Could not load database objects."),
          });
      },
    );
    return () => {
      active = false;
    };
  }, [id, database, catalogKey, enabled]);

  return {
    profile,
    profiles,
    selectConnection,
    database,
    databases,
    selectDatabase: (database: string) =>
      setChoice({ key: connectionKey, database }),
    schemas: catalog?.schemas ?? [],
    objects: catalog?.objects ?? [],
    error:
      (listing.key === catalogKey ? listing.error : undefined) ??
      (names.key === namesKey ? names.error : undefined),
    loading: Boolean(
      profile &&
      (names.key !== namesKey || (database && listing.key !== catalogKey)),
    ),
    reload: () => setCatalogVersion((version) => version + 1),
  };
}
