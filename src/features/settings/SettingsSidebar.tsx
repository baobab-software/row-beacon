import { useEffect, useRef } from "react";
import { controlFocus } from "../../components/ui/WorkspaceButtons";
import {
  settingsHref,
  settingsSections,
  type SettingsSection,
} from "./settingsModel";

export function SettingsSidebar({ active }: { active: SettingsSection["id"] }) {
  const navigation = useRef<HTMLElement>(null);
  const selected = useRef<HTMLAnchorElement>(null);
  useEffect(() => {
    const container = navigation.current;
    const link = selected.current;
    if (container && link && container.scrollWidth > container.clientWidth) {
      const bounds = container.getBoundingClientRect();
      const item = link.getBoundingClientRect();
      if (item.left < bounds.left)
        container.scrollLeft += item.left - bounds.left - 8;
      if (item.right > bounds.right)
        container.scrollLeft += item.right - bounds.right + 8;
    }
  }, [active]);

  return (
    <nav
      ref={navigation}
      aria-label="Settings navigation"
      className="min-w-0 overflow-x-auto rounded-2xl border border-workspace-border bg-workspace-card/65 p-2 @min-[42rem]:p-3 @min-[64rem]:p-3.5"
    >
      <ul className="flex gap-1 @min-[42rem]:grid @min-[64rem]:gap-1.5">
        {settingsSections.map(({ id, label, icon: Icon }) => (
          <li key={id} className="shrink-0">
            <a
              ref={id === active ? selected : undefined}
              href={settingsHref(id)}
              title={label}
              aria-current={id === active ? "page" : undefined}
              className={`flex min-h-9 items-center gap-2 rounded-[10px] px-2.5 text-[13px] whitespace-nowrap focus-visible:outline-offset-[-2px] @min-[64rem]:min-h-[42px] @min-[64rem]:gap-3.5 @min-[64rem]:px-3.5 @min-[64rem]:text-[15px] ${id === active ? "bg-workspace-accent font-semibold text-workspace-on-accent" : "hover:bg-workspace-elevated"} ${controlFocus}`}
            >
              <Icon
                size={17}
                strokeWidth={1.8}
                className="shrink-0 @min-[64rem]:size-5"
                aria-hidden="true"
              />
              {label}
            </a>
          </li>
        ))}
      </ul>
    </nav>
  );
}
