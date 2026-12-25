import { deviceKey, type Device } from "./types.ts";

/**
 * Devices that stay listed while AnyGear has them reconnect, so their page doesn't close and
 * lose what is on it. Pure bookkeeping: nothing here talks to a device.
 */
const held = new Map<string, Device>();

/** Keeps a device listed until the returned function is called. */
export function holdDevice(device: Device): () => void {
  const key = deviceKey(device);
  held.set(key, device);
  return () => void held.delete(key);
}

/** The devices found, plus any held one that is away right now. */
export function withHeld(found: Device[]): Device[] {
  const keys = new Set(found.map(deviceKey));
  const away = [...held].filter(([key]) => !keys.has(key)).map(([, device]) => device);
  return away.length ? [...found, ...away] : found;
}
