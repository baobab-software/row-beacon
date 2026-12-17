import { Channel, invoke } from "@tauri-apps/api/core";
import type { QueryOutput } from "../database/types";

export const providers = {
  ollama: "Ollama",
  groq: "Groq",
  openai: "OpenAI",
  anthropic: "Anthropic Claude",
  gemini: "Google Gemini",
  custom: "Custom OpenAI-compatible",
} as const;

export type Provider = keyof typeof providers;

export interface Preferences {
  provider: Provider;
  label: string;
  endpoint: string;
  enabled: boolean;
  defaultModel: string;
  format: "json" | "schema";
  stream: boolean;
  timeoutSeconds: number;
  anthropicVersion: string | null;
  pricing?: {
    model: string;
    inputPerMillion: number;
    outputPerMillion: number;
  } | null;
}

export interface Configuration extends Preferences {
  id: string;
  revision: string;
  isDefault: boolean;
  hasKey: boolean;
  local: boolean;
}

export interface Model {
  id: string;
  name: string;
  text: boolean | null;
  structured: boolean | null;
  streaming: boolean | null;
  contextTokens: number | null;
  status: string;
}

interface Tokens {
  input: number | null;
  output: number | null;
}

export interface Usage {
  totals: {
    providerLabel: string;
    requests: number;
    inputTokens: number | null;
    outputTokens: number | null;
    durationMs: number;
    estimatedCostUsd: number | null;
    errors: number;
  }[];
  recent: {
    providerLabel: string;
    model: string;
    durationMs: number;
    inputTokens: number | null;
    outputTokens: number | null;
    requestedAt: string;
    errorCode: string | null;
    httpStatus: number | null;
    estimatedCostUsd: number | null;
  }[];
}

export const tasks = {
  schema: "Explore schema",
  ask: "Ask Data",
  sql: "Generate SQL",
  explain: "Explain SQL",
  correct: "Correct a SQL error",
  visualization: "Suggest a visualization",
  investigation: "Assist an investigation",
  verification: "Suggest a verification rule",
  report: "Draft from evidence",
  text: "General question",
} as const;

export type Task = keyof typeof tasks;

export interface Message {
  role: "user" | "assistant";
  content: string;
}

export interface Target {
  connectionId: string;
  database: string;
  schema: string;
}

interface GenerateInput {
  id: string;
  configurationId: string;
  consentRevision: string;
  model: string;
  task: Task;
  messages: Message[];
  target?: Target;
  includeSchema: boolean;
  investigationId?: string;
  reportId?: string;
}

export interface GenerationResult {
  answer: {
    kind: "answer" | "clarification" | "sql";
    text: string;
    sql: string;
  };
  approvalId: string | null;
  tokens: Tokens;
  durationMs: number;
}

export function askHref(
  task: Task,
  options: { investigationId?: string; reportId?: string } = {},
) {
  const query = new URLSearchParams({ task });
  if (options.investigationId)
    query.set("investigation", options.investigationId);
  if (options.reportId) query.set("report", options.reportId);
  return `#/ask-data?${query}`;
}

export const ai = {
  configurations: () => invoke<Configuration[]>("ai_configurations"),
  save: (input: {
    id?: string;
    revision?: string;
    preferences: Preferences;
    apiKey?: string;
    clearKey: boolean;
    isDefault: boolean;
  }) => invoke<Configuration>("ai_save_configuration", { input }),
  remove: (id: string) => invoke<void>("ai_remove_configuration", { id }),
  discover: (configuration: Configuration) =>
    invoke<Model[]>("ai_discover_models", {
      id: configuration.id,
      revision: configuration.revision,
    }),
  generate: (
    input: GenerateInput,
    update: (progress: { bytes: number; text?: string }) => void,
  ) => {
    const progress = new Channel<{ bytes: number; text?: string }>();
    progress.onmessage = update;
    return invoke<GenerationResult>("ai_generate", { input, progress });
  },
  cancel: (id: string) => invoke<boolean>("ai_cancel", { id }),
  checkApproval: (approvalId: string) =>
    invoke<void>("ai_check_approval", { approvalId }),
  run: (approvalId: string, executionId: string) =>
    invoke<QueryOutput>("ai_run_approved", {
      approvalId,
      executionId,
      approved: true,
    }),
  usage: () => invoke<Usage>("ai_usage"),
};
