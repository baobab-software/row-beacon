import { describe, expect, it } from "vitest";
import { label, recordLabel, type RecordRef } from "./service";

describe("investigation display", () => {
  it("keeps the schema and every composite key in record breadcrumbs", () => {
    const record: RecordRef = {
      connectionId: "connection",
      database: "workspace",
      schema: "investigation_demo",
      table: "order_items",
      key: [
        { column: "order_id", value: "9007199254740993" },
        { column: "line_no", value: "2" },
      ],
    };
    expect(recordLabel(record)).toBe(
      "investigation_demo.order_items (order_id=9007199254740993, line_no=2)",
    );
  });

  it("renders investigation statuses as words", () => {
    expect(label("under_review")).toBe("under review");
    expect(label("on_hold")).toBe("on hold");
  });
});
