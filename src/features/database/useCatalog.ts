import { useEffect, useState } from "react";
import { useDatabaseWorkspace } from "./context";
import { databaseService, errorCode, operationMessage } from "./service";
import type { DatabaseObject } from "./types";

interface Load<T> {
  key: string;
  data?: T;
  error?: string;
}

export function useCatalog(
  enabled = true,
  {
    relationsOnly = false,
    initialDatabase,
  }: { relationsOnly?: boolean; initialDatabase?: string } = {},
) {
  const {
    profiles,
    engineCapabilities,
    activeId,
    selectConnection,
    refresh,
    sessions,
  } = useDatabaseWorkspace();
  const profile = profiles.find(({ id }) => id === activeId);
  const id = profile?.id ?? "";
  const capabilities = profile && engineCapabilities(profile.config.engine);
  const session = sessions.find((item) => item.connectionId === id);
  const [choice, setChoice] = useState({ key: "", database: "" });
  const [version, setVersion] = useState(0);
  const [names, setNames] = useState<Load<string[]>>({ key: "" });
  const [listing, setListing] = useState<Load<string[]>>({ key: "" });
  const [objects, setObjects] = useState<
    Record<string, Load<DatabaseObject[]>>
  >({});
  const [connectError, setConnectError] = useState<{
    id: string;
    message: string;
  }>();
  const [opening, setOpening] = useState<string>();
  const connectionKey = JSON.stringify([id, session?.sessionId]);
  const namesKey = JSON.stringify([connectionKey, version]);
  const databases = names.key === namesKey ? (names.data ?? []) : [];
  const database =
    choice.key === connectionKey
      ? choice.database
      : initialDatabase ||
        session?.databaseName ||
        profile?.config.database ||
        databases[0] ||
        "";
  const catalogKey = JSON.stringify([
    connectionKey,
    database,
    version,
    relationsOnly,
  ]);
  const schemas = listing.key === catalogKey ? (listing.data ?? []) : [];
  const connected = !!session;

  async function open(next: string) {
    selectConnection(next);
    setConnectError(undefined);
    if (!next || sessions.some(({ connectionId }) => connectionId === next))
      return;
    setOpening(next);
    try {
      await databaseService.open(next);
      await refresh();
    } catch (error) {
      if (errorCode(error) === "SESSION_ALREADY_EXISTS") await refresh();
      else
        setConnectError({
          id: next,
          message: operationMessage(error, "Could not open the connection."),
        });
    } finally {
      setOpening((current) => (current === next ? undefined : current));
    }
  }

  useEffect(() => {
    if (!id || !enabled || !connected) return;
    let live = true;
    void databaseService.databases(id).then(
      (data) => {
        if (live) setNames({ key: namesKey, data });
      },
      (error) => {
        if (live)
          setNames({
            key: namesKey,
            error: operationMessage(error, "Could not load databases."),
          });
      },
    );
    return () => {
      live = false;
    };
  }, [id, namesKey, enabled, connected]);

  useEffect(() => {
    if (!id || !database || !enabled || !connected) return;
    let live = true;
    void databaseService.schemas(id, database).then(
      (data) => {
        if (live) setListing({ key: catalogKey, data });
      },
      (error) => {
        if (live)
          setListing({
            key: catalogKey,
            error: operationMessage(error, "Could not load schemas."),
          });
      },
    );
    return () => {
      live = false;
    };
  }, [id, database, catalogKey, enabled, connected]);

  function loadSchema(schema: string, force = false) {
    if (
      !connected ||
      !database ||
      (!force && objects[schema]?.key === catalogKey)
    )
      return;
    setObjects((current) => ({ ...current, [schema]: { key: catalogKey } }));
    void databaseService.objects(id, database, schema, relationsOnly).then(
      (data) =>
        setObjects((current) =>
          current[schema]?.key === catalogKey
            ? { ...current, [schema]: { key: catalogKey, data } }
            : current,
        ),
      (error) =>
        setObjects((current) =>
          current[schema]?.key === catalogKey
            ? {
                ...current,
                [schema]: {
                  key: catalogKey,
                  error: operationMessage(
                    error,
                    "Could not load schema objects.",
                  ),
                },
              }
            : current,
        ),
    );
  }

  return {
    profile,
    profiles,
    capabilities,
    connected,
    opening: opening === id,
    selectConnection: (next: string) => void open(next),
    retry: () =>
      connected ? setVersion((current) => current + 1) : void open(id),
    database,
    databases,
    schemas,
    loadSchema,
    selectDatabase: (database: string) =>
      setChoice({ key: connectionKey, database }),
    generation: version,
    schemaObjects: (schema: string) =>
      objects[schema]?.key === catalogKey ? objects[schema] : undefined,
    error:
      (connectError?.id === id ? connectError.message : undefined) ??
      (listing.key === catalogKey ? listing.error : undefined) ??
      (names.key === namesKey ? names.error : undefined),
    loading:
      opening === id ||
      (connected &&
        (names.key !== namesKey ||
          Boolean(database && listing.key !== catalogKey))),
    reload: () => setVersion((current) => current + 1),
  };
}
