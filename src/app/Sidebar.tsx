import { ChevronRight, LayoutGrid, Settings } from "lucide-react";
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
}

export interface SidebarGroup {
  id: GroupId;
  title: string;
  items: SidebarItem[];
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
}) {
  const nav = (key: string, label: string, icon: React.ReactNode) => (
    <button type="button" className="nav-item" aria-current={selected === key ? "page" : undefined} onClick={() => onSelect(key)}>
      {icon}
      <span>{label}</span>
    </button>
  );
  const empty = searching && groups.every((g) => g.items.length === 0);

  return (
    <aside className="sidebar">
      <nav className="sidebar-nav" aria-label="Pages">
        {nav("overview", "All devices", <LayoutGrid size={16} strokeWidth={1.6} aria-hidden="true" />)}
      </nav>

      <div className="device-list">
        {empty && <p className="sidebar-empty">No devices match your search.</p>}
        {groups
          .filter((g) => g.items.length > 0)
          .map((g) => {
            // While searching, every group with a match is open.
            const open = searching || !collapsed.includes(g.id);
            return (
              <section key={g.id} className="group" data-open={open || undefined}>
                <button type="button" className="group-head" aria-expanded={open} onClick={() => onToggle(g.id)}>
                  <ChevronRight size={13} strokeWidth={2} aria-hidden="true" />
                  <span>{g.title}</span>
                  <span className="mono count">{g.items.length}</span>
                </button>
                {open && (
                  <div className="group-items">
                    {g.items.map((it) => (
                      <button
                        key={it.key}
                        type="button"
                        className="device-item"
                        data-quiet={it.quiet || undefined}
                        aria-current={it.key === selected ? "true" : undefined}
                        onClick={() => onSelect(it.key)}
                      >
                        <span className="device-icon" data-sleeping={it.sleeping || undefined}>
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
                )}
              </section>
            );
          })}
      </div>

      <div className="sidebar-foot">
        {extra}
        {nav("settings", "Settings", <Settings size={16} strokeWidth={1.6} aria-hidden="true" />)}
        {footer}
      </div>
    </aside>
  );
}
