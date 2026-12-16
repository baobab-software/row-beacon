import { describe, expect, it } from "vitest";
import { anomalyOutcomeLabel, outcomeLabel } from "./service";

describe("verification result labels", () => {
  it("distinguishes technical failures from detected violations", () => {
    expect(outcomeLabel({ status: "failed", result: null })).toBe(
      "Execution error",
    );
    expect(
      outcomeLabel({
        status: "completed",
        result: {
          evaluated: "60",
          violations: "1",
          keys: ["100"],
          outcome: "failed",
          truncated: false,
          elapsedMs: 2,
          sql: "",
        },
      }),
    ).toBe("Violations exceed threshold");
  });

  it("leaves cancelled and incomplete runs distinct from passing outcomes", () => {
    expect(outcomeLabel({ status: "cancelled", result: null })).toBe(
      "Cancelled",
    );
    expect(outcomeLabel({ status: "running", result: null })).toBe(
      "Interrupted or still running",
    );
  });

  it("keeps statistical anomaly observations separate from errors", () => {
    const outcome = {
      outcome: "observations",
      evaluated: 40,
      totalAnomalies: 1,
      observations: [],
      truncated: false,
      note: null,
      elapsedMs: 2,
      limits: "bounded",
    };
    expect(
      anomalyOutcomeLabel({
        status: "completed",
        result: outcome,
      }),
    ).toBe("Anomaly observations");
    expect(
      anomalyOutcomeLabel({
        status: "completed",
        result: { ...outcome, outcome: "no_observations", totalAnomalies: 0 },
      }),
    ).toBe("No observations");
    expect(
      anomalyOutcomeLabel({
        status: "failed",
        result: null,
      }),
    ).toBe("Execution error");
    expect(
      anomalyOutcomeLabel({
        status: "cancelled",
        result: null,
      }),
    ).toBe("Cancelled");
  });
});
