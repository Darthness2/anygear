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
