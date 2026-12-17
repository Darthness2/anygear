import { Bug, ChevronRight, LayoutGrid, Settings, Zap } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import type { Art } from "./DeviceArt.tsx";
import type { GroupId, IconKind } from "./groups.ts";
import { DeviceIcon } from "./icons.tsx";

export interface SidebarItem {
  key: string;
  name: string;
  sub: string;
  icon: IconKind;
  /** A short live value on the right: battery, volume. */
  meta?: string;
  tags?: string[];
  /** Dimmed: no settings AnyGear can change yet. */
  quiet?: boolean;
  sleeping?: boolean;
  /** Sound is passing through it right now. */
  live?: boolean;
  /** Plugged in a moment ago: highlighted briefly so people see what appeared. */
  fresh?: boolean;
  /** Its picture on the home screen. */
  art?: Art;
}

export interface SidebarGroup {
  id: GroupId;
  title: string;
  items: SidebarItem[];
}

/**
 * One highlight that slides to the selected device. It glides when the selection changes and
 * follows at once when the list itself moves (a group opening or closing above it).
 */
function useSelectionMark(selected: string) {
  const listRef = useRef<HTMLDivElement>(null);
  const innerRef = useRef<HTMLDivElement>(null);
  const markRef = useRef<HTMLDivElement>(null);
  const last = useRef<string | null>(null);

  const place = useCallback((animate: boolean) => {
    const list = listRef.current;
    const mark = markRef.current;
    if (!list || !mark) return;
    const item = list.querySelector<HTMLElement>('.device-item[aria-current="true"]');
    const shown = mark.hasAttribute("data-shown");
    if (!item || !item.closest(".group")?.hasAttribute("data-open")) {
      mark.removeAttribute("data-shown");
      return;
    }
    const transform = `translateY(${item.offsetTop}px)`;
    const height = `${item.offsetHeight}px`;
    if (shown && mark.style.transform === transform && mark.style.height === height) return;
    // Appearing, or keeping up with the list: jump there instead of sliding.
    const still = !animate || !shown;
    if (still) mark.setAttribute("data-still", "");
    mark.style.transform = transform;
    mark.style.height = height;
    mark.setAttribute("data-shown", "");
    if (still) {
      void getComputedStyle(mark).transform;
      mark.removeAttribute("data-still");
    }
  }, []);

  useLayoutEffect(() => {
    const changed = last.current !== selected;
    last.current = selected;
    place(changed);
  });

  useEffect(() => {
    const inner = innerRef.current;
    if (!inner) return;
    const observer = new ResizeObserver(() => place(false));
    observer.observe(inner);
    return () => observer.disconnect();
  }, [place]);

  return { listRef, innerRef, markRef };
}

export function Sidebar({
  groups,
  selected,
  onSelect,
  collapsed,
  onToggle,
  searching,
  footer,
  extra,
  onReport,
  macros,
}: {
  groups: SidebarGroup[];
  selected: string;
  onSelect: (key: string) => void;
  collapsed: string[];
  onToggle: (id: GroupId) => void;
  searching: boolean;
  footer: React.ReactNode;
  /** Shown above Settings: the hidden-devices switch. */
  extra?: React.ReactNode;
  /** Opens a bug report, with the device that's open if there is one. */
  onReport: () => void;
  /** Shows the Macros page (desktop app only). */
  macros?: boolean;
}) {
  const { listRef, innerRef, markRef } = useSelectionMark(selected);
  const nav = (key: string, label: string, icon: React.ReactNode) => (
    <button type="button" className="nav-item" aria-current={selected === key ? "page" : undefined} onClick={() => onSelect(key)}>
      {icon}
      <span>{label}</span>
    </button>
  );
  const empty = searching && groups.every((g) => g.items.length === 0);

  // Up and Down walk the list (the selection follows, as in most sidebars); Left and Right close
  // and open a group; Home and End jump to the ends.
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const target = document.activeElement as HTMLElement | null;
    if (!target) return;
    if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && target.dataset.group) {
      const isOpen = target.getAttribute("aria-expanded") === "true";
      if (isOpen === (e.key === "ArrowLeft")) onToggle(target.dataset.group as GroupId);
      e.preventDefault();
      return;
    }
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    const all = [...e.currentTarget.querySelectorAll<HTMLElement>(".group-head, .group[data-open] .device-item")];
    const at = all.indexOf(target);
    if (at === -1) return;
    e.preventDefault();
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : Math.min(all.length - 1, Math.max(0, at + (e.key === "ArrowDown" ? 1 : -1)));
    all[next].focus();
    if (all[next].dataset.key) onSelect(all[next].dataset.key);
  };

  return (
    <aside className="sidebar">
      <nav className="sidebar-nav" aria-label="Pages">
        {nav("overview", "All devices", <LayoutGrid size={16} strokeWidth={1.6} aria-hidden="true" />)}
      </nav>

      <div className="device-list" ref={listRef} onKeyDown={onKeyDown}>
        <div className="selection-mark" ref={markRef} aria-hidden="true" />
        <div ref={innerRef}>
          {empty && <p className="sidebar-empty">No devices match your search.</p>}
          {groups
            .filter((g) => g.items.length > 0)
            .map((g) => {
              // While searching, every group with a match is open.
              const open = searching || !collapsed.includes(g.id);
              return (
                <section key={g.id} className="group" data-open={open || undefined}>
                  <button
                    type="button"
                    className="group-head"
                    aria-expanded={open}
                    data-group={g.id}
                    onClick={() => onToggle(g.id)}
                  >
                    <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
                    <span>{g.title}</span>
                    <span className="mono count">{g.items.length}</span>
                  </button>
                  {/* Always rendered, so closing can animate; inert keeps closed items out of reach. */}
                  <div className="group-body" inert={!open}>
                    <div className="group-items">
                      {g.items.map((it) => (
                        <button
                          key={it.key}
                          type="button"
                          className="device-item"
                          data-key={it.key}
                          data-quiet={it.quiet || undefined}
                          data-fresh={it.fresh || undefined}
                          aria-current={it.key === selected ? "true" : undefined}
                          onClick={() => onSelect(it.key)}
                        >
                          <span className="device-icon" data-sleeping={it.sleeping || undefined} data-live={it.live || undefined}>
                            <DeviceIcon kind={it.icon} size={16} />
                          </span>
                          <span className="device-item-text">
                            <span className="device-item-name">
                              {it.name}
                              {it.tags?.map((t) => (
                                <span key={t} className="default-mark">
                                  {t}
                                </span>
                              ))}
                            </span>
                            <span className="device-item-kind">{it.sub}</span>
                          </span>
                          {it.meta && <span className="mono device-item-meta">{it.meta}</span>}
                        </button>
                      ))}
                    </div>
                  </div>
                </section>
              );
            })}
        </div>
      </div>

      <div className="sidebar-foot">
        {extra}
        {macros && nav("macros", "Macros", <Zap size={16} strokeWidth={1.6} aria-hidden="true" />)}
        {nav("settings", "Settings", <Settings size={16} strokeWidth={1.6} aria-hidden="true" />)}
        <button type="button" className="nav-item" onClick={onReport} title="Opens a short form on GitHub, with the app version and the open device filled in">
          <Bug size={16} strokeWidth={1.6} aria-hidden="true" />
          <span>Report a bug</span>
        </button>
        {footer}
      </div>
    </aside>
  );
}
