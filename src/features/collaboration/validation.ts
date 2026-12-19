import type { Kind } from "./service";

type SharedStep = { title: string; instructions: string };
type SharedInput = {
  kind: Kind;
  title: string;
  body: string;
  steps: SharedStep[];
};
type SharedField =
  "title" | "body" | `steps.${number}.title` | `steps.${number}.instructions`;

// Keep this ECMAScript whitespace check in sync with is_blank_playbook_step in Rust.
const isBlankStep = (value: string) => /^\s*$/u.test(value);

export function validateSharedInput(input: SharedInput) {
  const errors: Partial<Record<SharedField, string>> = {};
  const byteLength = (value: string) => new TextEncoder().encode(value).length;

  if (byteLength(input.title) > 160)
    errors.title = "Title must be 160 UTF-8 bytes or fewer.";
  if (byteLength(input.body) > 8000)
    errors.body = "Content must be 8,000 UTF-8 bytes or fewer.";
  if (input.kind === "playbook") {
    input.steps.forEach((step, index) => {
      if (isBlankStep(step.title))
        errors[`steps.${index}.title`] = `Step ${index + 1} title is required.`;
      if (isBlankStep(step.instructions))
        errors[`steps.${index}.instructions`] =
          `Step ${index + 1} instructions are required.`;
      if (byteLength(step.title) > 160)
        errors[`steps.${index}.title`] =
          `Step ${index + 1} title must be 160 UTF-8 bytes or fewer.`;
      if (byteLength(step.instructions) > 1000)
        errors[`steps.${index}.instructions`] =
          `Step ${index + 1} instructions must be 1,000 UTF-8 bytes or fewer.`;
    });
  }

  return errors;
}
