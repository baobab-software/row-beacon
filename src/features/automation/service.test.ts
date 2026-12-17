import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { automation, independentActions } from "./service";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

beforeEach(() => vi.clearAllMocks());

describe("automation commands", () => {
  it("sends typed step inputs without constructing SQL", async () => {
    await automation.testStep("playbook", "read", {
      paymentId: 19,
      amount: "12.34",
    });
    expect(invoke).toHaveBeenCalledWith("automation_test_step", {
      id: "playbook",
      stepId: "read",
      parameters: { paymentId: 19, amount: "12.34" },
    });
    expect(independentActions).toContain("select_records");
    expect(independentActions).not.toContain("capture_records");
    expect(independentActions).not.toContain("ai_review");
  });

  it("persists an explicit automation evidence retention preference", async () => {
    const policy = {
      concurrentRuns: 2,
      historyDays: 30,
      evidenceLimitMib: 128,
      evidenceDays: null,
    };
    await automation.policy(policy);
    expect(invoke).toHaveBeenCalledWith("automation_policy", { policy });
  });

  it("configures signed delivery through the webhook command", async () => {
    const input = {
      endpoint: "https://example.org/events",
      enabled: true,
      events: ["incident.detected"],
      authMode: "hmac_sha256" as const,
      clearToken: false,
    };
    await automation.webhook(input);
    expect(invoke).toHaveBeenCalledWith("automation_webhook", { input });
  });
});
