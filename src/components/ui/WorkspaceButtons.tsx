import { Plus, type LucideIcon } from "lucide-react";
import { useDatabaseWorkspace } from "../../features/database/context";

export const controlFocus =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-workspace-emerald";
export const fieldControl = `h-9 min-w-0 rounded-[9px] border border-workspace-border bg-workspace-panel px-2.5 text-[13px] text-workspace-text placeholder:text-workspace-muted disabled:opacity-55 ${controlFocus}`;
export const secondaryButton = `inline-flex min-h-8 items-center justify-center gap-1.5 rounded-[9px] border border-workspace-border px-3 text-xs font-semibold hover:bg-workspace-elevated ${controlFocus}`;

interface IconButtonProps {
  icon: LucideIcon;
  label: string;
  onClick?: () => void;
  unavailable?: boolean;
}

export function IconButton({
  icon: Icon,
  label,
  onClick,
  unavailable,
}: IconButtonProps) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-disabled={unavailable || undefined}
      onClick={onClick}
      className={`grid size-9 shrink-0 place-items-center rounded-[10px] border border-workspace-border text-workspace-text ${unavailable ? "cursor-not-allowed text-workspace-secondary" : "cursor-pointer hover:bg-workspace-elevated"} ${controlFocus}`}
    >
      <Icon size={15} aria-hidden="true" />
    </button>
  );
}

export function NewConnectionButton({
  toolbar = false,
}: {
  toolbar?: boolean;
}) {
  const { showWizard } = useDatabaseWorkspace();
  return (
    <button
      type="button"
      title="New Connection"
      onClick={() => showWizard({ mode: "new" })}
      className={`inline-flex shrink-0 cursor-pointer items-center justify-center gap-1.5 whitespace-nowrap px-3 text-xs font-semibold text-workspace-on-accent hover:brightness-105 ${toolbar ? "h-8 rounded-full bg-linear-to-r from-toolbar-green to-toolbar-green-end transition-[filter] duration-150 active:brightness-90 motion-reduce:transition-none max-[899px]:size-8 max-[899px]:px-0 min-[900px]:h-9 lg:px-4" : "h-9 rounded-[10px] bg-workspace-accent"} ${controlFocus}`}
    >
      <Plus size={15} aria-hidden="true" />
      <span className={toolbar ? "max-[899px]:sr-only" : undefined}>
        New Connection
      </span>
    </button>
  );
}
