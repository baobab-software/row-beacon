import {
  ChevronRight,
  CodeXml,
  Link,
  Plus,
  Table2,
  type LucideIcon,
} from "lucide-react";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import { useDatabaseWorkspace } from "../database/context";
import { workspaceHref, type WorkspacePath } from "../workspace/navigation";

type QuickAction = {
  title: string;
  description: string;
  icon: LucideIcon;
  primary?: boolean;
} & ({ href: WorkspacePath } | { wizard: "new" | "import" });

const actions: QuickAction[] = [
  {
    title: "New Connection",
    description: "Connect to a new database",
    icon: Plus,
    primary: true,
    wizard: "new",
  },
  {
    title: "Import from URL",
    description: "Add a connection using a database URL",
    icon: Link,
    wizard: "import",
  },
  {
    title: "Open SQL Editor",
    description: "Write and run SQL queries",
    icon: CodeXml,
    href: "/sql-editor",
  },
  {
    title: "Explore Data",
    description: "Browse tables and view data",
    icon: Table2,
    href: "/data-explorer",
  },
];

function ActionRow({ action }: { action: QuickAction }) {
  const { showWizard } = useDatabaseWorkspace();
  const Icon = action.icon;
  const className = `flex min-h-[59px] w-full items-center gap-3 rounded-[10px] border px-3 py-2 text-left @min-[48rem]:gap-4 ${action.primary ? "border-workspace-emerald/55 bg-workspace-emerald/10" : "border-workspace-border bg-workspace-panel/50"} ${controlFocus}`;
  const content = (
    <>
      <Icon
        size={22}
        strokeWidth={1.8}
        className="size-8 shrink-0 p-1.5 text-workspace-emerald @min-[48rem]:size-9"
        aria-hidden="true"
      />
      <span className="min-w-0 flex-1">
        <span className="block text-[13px] font-semibold">{action.title}</span>
        <span className="mt-0.5 block text-[11px] leading-snug text-workspace-secondary">
          {action.description}
        </span>
      </span>
      <ChevronRight
        size={15}
        className="shrink-0 text-workspace-secondary @min-[48rem]:-ml-2.5"
        aria-hidden="true"
      />
    </>
  );

  return "href" in action ? (
    <a
      href={workspaceHref(action.href)}
      className={`${className} hover:border-workspace-emerald/35 hover:bg-workspace-elevated`}
    >
      {content}
    </a>
  ) : (
    <button
      type="button"
      onClick={() => showWizard({ mode: action.wizard })}
      className={`${className} cursor-pointer hover:border-workspace-emerald/55 hover:bg-workspace-elevated`}
    >
      {content}
    </button>
  );
}

export function QuickActions() {
  return (
    <section
      aria-labelledby="quick-actions"
      className="min-w-0 rounded-xl border border-workspace-border bg-workspace-card p-3.5 @min-[36rem]:p-[18px] @min-[48rem]:pb-8"
    >
      <h2
        id="quick-actions"
        className="text-lg leading-snug font-semibold tracking-[-0.025em]"
      >
        Quick actions
      </h2>
      <p className="mt-1 text-[13px] text-workspace-secondary">
        Common tasks to get you started.
      </p>
      <ul className="mt-[18px] space-y-2.5">
        {actions.map((action) => (
          <li key={action.title}>
            <ActionRow action={action} />
          </li>
        ))}
      </ul>
    </section>
  );
}
