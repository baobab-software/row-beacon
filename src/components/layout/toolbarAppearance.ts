export const toolbarMotion =
  "transition-[background-color,border-color,filter,transform] duration-150 motion-reduce:transition-none";

export const applePlatform = /Mac|iPhone|iPad/.test(navigator.platform);
export const searchShortcut = applePlatform ? "⌘ K" : "Ctrl K";
