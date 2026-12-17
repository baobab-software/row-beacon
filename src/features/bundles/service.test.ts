import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { bundles } from "./service";

describe("bundle commands", () => {
  beforeEach(() => {
    invoke.mockReset();
    invoke.mockResolvedValue(null);
  });

  it("exports bundles with the selected investigation data", async () => {
    await bundles.exportBundle({
      investigationId: "case-1",
      findingIds: ["f-1"],
      evidenceIds: ["e-1"],
      reportIds: ["r-1"],
    });
    expect(invoke).toHaveBeenCalledWith("bundle_export", {
      input: {
        investigationId: "case-1",
        findingIds: ["f-1"],
        evidenceIds: ["e-1"],
        reportIds: ["r-1"],
      },
    });
  });

  it("imports bundles through the dialog-driven command", async () => {
    await bundles.importBundle();
    expect(invoke).toHaveBeenCalledWith("bundle_import");
  });

  it("requires explicit confirmation to delete exported bundles and reviews", async () => {
    await bundles.remove("bundle-1");
    await bundles.removeReview("review-1");
    expect(invoke).toHaveBeenNthCalledWith(1, "bundle_delete", {
      id: "bundle-1",
      confirmed: true,
    });
    expect(invoke).toHaveBeenNthCalledWith(2, "bundle_delete_review", {
      id: "review-1",
      confirmed: true,
    });
  });

  it("verifies imported reviews by id", async () => {
    await bundles.verifyReview("review-1");
    expect(invoke).toHaveBeenCalledWith("bundle_verify_review", {
      id: "review-1",
    });
  });
});
