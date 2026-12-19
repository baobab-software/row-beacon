import { invoke } from "@tauri-apps/api/core";
export type HubUser = {
  id: string;
  name: string;
  githubUsername?: string | null;
  avatarUrl?: string | null;
};
export type Session = {
  user: HubUser;
  workspaces: { id: string; name: string; slug: string; role: string }[];
  expiresAt: string;
};
export type Kind =
  | "investigation"
  | "finding"
  | "comment"
  | "review"
  | "evidence"
  | "report"
  | "playbook";
export type RecordItem = {
  id: string;
  parentId: string | null;
  authorId: string;
  kind: Kind;
  version: number;
  data: Record<string, unknown>;
};
export type RecordDetail = Omit<RecordItem, "data"> & {
  data: Record<string, unknown> | null;
  deleted: boolean;
};
export type Activity = {
  cursor: string;
  id: string;
  kind: Kind;
  version: number;
  deleted: boolean;
  unread: boolean;
  createdAt: string;
};
export type Provider = "github" | "jira" | "slack" | "teams";
type Operation =
  | { type: "items"; after?: string }
  | { type: "item"; id: string }
  | { type: "members" }
  | { type: "integrations" }
  | {
      type: "notify_provider";
      provider: Provider;
      investigationId: string;
      approved: true;
    }
  | { type: "changes"; after: string }
  | { type: "mark_read"; through: string }
  | {
      type: "save";
      id: string;
      parentId: string | null;
      mutationId: string;
      baseVersion: number;
      kind: Kind;
      title: string;
      body: string;
      option: string | null;
      assigneeId: string | null;
      explicitShare: boolean;
      steps?: { title: string; instructions: string }[];
    };
export const workspace = <T>(id: string, operation: Operation) =>
  invoke<T>("collaboration_workspace", { workspace: id, operation });
export type HubApproval = { id: string; userCode: string };
export const hub = {
  status: () =>
    invoke<{
      origin: string | null;
      session: Session | null;
      guest: boolean;
      unavailable: boolean;
    }>("collaboration_status"),
  configure: (server: string) =>
    invoke<string>("collaboration_health", { server }),
  start: (server: string) =>
    invoke<HubApproval>("collaboration_start", { server }),
  poll: (attemptId: string) =>
    invoke<Session | null>("collaboration_poll", { attemptId }),
  openBrowser: (attemptId?: string) =>
    invoke<void>("collaboration_browser", { attemptId }),
  cancel: (attemptId: string) =>
    invoke<boolean>("collaboration_cancel", { attemptId }),
  guest: () => invoke<void>("collaboration_guest"),
  disconnect: () => invoke<boolean>("collaboration_disconnect"),
};
