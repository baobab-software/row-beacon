import { useEffect, useRef, type ComponentProps, type ReactNode } from "react";
import { ChevronDown, X, type LucideIcon } from "lucide-react";
import { controlFocus, IconButton } from "./WorkspaceButtons";

export const fieldControl = `h-9 min-w-0 rounded-[9px] border border-workspace-border bg-workspace-panel px-2.5 text-[13px] text-workspace-text placeholder:text-workspace-muted disabled:opacity-55 ${controlFocus}`;
export const primaryButton = `inline-flex min-h-9 cursor-pointer items-center justify-center gap-2 rounded-[10px] bg-workspace-accent px-3.5 text-[13px] font-semibold text-workspace-on-accent hover:brightness-105 disabled:cursor-not-allowed disabled:opacity-45 ${controlFocus}`;
export const workspacePanel =
  "min-w-0 rounded-xl border border-workspace-border bg-workspace-card";

export function Field({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <label className="grid min-w-0 gap-1.5 text-xs text-workspace-secondary">
      <span>{label}</span>
      {children}
    </label>
  );
}

export function WorkspaceSelect({
  className,
  ...props
}: ComponentProps<"select">) {
  return (
    <span className={`relative inline-grid min-w-0 ${className ?? ""}`}>
      <select
        {...props}
        className={`w-full appearance-none pr-8 ${fieldControl}`}
      />
      <ChevronDown
        size={14}
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 right-2.5 -translate-y-1/2 text-workspace-secondary"
      />
    </span>
  );
}

export function Feedback({
  message,
  error = false,
}: {
  message: string;
  error?: boolean;
}) {
  return (
    <p
      role={error ? "alert" : "status"}
      className={`rounded-lg border px-3 py-2 text-xs ${error ? "border-workspace-destructive/40 bg-workspace-destructive/10 text-workspace-text" : "border-workspace-border bg-workspace-elevated text-workspace-secondary"}`}
    >
      {message}
    </p>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  description,
  children,
  spacious = false,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  children?: ReactNode;
  spacious?: boolean;
}) {
  return (
    <div
      className={`grid min-w-0 place-items-center px-4 text-center ${spacious ? "min-h-[min(28rem,55dvh)] py-10" : "min-h-56 py-6"}`}
    >
      <div>
        <span
          className={`mx-auto grid place-items-center rounded-2xl border border-workspace-emerald/20 bg-workspace-emerald/10 text-workspace-emerald ${spacious ? "size-[76px]" : "size-14"}`}
        >
          <Icon
            size={spacious ? 39 : 26}
            strokeWidth={1.6}
            aria-hidden="true"
          />
        </span>
        <h2
          className={`mt-4 font-semibold tracking-[-0.03em] ${spacious ? "text-[24px]" : "text-lg"}`}
        >
          {title}
        </h2>
        <p className="mt-1.5 text-[13px] text-workspace-secondary">
          {description}
        </p>
        {children && (
          <div className="mt-4 flex flex-wrap justify-center gap-2.5">
            {children}
          </div>
        )}
      </div>
    </div>
  );
}

export function WorkspaceDialog({
  title,
  description,
  close,
  busy = false,
  children,
}: {
  title: string;
  description?: string;
  close: () => void;
  busy?: boolean;
  children: ReactNode;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (!dialog.current?.open) dialog.current?.showModal();
  }, []);
  return (
    <dialog
      ref={dialog}
      data-tauri-drag-region="false"
      aria-label={title}
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) close();
      }}
      className="fixed inset-0 m-auto max-h-[calc(100dvh_-_1.5rem)] w-[calc(100%_-_1.5rem)] max-w-[37rem] overflow-y-auto rounded-2xl border border-workspace-border bg-workspace-panel text-workspace-text shadow-2xl backdrop:bg-black/60"
    >
      <div className="flex items-start justify-between gap-3 border-b border-workspace-border px-5 py-4">
        <div>
          <h2 className="text-lg font-semibold">{title}</h2>
          {description && (
            <p className="mt-1 text-xs text-workspace-secondary">
              {description}
            </p>
          )}
        </div>
        <IconButton
          icon={X}
          label="Close dialog"
          unavailable={busy}
          onClick={busy ? undefined : close}
        />
      </div>
      {children}
    </dialog>
  );
}
