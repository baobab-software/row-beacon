import type { LucideIcon } from "lucide-react";
import { controlFocus } from "../../ui/WorkspaceButtons";
import { toolbarMotion } from "../toolbarAppearance";

const colors = {
  close: "bg-toolbar-close",
  minimize: "bg-toolbar-minimize",
  maximize: "bg-toolbar-maximize",
};

export function WindowControlButton({
  icon: Icon,
  label,
  onClick,
  disabled,
  kind,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
  disabled: boolean;
  kind: keyof typeof colors;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={disabled ? "Available in RowBeacon Desktop" : label}
      disabled={disabled}
      onClick={onClick}
      className={`grid size-5 shrink-0 cursor-pointer place-items-center rounded-full outline-offset-0 hover:brightness-110 active:brightness-90 disabled:cursor-default ${toolbarMotion} ${controlFocus}`}
    >
      <span
        className={`grid size-3.5 place-items-center rounded-full text-[#14210e] ring-1 ring-black/15 ${colors[kind]}`}
      >
        <Icon
          size={10}
          strokeWidth={2.3}
          aria-hidden="true"
          className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 [button:disabled_&]:opacity-0"
        />
      </span>
    </button>
  );
}
