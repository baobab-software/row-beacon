import { getCurrentWindow } from "@tauri-apps/api/window";

export function minimizeCurrentWindow() {
  return getCurrentWindow().minimize();
}

export function toggleCurrentWindowMaximize() {
  return getCurrentWindow().toggleMaximize();
}

export function closeCurrentWindow() {
  return getCurrentWindow().close();
}

export function startCurrentWindowDragging() {
  return getCurrentWindow().startDragging();
}

export function isCurrentWindowMaximized() {
  return getCurrentWindow().isMaximized();
}

export function onCurrentWindowResized(onResize: () => void) {
  return getCurrentWindow().onResized(onResize);
}
