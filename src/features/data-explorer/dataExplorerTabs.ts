import type { DatabaseObject } from "../database/types";

export function tableTabKey(
  tab: Pick<DatabaseObject, "schema" | "name" | "id">,
) {
  return tab.id ?? JSON.stringify([tab.schema, tab.name]);
}

export function openTableTab(
  tabs: DatabaseObject[],
  tab: DatabaseObject,
): { tabs: DatabaseObject[]; activeKey: string } {
  const key = tableTabKey(tab);
  const existing = tabs.find((candidate) =>
    candidate.id && tab.id
      ? candidate.id === tab.id
      : candidate.schema === tab.schema &&
        candidate.name === tab.name &&
        candidate.kind === tab.kind &&
        (candidate.detail ?? null) === (tab.detail ?? null),
  );
  return {
    tabs: existing ? tabs : [...tabs, tab],
    activeKey: existing ? tableTabKey(existing) : key,
  };
}

export function closeTableTab(
  tabs: DatabaseObject[],
  activeKey: string,
  key: string,
): { tabs: DatabaseObject[]; activeKey: string } {
  const index = tabs.findIndex((tab) => tableTabKey(tab) === key);
  if (index === -1) return { tabs, activeKey };
  const remaining = tabs.filter((_, position) => position !== index);
  if (key !== activeKey) return { tabs: remaining, activeKey };
  const neighbor = remaining[Math.min(index, remaining.length - 1)];
  return {
    tabs: remaining,
    activeKey: neighbor ? tableTabKey(neighbor) : "",
  };
}
