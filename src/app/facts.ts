/**
 * The few live facts a home screen card shows for a device, taken only from what the device
 * reports. Pure functions, so they can be tested.
 */
import type { CapabilityState, DeviceControls } from "./types.ts";

export interface Fact {
  label: string;
  value: string;
  /** Shown with a state colour as well as its word in the label. */
  state?: "warn";
  /** The device has no value for it yet: shown as words, not a number. */
  unset?: boolean;
}

function cap<K extends CapabilityState["kind"]>(c: DeviceControls | null | undefined, kind: K) {
  if (c?.state.status !== "ready") return undefined;
  return c.state.capabilities.find((x): x is Extract<CapabilityState, { kind: K }> => x.kind === kind);
}

/** Battery at or below this is shown as low. */
const LOW_BATTERY = 15;

/**
 * Up to three facts: keyboards their lighting and polling rate, mice DPI, polling rate and
 * battery, wheels their rotation range and centring. Nothing is guessed: a device that reports
 * nothing gets no facts.
 */
export function deviceFacts(c: DeviceControls | null | undefined): Fact[] {
  const facts: Fact[] = [];
  const lighting = cap(c, "lighting")?.zones.find((z) => z.id === "keys");
  if (lighting) {
    const effect = lighting.effects.find((e) => e.id === lighting.effect);
    if (effect) {
      facts.push({ label: "Lighting", value: effect.name });
      if (effect.name !== "Off" && lighting.brightness_max > 0) {
        facts.push({ label: "Brightness", value: `${Math.round((lighting.brightness / lighting.brightness_max) * 100)}%` });
      }
    }
  }
  const dpi = cap(c, "dpi");
  if (dpi) facts.push({ label: "DPI", value: String(dpi.value) });
  const polling = cap(c, "polling_rate");
  if (polling) facts.push({ label: "Polling rate", value: polling.hz != null ? `${polling.hz} Hz` : "Not set", unset: polling.hz == null || undefined });
  const battery = cap(c, "battery");
  if (battery?.percent != null) {
    const low = !battery.charging && battery.percent <= LOW_BATTERY;
    facts.push({
      label: battery.charging ? "Charging" : low ? "Battery low" : "Battery",
      value: `${battery.percent}%`,
      state: low ? "warn" : undefined,
    });
  }
  const range = cap(c, "wheel_range");
  if (range) facts.push({ label: "Rotation", value: range.degrees != null ? `${range.degrees}°` : "Not set", unset: range.degrees == null || undefined });
  const centering = cap(c, "wheel_centering");
  if (centering) facts.push({ label: "Centring", value: centering.percent != null ? `${centering.percent}%` : "Not set", unset: centering.percent == null || undefined });
  return facts.slice(0, 3);
}
