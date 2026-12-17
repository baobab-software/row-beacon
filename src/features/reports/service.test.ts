import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { reports, reportStatusLabel } from "./service";

describe("report labels", () => {
  it("renders every report lifecycle status", () => {
    expect(reportStatusLabel("draft")).toBe("Draft");
    expect(reportStatusLabel("finalized")).toBe("Finalized");
    expect(reportStatusLabel("superseded")).toBe("Superseded");
    expect(reportStatusLabel("archived")).toBe("Archived");
  });
});

describe("report commands", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue(null);
  });

  it("routes exports through the report export command", async () => {
    await reports.export("report-1", "pdf");
    expect(invoke).toHaveBeenCalledWith("report_export", {
      id: "report-1",
      format: "pdf",
    });
  });

  it("requires explicit confirmation to delete a draft", async () => {
    await reports.remove("report-1");
    expect(invoke).toHaveBeenCalledWith("report_delete", {
      id: "report-1",
      confirmed: true,
    });
  });

  it("generates reports with the selected findings and evidence", async () => {
    await reports.generate({
      investigationId: "case-1",
      templateId: "executive-summary",
      title: "Quarterly findings",
      findingIds: ["f-1"],
      evidenceIds: ["e-1"],
    });
    expect(invoke).toHaveBeenCalledWith("report_generate", {
      input: {
        investigationId: "case-1",
        templateId: "executive-summary",
        title: "Quarterly findings",
        findingIds: ["f-1"],
        evidenceIds: ["e-1"],
      },
    });
  });
});
