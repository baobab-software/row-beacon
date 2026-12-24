import {
  ArrowDownUp,
  Bookmark,
  ClipboardList,
  FileText,
  HardDrive,
  ListChecks,
  CodeXml,
  Database,
  History,
  House,
  Package,
  Settings,
  Sparkles,
  ShieldCheck,
  Table2,
  Workflow,
  Users,
} from "lucide-react";
import { useSyncExternalStore } from "react";

export const workspaceRoutes = [
  { path: "/", label: "Overview", icon: House, group: "Workspace" },
  {
    path: "/connections",
    label: "Connections",
    icon: Database,
    group: "Workspace",
  },
  { path: "/ask-data", label: "Ask Data", icon: Sparkles, group: "Workspace" },
  {
    path: "/sql-editor",
    label: "SQL Editor",
    icon: CodeXml,
    group: "Workspace",
  },
  {
    path: "/data-explorer",
    label: "Data Explorer",
    icon: Table2,
    group: "Workspace",
  },
  { path: "/erd", label: "ERD", icon: Workflow, group: "Workspace" },
  {
    path: "/investigations",
    label: "Investigations",
    icon: ClipboardList,
    group: "Workspace",
  },
  {
    path: "/collaboration",
    label: "Collaboration",
    icon: Users,
    group: "Workspace",
  },
  {
    path: "/automation",
    label: "Automation",
    icon: Workflow,
    group: "Workspace",
  },
  {
    path: "/verification",
    label: "Verification",
    icon: ListChecks,
    group: "Workspace",
  },
  {
    path: "/evidence",
    label: "Evidence Library",
    icon: ShieldCheck,
    group: "Workspace",
  },
  {
    path: "/reports",
    label: "Reports",
    icon: FileText,
    group: "Workspace",
  },
  {
    path: "/bundles",
    label: "Bundles",
    icon: Package,
    group: "Workspace",
  },
  {
    path: "/query-history",
    label: "Query History",
    icon: History,
    group: "Manage",
  },
  {
    path: "/saved-queries",
    label: "Saved Queries",
    icon: Bookmark,
    group: "Manage",
  },
  {
    path: "/import-export",
    label: "Import / Export",
    icon: ArrowDownUp,
    group: "Manage",
  },
  { path: "/storage", label: "Storage", icon: HardDrive, group: "Manage" },
  { path: "/settings", label: "Settings", icon: Settings, group: "Manage" },
] as const;

export type WorkspaceRoute = (typeof workspaceRoutes)[number];
export type WorkspacePath = WorkspaceRoute["path"];

export function workspaceHref(path: WorkspacePath) {
  return `#${path}`;
}

function subscribe(onChange: () => void) {
  window.addEventListener("hashchange", onChange);
  return () => window.removeEventListener("hashchange", onChange);
}

function getRoute(): WorkspaceRoute {
  const hash = window.location.hash.slice(1).split("?")[0];
  const path = hash.startsWith("/settings/")
    ? "/settings"
    : hash.startsWith("/investigations/")
      ? "/investigations"
      : hash.startsWith("/evidence/")
        ? "/evidence"
        : hash.startsWith("/reports/")
          ? "/reports"
          : hash;
  return (
    workspaceRoutes.find((route) => route.path === path) ?? workspaceRoutes[0]
  );
}

export function useWorkspaceRoute() {
  return useSyncExternalStore(subscribe, getRoute);
}

function getHash() {
  return window.location.hash;
}

export function useWorkspaceHash() {
  return useSyncExternalStore(subscribe, getHash);
}
