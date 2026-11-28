import {
  AudioLines, Cable, Gamepad2, Headphones, Keyboard, Mic, Monitor, Mouse, Speaker, SteeringWheel, Usb,
} from "lucide-react";
import type { IconKind } from "./groups.ts";

const ICONS = {
  mouse: Mouse,
  keyboard: Keyboard,
  wheel: SteeringWheel,
  controller: Gamepad2,
  headphones: Headphones,
  speaker: Speaker,
  monitor: Monitor,
  digital: Cable,
  mic: Mic,
  other: Usb,
} as const;

export function DeviceIcon({ kind, size = 18 }: { kind: IconKind; size?: number }) {
  const Icon = ICONS[kind] ?? AudioLines;
  return <Icon size={size} strokeWidth={1.6} aria-hidden="true" />;
}
