import {
  ArrowDownUp,
  Bookmark,
  CodeXml,
  Database,
  History,
  Info,
  Palette,
  Settings2,
  ShieldCheck,
  Sparkles,
  Table2,
  UserRound,
} from "lucide-react";

const generalSection = {
  id: "general",
  label: "General",
  icon: Settings2,
  description: "Configure core application behavior and workspace preferences.",
} as const;

export const settingsSections = [
  {
    id: "account",
    label: "Account",
    icon: UserRound,
    description: "Manage your sign-in and view your profile.",
  },
  generalSection,
  {
    id: "appearance",
    label: "Appearance",
    icon: Palette,
    description: "Customize the look and feel of RowBeacon.",
  },
  {
    id: "connections",
    label: "Connections",
    icon: Database,
    description:
      "Configure default connection behavior and management options.",
  },
  {
    id: "sql-editor",
    label: "SQL Editor",
    icon: CodeXml,
    description: "Customize editing and query result preferences.",
  },
  {
    id: "data-explorer",
    label: "Data Explorer",
    icon: Table2,
    description: "Configure how database objects and data are displayed.",
  },
  {
    id: "query-history",
    label: "Query History",
    icon: History,
    description: "Configure how query execution history is stored and managed.",
  },
  {
    id: "saved-queries",
    label: "Saved Queries",
    icon: Bookmark,
    description: "Configure saved queries and query library options.",
  },
  {
    id: "import-export",
    label: "Import / Export",
    icon: ArrowDownUp,
    description: "Import and export your RowBeacon data.",
  },
  {
    id: "ai-providers",
    label: "AI Providers",
    icon: Sparkles,
    description: "Configure model access and review workspace AI usage.",
  },
  {
    id: "privacy-security",
    label: "Privacy & Security",
    icon: ShieldCheck,
    description: "Manage security, data handling, and privacy preferences.",
  },
  {
    id: "about",
    label: "About",
    icon: Info,
    description: "Information about RowBeacon.",
  },
] as const;

export function settingsHref(id: SettingsSection["id"]) {
  return id === "general" ? "#/settings" : `#/settings/${id}`;
}

export function getSettingsSection(hash: string) {
  const id = hash.slice("#/settings/".length);
  return (
    settingsSections.find((section) => section.id === id) ?? generalSection
  );
}

export type SettingsSection = (typeof settingsSections)[number];
export type SettingOption = string | { value: string; label: string };
export type SettingRow =
  | {
      key: string;
      label: string;
      description?: string;
      kind: "toggle";
      initial: boolean;
    }
  | {
      key: string;
      label: string;
      description?: string;
      kind: "select";
      initial: string;
      options: readonly SettingOption[];
    }
  | {
      key: string;
      label: string;
      description?: string;
      kind: "text";
      initial: string;
    };

export interface SettingGroup {
  title: string;
  rows: readonly SettingRow[];
}

function toggle(
  key: string,
  label: string,
  description: string,
  initial = true,
): SettingRow {
  return { key, label, description, kind: "toggle", initial };
}

function select(
  key: string,
  label: string,
  description: string,
  initial: string,
  options: readonly SettingOption[],
): SettingRow {
  return { key, label, description, kind: "select", initial, options };
}

const pageSizes = ["25", "50", "100", "250", "500"];
const rowLimits = ["1,000", "10,000", "50,000", "100,000"];
const nullValues = ["NULL", "null", "Empty cell"];

