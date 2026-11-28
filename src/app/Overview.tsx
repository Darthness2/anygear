import { Volume2, VolumeX } from "lucide-react";
import type { SidebarGroup } from "./Sidebar.tsx";
import { DeviceIcon } from "./icons.tsx";

/** Every device at a glance, grouped as in the sidebar. Audio tiles can mute in one click. */
export function Overview({
  groups,
  onOpen,
  onMute,
  muted,
}: {
  groups: SidebarGroup[];
  onOpen: (key: string) => void;
  onMute: (key: string) => void;
  muted: (key: string) => boolean | null;
}) {
  const shown = groups.filter((g) => g.items.length > 0);
  // Tiles arrive one after another, quickly, across all groups.
  let order = 0;
  return (
    <div className="overview">
      <header className="page-head">
        <h1>All devices</h1>
        <p className="page-sub">Pick a device to change its settings. Everything AnyGear can see is here.</p>
      </header>
      {shown.length === 0 && <p className="quiet">No devices match your search.</p>}
      {shown.map((g) => (
        <section key={g.id} className="tile-group" aria-label={g.title}>
          <h2>{g.title}</h2>
          <div className="tiles">
            {g.items.map((it) => {
              const isMuted = muted(it.key);
              return (
                <div
                  key={it.key}
                  className="tile"
                  data-quiet={it.quiet || undefined}
                  data-fresh={it.fresh || undefined}
                  style={{ "--i": order++ } as React.CSSProperties}
                >
                  <button type="button" className="tile-main" onClick={() => onOpen(it.key)}>
                    <span className="tile-icon" data-sleeping={it.sleeping || undefined} data-live={it.live || undefined}>
                      <DeviceIcon kind={it.icon} size={20} />
                    </span>
                    <span className="tile-text">
                      <span className="tile-name">{it.name}</span>
                      <span className="tile-sub">{it.sub}</span>
                    </span>
                    {it.meta && <span className="mono tile-meta">{it.meta}</span>}
                  </button>
                  {isMuted !== null && (
                    <button
                      type="button"
                      className="tile-action"
                      aria-pressed={isMuted}
                      aria-label={isMuted ? `Unmute ${it.name}` : `Mute ${it.name}`}
                      title={isMuted ? "Unmute" : "Mute"}
                      onClick={() => onMute(it.key)}
                    >
                      <span key={String(isMuted)} className="icon-pop">
                        {isMuted ? <VolumeX size={16} /> : <Volume2 size={16} />}
                      </span>
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
}
