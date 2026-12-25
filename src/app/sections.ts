/**
 * A device's page is split into sections, each a tab: a keyboard has Key travel, Keymap,
 * Lighting, Advanced keys and Settings; a mouse Sensitivity, Buttons and Settings; a wheel Steering, Pedals and
 * Buttons (and lights), and Force feedback where it can be measured. Which ones a
 * device gets follows from the capabilities it reports. Pure, so it can be tested.
 */

export type SectionId =
  | "keys"
  | "keymap"
  | "lighting"
  | "advanced"
  | "screen"
  | "sensitivity"
  | "buttons"
  | "steering"
  | "pedals"
  | "wheel_buttons"
  | "ffb"
  | "sound"
  | "settings";

export interface Section {
  id: SectionId;
  title: string;
}

const ORDER: { id: SectionId; title: string; kinds: string[] }[] = [
  { id: "keys", title: "Key travel", kinds: ["actuation", "rapid_trigger", "dead_zone"] },
  { id: "keymap", title: "Keymap", kinds: ["key_map"] },
  { id: "lighting", title: "Lighting", kinds: ["lighting", "key_colors"] },
  { id: "advanced", title: "Advanced keys", kinds: ["tap_hold", "dks", "key_pairs"] },
  // A picture on the keyboard's own small screen.
  { id: "screen", title: "Screen", kinds: ["screen"] },
  { id: "sensitivity", title: "Sensitivity", kinds: ["dpi", "dpi_stages"] },
  { id: "buttons", title: "Buttons", kinds: ["mouse_buttons", "click_feel"] },
  { id: "steering", title: "Steering", kinds: ["wheel_range", "wheel_centering", "ffb_strength"] },
  { id: "pedals", title: "Pedals", kinds: ["live_input"] },
  // A wheel's buttons are only shown live; its rev lights are tested on the same tab.
  { id: "wheel_buttons", title: "Buttons", kinds: ["live_input", "rev_lights"] },
  // Measuring the wheel's force feedback to make a correction file (LUT) for racing games.
  { id: "ffb", title: "Force feedback", kinds: ["ffb_lut"] },
  // A headset's sound: equaliser and hearing your own voice.
  { id: "sound", title: "Sound", kinds: ["equalizer", "sidetone"] },
  { id: "settings", title: "Settings", kinds: ["keyboard_options", "debounce", "polling_rate", "onboard_memory", "auto_off"] },
];

/** The sections for these capability kinds, in page order. Battery has none: it's in the header. */
export function sectionsFor(kinds: string[]): Section[] {
  // A wheel turning on screen sits under Steering, even while its settings can't be reached.
  const shown = (s: (typeof ORDER)[number]) =>
    s.kinds.some((k) => kinds.includes(k)) || (s.id === "steering" && kinds.includes("live_input"));
  return ORDER.filter(shown).map(({ id, title }) => ({
    id,
    title: id === "wheel_buttons" && kinds.includes("rev_lights") ? "Buttons and lights" : title,
  }));
}

/** The section a capability is shown in. */
export function sectionOf(kind: string): SectionId | null {
  return ORDER.find((s) => s.kinds.includes(kind))?.id ?? null;
}
