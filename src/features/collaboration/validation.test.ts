import { describe, expect, it } from "vitest";
import { validateSharedInput } from "./validation";

describe("validateSharedInput", () => {
  it.each([
    [" ", true],
    ["x", false],
    ["\u0085", false],
    ["\uFEFF", true],
  ] as const)("classifies playbook step text %j like Rust", (text, blank) => {
    expect(
      validateSharedInput({
        kind: "playbook",
        title: "Playbook",
        body: "",
        steps: [{ title: text, instructions: text }],
      }),
    ).toEqual(
      blank
        ? {
            "steps.0.title": "Step 1 title is required.",
            "steps.0.instructions": "Step 1 instructions are required.",
          }
        : {},
    );
  });

  it("measures every Hub content limit in UTF-8 bytes", () => {
    expect(
      validateSharedInput({
        kind: "playbook",
        title: "🙂".repeat(40),
        body: "a".repeat(8000),
        steps: [{ title: "a".repeat(160), instructions: "🙂".repeat(250) }],
      }),
    ).toEqual({});

    expect(
      validateSharedInput({
        kind: "playbook",
        title: "🙂".repeat(41),
        body: "a".repeat(8001),
        steps: [{ title: "🙂".repeat(41), instructions: "🙂".repeat(251) }],
      }),
    ).toEqual({
      title: "Title must be 160 UTF-8 bytes or fewer.",
      body: "Content must be 8,000 UTF-8 bytes or fewer.",
      "steps.0.title": "Step 1 title must be 160 UTF-8 bytes or fewer.",
      "steps.0.instructions":
        "Step 1 instructions must be 1,000 UTF-8 bytes or fewer.",
    });
  });
});
