import { describe, expect, it } from "vitest";
import type { DatabaseObject } from "../database/types";
import { closeTableTab, openTableTab, tableTabKey } from "./dataExplorerTabs";

function table(name: string, schema = "public"): DatabaseObject {
  return { schema, name, kind: "table" };
}

describe("data explorer tabs", () => {
  it("opens a new tab and activates it", () => {
    const customers = table("customers");
    const result = openTableTab([], customers);
    expect(result.tabs).toEqual([customers]);
    expect(result.activeKey).toBe(tableTabKey(customers));
  });

  it("appends additional tables as separate tabs", () => {
    const customers = table("customers");
    const orders = table("orders");
    const first = openTableTab([], customers);
    const second = openTableTab(first.tabs, orders);
    expect(second.tabs).toEqual([customers, orders]);
    expect(second.activeKey).toBe(tableTabKey(orders));
  });

  it("activates an existing tab instead of duplicating it", () => {
    const customers = table("customers");
    const orders = table("orders");
    const tabs = [customers, orders];
    const result = openTableTab(tabs, customers);
    expect(result.tabs).toBe(tabs);
    expect(result.tabs).toHaveLength(2);
    expect(result.activeKey).toBe(tableTabKey(customers));
  });

  it("reuses a catalog tab when opening the same table through a foreign key", () => {
    const catalog = {
      ...table("users"),
      id: "postgresql://app/public/table/users",
      detail: null,
    };
    const existing = [catalog];
    const opened = openTableTab(existing, table("users"));
    expect(opened.tabs).toBe(existing);
    expect(opened.activeKey).toBe(catalog.id);
  });

  it("treats same-named tables in different schemas as separate tabs", () => {
    const publicUsers = table("users", "public");
    const analyticsUsers = table("users", "analytics");
    const first = openTableTab([], publicUsers);
    const second = openTableTab(first.tabs, analyticsUsers);
    expect(second.tabs).toHaveLength(2);
  });

  it("closing the active tab activates its neighbor", () => {
    const customers = table("customers");
    const orders = table("orders");
    const items = table("items");
    const tabs = [customers, orders, items];

    const closedMiddle = closeTableTab(
      tabs,
      tableTabKey(orders),
      tableTabKey(orders),
    );
    expect(closedMiddle.tabs).toEqual([customers, items]);
    expect(closedMiddle.activeKey).toBe(tableTabKey(items));

    const closedLast = closeTableTab(
      closedMiddle.tabs,
      closedMiddle.activeKey,
      closedMiddle.activeKey,
    );
    expect(closedLast.tabs).toEqual([customers]);
    expect(closedLast.activeKey).toBe(tableTabKey(customers));

    const closedOnly = closeTableTab(
      closedLast.tabs,
      closedLast.activeKey,
      closedLast.activeKey,
    );
    expect(closedOnly.tabs).toEqual([]);
    expect(closedOnly.activeKey).toBe("");
  });

  it("closing an inactive tab keeps the active tab", () => {
    const customers = table("customers");
    const orders = table("orders");
    const tabs = [customers, orders];
    const result = closeTableTab(
      tabs,
      tableTabKey(customers),
      tableTabKey(orders),
    );
    expect(result.tabs).toEqual([customers]);
    expect(result.activeKey).toBe(tableTabKey(customers));
  });

  it("ignores closing an unknown tab", () => {
    const tabs = [table("customers")];
    const activeKey = tableTabKey(tabs[0]);
    expect(closeTableTab(tabs, activeKey, "missing")).toEqual({
      tabs,
      activeKey,
    });
  });
});
