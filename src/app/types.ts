/** Mirrors `anygear_core::PhysicalDevice` as the service sends it. */
export interface DeviceInterface {
  usage_page: number;
  usage: number;
  interface_number: number;
  path: string;
}

export interface Device {
  vendor_id: number;
  product_id: number;
  manufacturer: string | null;
  product: string | null;
  interfaces: DeviceInterface[];
}

export interface ServiceStatus {
  version: string;
}

export function deviceKey(d: Device): string {
  return `${d.vendor_id}:${d.product_id}`;
}

export function deviceName(d: Device): string {
  return d.product?.trim() || "Unknown device";
}

export function formatId(d: Device): string {
  const hex = (n: number) => n.toString(16).padStart(4, "0");
  return `${hex(d.vendor_id)}:${hex(d.product_id)}`;
}

export function hex4(n: number): string {
  return `0x${n.toString(16).padStart(4, "0")}`;
}

/** Mirrors `anygear_core::CapabilityState`. */
export type CapabilityState =
  | { kind: "battery"; percent: number | null; charging: boolean }
  | { kind: "dpi"; value: number; choices: number[]; changeable: boolean }
  | { kind: "polling_rate"; hz: number; choices: number[]; changeable: boolean }
  | { kind: "onboard_memory"; enabled: boolean }
  | { kind: "wheel_range"; degrees: number | null; min: number; max: number }
  | { kind: "wheel_centering"; percent: number | null };

/** Mirrors `anygear_core::CapabilityValue`. */
export type CapabilityValue =
  | { kind: "dpi"; value: number }
  | { kind: "polling_rate"; value: number }
  | { kind: "onboard_memory"; value: boolean }
  | { kind: "wheel_range"; value: number }
  | { kind: "wheel_centering"; value: number };

export interface DeviceControls {
  name: string;
  definition: string;
  /** "mouse", "keyboard", "wheel", ... from the device's definition. */
  kind: string;
  experimental: boolean;
  through_receiver: boolean;
  /** Last known settings of a sleeping wireless device (still editable). */
  asleep: boolean;
  /** Changes made while it slept, applied when it wakes. */
  pending: CapabilityValue[];
  state: { status: "ready"; capabilities: CapabilityState[] } | { status: "not_responding" };
}
