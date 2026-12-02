import { ArrowUpRight, Volume2, VolumeX } from "lucide-react";
import { DeviceArt } from "./DeviceArt.tsx";
import type { SidebarGroup, SidebarItem } from "./Sidebar.tsx";
import { DeviceIcon } from "./icons.tsx";

/** One big device: its picture, name and state. The whole card opens the device. */
function GearCard({ it, order, onOpen }: { it: SidebarItem; order: number; onOpen: (key: string) => void }) {
  return (
    <button
      type="button"
      className="gear-card"
      data-fresh={it.fresh || undefined}
      data-sleeping={it.sleeping || undefined}
      style={{ "--i": order } as React.CSSProperties}
      onClick={() => onOpen(it.key)}
    >
      <span className="gear-art">{it.art ? <DeviceArt art={it.art} /> : <DeviceIcon kind={it.icon} size={64} />}</span>
      <span className="gear-foot">
        <span className="gear-text">
          <span className="gear-name">{it.name}</span>
          <span className="gear-sub">{it.sub}</span>
        </span>
        <span className="gear-side">
          {it.meta && <span className="mono gear-meta">{it.meta}</span>}
          <span className="gear-open" aria-hidden="true">
            <ArrowUpRight size={16} />
          </span>
        </span>
      </span>
    </button>
  );
}

/**
 * The home screen: your configurable gear as large cards with pictures, then sound devices and
 * everything else as compact tiles. Audio tiles mute in one click.
 */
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
  const all = groups.flatMap((g) => g.items.map((it) => ({ it, group: g.id })));
  const gear = all.filter(({ it, group }) => (group === "input" || group === "racing") && !it.quiet).map(({ it }) => it);
  const tileGroups = groups
    .map((g) => ({ ...g, items: g.items.filter((it) => !gear.includes(it)) }))
    .filter((g) => g.items.length > 0);
  let order = 0;

  const tiles = (items: SidebarItem[]) =>
    items.map((it) => {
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
    });

  const count = all.length;
  return (
    <div className="overview home">
      <header className="page-head">
        <h1>Your gear</h1>
        <p className="page-sub">
          {count === 0 ? "No devices match your search." : `${count} ${count === 1 ? "device" : "devices"}. Pick one to set it up.`}
        </p>
      </header>

      {gear.length > 0 && (
        <section className="gear-grid" aria-label="Your gear">
          {gear.map((it) => (
            <GearCard key={it.key} it={it} order={order++} onOpen={onOpen} />
          ))}
        </section>
      )}

      {tileGroups.map((g) => (
        <section key={g.id} className="tile-group" aria-label={g.title}>
          <h2>{g.title}</h2>
          <div className="tiles">{tiles(g.items)}</div>
        </section>
      ))}
    </div>
  );
}
