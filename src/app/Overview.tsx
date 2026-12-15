import { ArrowUpRight, Plug, SearchX, Volume2, VolumeX } from "lucide-react";
import { DeviceArt } from "./DeviceArt.tsx";
import { openExternal } from "./report.ts";
import { deviceRequestUrl } from "../web/links.ts";
import type { Fact } from "./facts.ts";
import type { SidebarGroup, SidebarItem } from "./Sidebar.tsx";
import { DeviceIcon } from "./icons.tsx";

/** One big device: its picture, name and live state. The whole card opens the device. */
function GearCard({ it, facts, order, onOpen }: { it: SidebarItem; facts: Fact[]; order: number; onOpen: (key: string) => void }) {
  return (
    <button
      type="button"
      className="gear-card"
      data-fresh={it.fresh || undefined}
      data-sleeping={it.sleeping || undefined}
      style={{ "--i": order } as React.CSSProperties}
      onClick={() => onOpen(it.key)}
    >
      <span className="gear-art">{it.art ? <DeviceArt art={it.art} /> : <DeviceIcon kind={it.icon} size={56} />}</span>
      <span className="gear-foot">
        <span className="gear-text">
          <span className="gear-name" title={it.name}>
            {it.name}
          </span>
          <span className="gear-sub">{it.sub}</span>
        </span>
        <span className="gear-open" aria-hidden="true">
          <ArrowUpRight size={16} />
        </span>
      </span>
      {facts.length > 0 ? (
        <span className="gear-facts">
          {facts.map((f) => (
            <span key={f.label} className="gear-fact" data-state={f.state}>
              <span className="gear-fact-label">{f.label}</span>
              <span className={f.unset ? "gear-fact-value" : "mono gear-fact-value"} data-unset={f.unset || undefined} title={f.value}>
                {f.value}
              </span>
            </span>
          ))}
        </span>
      ) : (
        it.meta && (
          <span className="gear-facts">
            <span className="mono gear-fact-value">{it.meta}</span>
          </span>
        )
      )}
    </button>
  );
}

/** A quiet panel saying why the screen is empty and what to do next. */
function Empty({ icon, title, children }: { icon: React.ReactNode; title: string; children: React.ReactNode }) {
  return (
    <div className="home-empty">
      <span className="home-empty-icon" aria-hidden="true">
        {icon}
      </span>
      <div className="home-empty-text">
        <h2>{title}</h2>
        {children}
      </div>
    </div>
  );
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

/**
 * The home screen: your configurable gear as cards with a picture and a few live facts, then
 * sound devices and everything else as compact tiles. Audio tiles mute in one click.
 */
export function Overview({
  groups,
  onOpen,
  onMute,
  muted,
  facts,
  searching = false,
  onClearSearch,
  hiddenCount = 0,
  onShowHidden,
  onAdd,
}: {
  groups: SidebarGroup[];
  onOpen: (key: string) => void;
  onMute: (key: string) => void;
  muted: (key: string) => boolean | null;
  /** Live facts for a configurable device, from its capabilities. */
  facts?: (key: string) => Fact[];
  searching?: boolean;
  onClearSearch?: () => void;
  hiddenCount?: number;
  onShowHidden?: () => void;
  /** On the website, where the browser has to be asked before a device can be used. */
  onAdd?: () => void;
}) {
  const all = groups.flatMap((g) => g.items.map((it) => ({ it, group: g.id })));
  const gear = all.filter(({ it, group }) => (group === "input" || group === "racing") && !it.quiet).map(({ it }) => it);
  const tileGroups = groups
    .map((g) => ({ ...g, items: g.items.filter((it) => !gear.includes(it)) }))
    .filter((g) => g.items.length > 0);
  const sound = groups.filter((g) => g.id === "output" || g.id === "mic").reduce((n, g) => n + g.items.length, 0);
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
              <span className="tile-name" title={it.name}>
                {it.name}
              </span>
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

  const showHidden =
    hiddenCount > 0 && onShowHidden ? (
      <button type="button" className="btn btn-secondary" onClick={onShowHidden}>
        Show {plural(hiddenCount, "hidden device", "hidden devices")}
      </button>
    ) : null;

  // When nothing is listed the panel below says why, so the heading carries no line of its own.
  let sub: string | null = null;
  if (all.length === 0) sub = null;
  else if (gear.length > 0) sub = `${plural(gear.length, "device", "devices")} to set up. Pick one.`;
  else sub = sound > 0 ? `${plural(sound, "sound device", "sound devices")}.` : "Nothing to set up yet.";

  return (
    <div className="overview home">
      <header className="page-head">
        <h1>Your gear</h1>
        {sub && <p className="page-sub">{sub}</p>}
      </header>

      {all.length === 0 &&
        (searching ? (
          <Empty icon={<SearchX size={22} strokeWidth={1.6} />} title="No devices match your search">
            <p>Search looks at names, makers and kinds, hidden devices included.</p>
            {onClearSearch && (
              <button type="button" className="btn btn-secondary" onClick={onClearSearch}>
                Clear search
              </button>
            )}
          </Empty>
        ) : onAdd ? (
          <Empty icon={<Plug size={22} strokeWidth={1.6} />} title="Add your keyboard, mouse or wheel">
            <p>
              Your browser asks which device AnyGear may use, and lists only the ones it supports. Nothing is installed,
              and your settings stay on this computer.
            </p>
            <button type="button" className="btn btn-primary" onClick={onAdd}>
              Add a device
            </button>
            <p className="quiet">Not in the list? Then AnyGear doesn’t support it yet.</p>
            <button type="button" className="btn btn-ghost" onClick={() => openExternal(deviceRequestUrl())}>
              Ask for your device
            </button>
            {showHidden}
          </Empty>
        ) : (
          <Empty icon={<Plug size={22} strokeWidth={1.6} />} title="Plug in a keyboard, mouse or wheel">
            <p>It appears here within a few seconds. Wireless devices may need a key press or a nudge to wake up.</p>
            {showHidden}
          </Empty>
        ))}

      {gear.length > 0 && (
        <section className="gear-grid" aria-label="Devices to set up" data-count={Math.min(gear.length, 3)}>
          {gear.map((it) => (
            <GearCard key={it.key} it={it} facts={facts?.(it.key) ?? []} order={order++} onOpen={onOpen} />
          ))}
        </section>
      )}

      {gear.length === 0 && all.length > 0 && !searching && (
        <div className="home-note">
          <Plug size={16} strokeWidth={1.6} aria-hidden="true" />
          <p>No keyboard, mouse or wheel that AnyGear can set up is plugged in. Plug one in and it appears here.</p>
        </div>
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
