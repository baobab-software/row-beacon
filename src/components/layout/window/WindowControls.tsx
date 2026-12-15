import { Copy, Minus, Square, X } from "lucide-react";
import type { useWindowControls } from "../../../hooks/useWindowControls";
import { WindowControlButton } from "./WindowControlButton";

export function WindowControls({
  available,
  maximized,
  minimize,
  toggleMaximize,
  close,
}: ReturnType<typeof useWindowControls>) {
  return (
    <div
      role="group"
      aria-label="Window controls"
      data-tauri-drag-region="false"
      className="group flex shrink-0 items-center"
    >
      <WindowControlButton
        icon={X}
        kind="close"
        label="Close window"
        onClick={close}
        disabled={!available}
      />
      <WindowControlButton
        icon={Minus}
        kind="minimize"
        label="Minimize window"
        onClick={minimize}
        disabled={!available}
      />
      <WindowControlButton
        icon={maximized ? Copy : Square}
        kind="maximize"
        label={maximized ? "Restore window" : "Maximize window"}
        onClick={toggleMaximize}
        disabled={!available}
      />
    </div>
  );
}