export const sectionGroups = {
  account: [],
  "ai-providers": [],
  general: [
    {
      title: "Application",
      rows: [
        select(
          "language",
          "Language",
          "Choose the application language.",
          "English",
          ["English"],
        ),
        select(
          "startup-page",
          "Startup behavior",
          "Choose what to open when RowBeacon starts.",
          "Workspace Overview",
          ["Workspace Overview", "Connections", "SQL Editor", "Data Explorer"],
        ),
        toggle(
          "restore-workspace",
          "Automatically restore workspace",
          "Reopen your last workspace, connections, and editor tabs on startup.",
        ),
      ],
    },
    {
      title: "Workspace",
      rows: [
        {
          key: "workspace-name",
          label: "Workspace name",
          description: "The name for this local workspace.",
          kind: "text",
          initial: "Default Workspace",
        },
        select(
          "default-environment",
          "Default environment",
          "The default environment for new connections.",
          "Development",
          ["Development", "Testing", "Staging", "Production", "Other"],
        ),
      ],
    },
    {
      title: "Updates",
      rows: [
        toggle(
          "automatic-updates",
          "Check for updates automatically",
          "Get notified when a new version of RowBeacon is available.",
        ),
      ],
    },
  ],
  connections: [
    {
      title: "Connection defaults",
      rows: [
        toggle(
          "connect-on-open",
          "Default connection",
          "Connect automatically when opening a saved connection.",
        ),
        toggle(
          "query-timeout",
          "Default query timeout",
          "Use a time limit for query execution.",
        ),
        toggle(
          "keep-connections-alive",
          "Keep connections alive",
          "Maintain idle connections for faster reuse.",
          false,
        ),
      ],
    },
    {
      title: "Result defaults",
      rows: [
        select(
          "connection-page-size",
          "Default rows per page",
          "Initial page size for query results.",
          "100",
          pageSizes,
        ),
        select(
          "connection-row-limit",
          "Maximum rows to fetch",
          "Upper limit for database results per request.",
          "100,000",
          rowLimits,
        ),
        select(
          "connection-null-display",
          "Show NULL as",
          "Choose how null values appear in results.",
          "NULL",
          nullValues,
        ),
      ],
    },
  ],
  "sql-editor": [
    {
      title: "Editor",
      rows: [
        toggle(
          "line-numbers",
          "Show line numbers",
          "Display the line number beside each statement.",
        ),
        toggle(
          "word-wrap",
          "Word wrap",
          "Wrap long lines to fit the editor.",
          false,
        ),
        select(
          "tab-size",
          "Tab size",
          "Number of spaces used for indentation.",
          "4",
          ["2", "4", "8"],
        ),
        toggle(
          "sql-autocomplete",
          "SQL autocomplete",
          "Suggest SQL keywords and database objects.",
        ),
      ],
    },
    {
      title: "Execution",
      rows: [
        toggle(
          "confirm-modifications",
          "Confirm data changes",
          "Ask before running queries that modify data.",
        ),
        toggle(
          "run-selection",
          "Run selected SQL",
          "Prefer the selected statement when running a query.",
        ),
      ],
    },
  ],
  "data-explorer": [
    {
      title: "Object explorer",
      rows: [
        toggle(
          "object-counts",
          "Show object counts",
          "Display row or object counts where available.",
        ),
        toggle(
          "group-objects",
          "Group objects by type",
          "Organize tables, views, and functions into groups.",
        ),
        toggle(
          "system-objects",
          "Show system objects",
          "Include system and internal database objects.",
          false,
        ),
      ],
    },
    {
      title: "Data grid",
      rows: [
        select(
          "explorer-page-size",
          "Default rows per page",
          "Number of rows per preview page.",
          "100",
          pageSizes,
        ),
        select(
          "explorer-row-limit",
          "Maximum rows to fetch",
          "Upper limit for data previews per request.",
          "100,000",
          rowLimits,
        ),
        select(
          "explorer-null-display",
          "Show NULL as",
          "Choose how null values appear in the grid.",
          "NULL",
          nullValues,
        ),
        toggle(
          "resize-columns",
          "Enable column resizing",
          "Adjust preview column widths.",
        ),
      ],
    },
  ],
  "query-history": [
    {
      title: "History settings",
      rows: [
        toggle(
          "save-query-history",
          "Save query history",
          "Keep a record of executed queries.",
        ),
        select(
          "history-limit",
          "Maximum history entries",
          "Limit the number of entries to keep.",
          "5,000",
          ["100", "500", "1,000", "5,000", "10,000"],
        ),
        select(
          "history-retention",
          "Retention period",
          "Automatically remove older history entries.",
          "90 days",
          ["7 days", "30 days", "90 days", "1 year"],
        ),
      ],
    },
    {
      title: "Privacy",
      rows: [
        toggle(
          "history-results",
          "Include row counts",
          "Store returned and affected row counts in history.",
        ),
      ],
    },
  ],
  "saved-queries": [
    {
      title: "Library",
      rows: [
        select(
          "query-location",
          "Default save location",
          "Choose where new queries are saved by default.",
          "My Queries",
          ["My Queries", "Workspace"],
        ),
        toggle(
          "query-tags",
          "Enable query tags",
          "Organize queries with custom tags.",
        ),
        toggle(
          "query-descriptions",
          "Show query descriptions",
          "Display descriptions in query lists and search.",
        ),
      ],
    },
  ],
  "privacy-security": [
    {
      title: "Security",
      rows: [
        toggle(
          "confirm-sensitive-actions",
          "Require confirmation for sensitive actions",
          "Ask before deleting connections or clearing history.",
        ),
        toggle(
          "sanitize-logs",
          "Sanitize query logs",
          "Remove sensitive information from diagnostic logs.",
        ),
        toggle(
          "read-only-mode",
          "Enable read-only mode by default",
          "Open new connections in read-only mode where supported.",
          false,
        ),
      ],
    },
    {
      title: "Data & Privacy",
      rows: [
        toggle(
          "usage-analytics",
          "Send usage analytics",
          "Share anonymous usage data to help improve RowBeacon.",
          false,
        ),
        toggle(
          "include-errors",
          "Include error details",
          "Send anonymized error information to help diagnose issues.",
          false,
        ),
      ],
    },
  ],
} satisfies Record<string, readonly SettingGroup[]>;
