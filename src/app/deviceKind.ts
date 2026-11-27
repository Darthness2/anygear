import type { Device } from "./types.ts";

export type DeviceKind =
  | "Wheel or joystick"
  | "Controller"
  | "Mouse"
  | "Keyboard"
  | "Keyboard or mouse"
  | "Media controls"
  | "Other";

/** Sidebar order: the accessories people came to configure first, extras last. */
const KIND_ORDER: DeviceKind[] = [
  "Keyboard or mouse",
  "Keyboard",
  "Mouse",
  "Wheel or joystick",
  "Controller",
  "Media controls",
  "Other",
];

export function kindRank(kind: DeviceKind): number {
  return KIND_ORDER.indexOf(kind);
}

const GENERIC_DESKTOP = 0x01;
const CONSUMER = 0x0c;

/**
 * A best guess at what kind of device this is, from the HID usages it reports.
 *
 * Many keyboards also report a mouse interface (for macros), and many mouse receivers also
 * report a keyboard one, so a device with both is not confidently labelled either.
 */
export function deviceKind(device: Device): DeviceKind {
  const has = (page: number, usage: number) =>
    device.interfaces.some((i) => i.usage_page === page && i.usage === usage);

  if (has(GENERIC_DESKTOP, 0x04) || has(GENERIC_DESKTOP, 0x08)) return "Wheel or joystick";
  if (has(GENERIC_DESKTOP, 0x05)) return "Controller";

  const mouse = has(GENERIC_DESKTOP, 0x02);
  const keyboard = has(GENERIC_DESKTOP, 0x06);
  if (mouse && keyboard) return "Keyboard or mouse";
  if (mouse) return "Mouse";
  if (keyboard) return "Keyboard";

  if (device.interfaces.length > 0 && device.interfaces.every((i) => i.usage_page === CONSUMER)) {
    return "Media controls";
  }
  return "Other";
}
