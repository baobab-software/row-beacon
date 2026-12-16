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
  const exists = tabs.some((existing) => tableTabKey(existing) === key);
  return {
    tabs: exists ? tabs : [...tabs, tab],
    activeKey: key,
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
