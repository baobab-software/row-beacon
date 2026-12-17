import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import {
  evidence,
  evidenceLabel,
  formatBytes,
  sensitivityHint,
  sensitivityLabel,
} from "./service";

describe("evidence presentation", () => {
  it("formats binary storage sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
    expect(formatBytes(1536)).toBe("1.50 KiB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MiB");
  });

  it("renders evidence types and sensitivity as words", () => {
    expect(evidenceLabel("database_records")).toBe("database records");
    expect(evidenceLabel("verification_result")).toBe("verification result");
    expect(sensitivityLabel("confidential")).toBe("Confidential");
  });
});

describe("evidence commands", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue([]);
  });

  it("sends filters and pagination to the evidence list command", async () => {
    invoke.mockResolvedValue({ rows: [], total: 0 });
    await evidence.list({
      investigationId: "case-1",
      evidenceType: "finding",
      sensitivity: "restricted",
      integrity: "verified",
      limit: 50,
    });
    expect(invoke).toHaveBeenCalledWith("evidence_list", {
      filter: {
        investigationId: "case-1",
        evidenceType: "finding",
        sensitivity: "restricted",
        integrity: "verified",
        limit: 50,
      },
    });
  });

  it("requires explicit confirmation to delete evidence", async () => {
    await evidence.remove("evidence-1");
    expect(invoke).toHaveBeenCalledWith("evidence_delete", {
      id: "evidence-1",
      confirmed: true,
    });
  });

  it("passes finding links and unlinks through dedicated commands", async () => {
    await evidence.linkFinding("e-1", "i-1", "f-1");
    await evidence.unlinkFinding("e-1", "i-1", "f-1");
    expect(invoke).toHaveBeenNthCalledWith(1, "evidence_link_finding", {
      evidenceId: "e-1",
      investigationId: "i-1",
      findingId: "f-1",
    });
    expect(invoke).toHaveBeenNthCalledWith(2, "evidence_unlink_finding", {
      evidenceId: "e-1",
      investigationId: "i-1",
      findingId: "f-1",
    });
  });

  it("suggests stronger sensitivity when field names look sensitive", async () => {
    invoke.mockResolvedValue([
      {
        field: "password_hash",
        category: "credential",
        reason: "credential",
      },
    ]);
    const hint = await sensitivityHint(["password_hash", "id"]);
    expect(hint.sensitivity).toBe("restricted");
    expect(hint.suggestions).toHaveLength(1);
  });

  it("does not raise sensitivity when no fields are sensitive", async () => {
    invoke.mockResolvedValue([]);
    const hint = await sensitivityHint(["order_id"]);
    expect(hint.sensitivity).toBeNull();
    expect(hint.suggestions).toEqual([]);
  });
});
