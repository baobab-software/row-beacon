import { Check, ChevronDown, type LucideIcon } from "lucide-react";
import {
  Children,
  isValidElement,
  useEffect,
  useId,
  useRef,
  useState,
  type ComponentProps,
  type KeyboardEvent,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import { fieldControl } from "./WorkspaceButtons";

type Props = Pick<
  ComponentProps<"select">,
  | "id"
  | "name"
  | "value"
  | "defaultValue"
  | "disabled"
  | "onChange"
  | "children"
  | "aria-label"
  | "aria-labelledby"
  | "aria-describedby"
> & {
  className?: string;
  triggerClassName?: string;
  triggerRef?: Ref<HTMLButtonElement>;
  icon?: LucideIcon;
};

const menuHeight = 256;

export function WorkspaceSelect({
  id,
  name,
  value,
  defaultValue,
  disabled,
  onChange,
  children,
  className = "",
  triggerClassName = "",
  triggerRef,
  icon: Icon,
  ...accessibility
}: Props) {
  const listId = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const native = useRef<HTMLSelectElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const typeahead = useRef({ text: "", time: 0 });
  const [localValue, setLocalValue] = useState(defaultValue);
  const [focused, setFocused] = useState(-1);
  const [position, setPosition] = useState<{
    left: number;
    width: number;
    top?: number;
    bottom?: number;
    maxHeight: number;
  }>();
  const options = Children.toArray(children).flatMap((child) => {
    if (
      !isValidElement<ComponentProps<"option">>(child) ||
      child.type !== "option"
    )
      return [];
    const label = child.props.label ?? child.props.children;
    return [
      {
        value: String(child.props.value ?? label),
        label,
        disabled: child.props.disabled,
      },
    ];
  });
  const enabled = options.flatMap((option, index) =>
    option.disabled ? [] : [index],
  );
  const selected = options.findIndex(
    (option) => option.value === String(value ?? localValue),
  );
  const current = selected < 0 ? (enabled[0] ?? 0) : selected;
  const open = !!position && !disabled && !!enabled.length;

  function place() {
    const box = trigger.current?.getBoundingClientRect();
    if (!box) return;
    const below = window.innerHeight - box.bottom - 10;
    const above = box.top - 10;
    const desired = Math.min(menuHeight, options.length * 34 + 10);
    const upward = below < desired && above > below;
    setPosition({
      left: Math.max(8, box.left),
      width: Math.max(
        0,
        Math.min(box.width, window.innerWidth - Math.max(8, box.left) - 8),
      ),
      ...(upward
        ? { bottom: window.innerHeight - box.top + 5 }
        : { top: box.bottom + 5 }),
      maxHeight: Math.max(0, Math.min(menuHeight, upward ? above : below)),
    });
  }

  function close() {
    typeahead.current.text = "";
    setPosition(undefined);
  }

  function show(index = current) {
    if (disabled || !enabled.length) return;
    setFocused(options[index]?.disabled ? enabled[0] : index);
    place();
  }

  function choose(index: number) {
    const option = options[index];
    if (!native.current || !option || option.disabled) return;
    if (native.current.value !== option.value) {
      native.current.value = option.value;
      native.current.dispatchEvent(new Event("change", { bubbles: true }));
    }
    close();
  }

  function onKeyDown(event: KeyboardEvent<HTMLButtonElement>) {
    const key = event.key;
    if (key === "Escape" && open) {
      event.preventDefault();
      event.stopPropagation();
      close();
    } else if (key === "Enter" || key === " ") {
      event.preventDefault();
      if (open) choose(focused);
      else show();
    } else if (["ArrowDown", "ArrowUp", "Home", "End"].includes(key)) {
      event.preventDefault();
      const last = enabled.length - 1;
      const index = enabled.indexOf(focused);
      const next =
        key === "Home"
          ? enabled[0]
          : key === "End"
            ? enabled[last]
            : enabled[
                Math.max(
                  0,
                  Math.min(last, index + (key === "ArrowDown" ? 1 : -1)),
                )
              ];
      if (open) setFocused(next);
      else show(key === "Home" || key === "End" ? next : current);
    } else if (
      key.length === 1 &&
      !event.ctrlKey &&
      !event.metaKey &&
      !event.altKey
    ) {
      event.preventDefault();
      const now = Date.now();
      const previous = typeahead.current;
      const text =
        (now - previous.time < 650 ? previous.text : "") +
        key.toLocaleLowerCase();
      typeahead.current = { text, time: now };
      const match = enabled.find((index) =>
        String(options[index].label)
          .trim()
          .toLocaleLowerCase()
          .startsWith(text),
      );
      if (match !== undefined) {
        if (open) setFocused(match);
        else show(match);
      }
    }
  }

  useEffect(() => {
    if (!open) return;
    function dismiss(event: PointerEvent) {
      if (
        event.target instanceof Node &&
        !trigger.current?.contains(event.target) &&
        !list.current?.contains(event.target)
      ) {
        setPosition(undefined);
        typeahead.current.text = "";
      }
    }
    function onScroll(event: Event) {
      if (event.target !== list.current) setPosition(undefined);
    }
    const onResize = () => setPosition(undefined);
    document.addEventListener("pointerdown", dismiss, true);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      document.removeEventListener("pointerdown", dismiss, true);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open]);

  useEffect(() => {
    const menu = list.current;
    const option = menu?.querySelector<HTMLElement>(
      `[data-index="${focused}"]`,
    );
    if (!menu || !option) return;
    const top = option.offsetTop;
    const bottom = top + option.offsetHeight;
    if (top < menu.scrollTop) menu.scrollTop = top;
    else if (bottom > menu.scrollTop + menu.clientHeight)
      menu.scrollTop = bottom - menu.clientHeight;
  }, [focused, open]);

  useEffect(() => {
    const element = native.current;
    const form = element?.form;
    const reset = () => queueMicrotask(() => setLocalValue(element?.value));
    form?.addEventListener("reset", reset);
    return () => form?.removeEventListener("reset", reset);
  }, []);

  const portal =
    open && trigger.current
      ? (trigger.current.closest("dialog") ??
        trigger.current.closest("[data-workspace-theme]") ??
        document.body)
      : null;

  return (
    <span className={`relative inline-grid min-w-0 ${className}`}>
      <button
        {...accessibility}
        id={id}
        ref={(element) => {
          trigger.current = element;
          if (typeof triggerRef === "function") return triggerRef(element);
          if (triggerRef) triggerRef.current = element;
        }}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        aria-activedescendant={
          open && options[focused] ? `${listId}-${focused}` : undefined
        }
        disabled={disabled || !enabled.length}
        onClick={() => (open ? close() : show())}
        onBlur={close}
        onKeyDown={onKeyDown}
        className={`${fieldControl} flex w-full items-center gap-2 text-left hover:border-workspace-emerald/40 disabled:cursor-default aria-expanded:border-workspace-emerald/70 ${triggerClassName}`}
      >
        {Icon && (
          <Icon
            size={15}
            aria-hidden="true"
            className="shrink-0 text-workspace-secondary"
          />
        )}
        <span className="min-w-0 flex-1 truncate">
          {options[current]?.label}
        </span>
        <ChevronDown
          size={14}
          aria-hidden="true"
          className={`shrink-0 text-workspace-secondary ${open ? "rotate-180" : ""}`}
        />
      </button>
      <select
        hidden
        aria-hidden="true"
        tabIndex={-1}
        ref={native}
        name={name}
        value={value}
        defaultValue={defaultValue}
        disabled={disabled}
        onChange={(event) => {
          setLocalValue(event.target.value);
          onChange?.(event);
        }}
      >
        {children}
      </select>
      {portal &&
        createPortal(
          <div
            id={listId}
            ref={list}
            role="listbox"
            aria-label={
              accessibility["aria-label"] ??
              (accessibility["aria-labelledby"] ? undefined : "Options")
            }
            aria-labelledby={accessibility["aria-labelledby"]}
            style={position}
            className="fixed z-100 overflow-y-auto overscroll-contain rounded-[10px] border border-workspace-border bg-workspace-elevated p-1 text-[13px] text-workspace-text shadow-lg"
          >
            {options.map((option, index) => (
              <div
                key={index}
                id={`${listId}-${index}`}
                data-index={index}
                role="option"
                aria-selected={index === current}
                aria-disabled={option.disabled || undefined}
                onMouseDown={(event) => event.preventDefault()}
                onMouseMove={() => {
                  if (!option.disabled) setFocused(index);
                }}
                onClick={() => choose(index)}
                className={`flex min-h-8 select-none items-center gap-2 rounded-md px-2.5 py-1.5 ${option.disabled ? "cursor-default text-workspace-muted" : "cursor-pointer"} ${index === focused && !option.disabled ? "bg-workspace-emerald/12" : ""} ${index === current && !option.disabled ? "font-medium text-workspace-emerald" : ""}`}
              >
                <span className="min-w-0 flex-1 break-words">
                  {option.label}
                </span>
                {index === current && !option.disabled && (
                  <Check size={14} aria-hidden="true" className="shrink-0" />
                )}
              </div>
            ))}
          </div>,
          portal,
        )}
    </span>
  );
}
