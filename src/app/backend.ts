import { invoke } from "@tauri-apps/api/core";
import { MOCK_DEVICES, mockAudioFormats, mockAudioLevels, mockAudioList, mockAudioSet, mockControls, mockInputs, mockProfiles, mockSet } from "./mock.ts";
import type {
  AudioDevice,
  AudioFormat,
  AudioValue,
  CapabilityValue,
  Device,
  DeviceControls,
  LiveInputs,
  Profile,
  ProfileList,
  ServiceStatus,
} from "./types.ts";

/** True inside the Tauri window. In a plain browser during development, mock data is used instead. */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const useMock = !inTauri && import.meta.env.DEV;

export async function listDevices(): Promise<Device[]> {
  if (useMock) {
    // ?mock=empty and ?mock=error let the other states be checked too.
    const mode = new URLSearchParams(location.search).get("mock");
    if (mode === "error") throw "Could not start the AnyGear service: anygeard was not found.";
    if (mode === "empty") return [];
    return MOCK_DEVICES;
  }
  return invoke<Device[]>("list_devices");
}

export async function serviceStatus(): Promise<ServiceStatus> {
  if (useMock) return { version: "0.1.0" };
  return invoke<ServiceStatus>("service_status");
}

export async function deviceControls(d: Device): Promise<DeviceControls | null> {
  if (useMock) return mockControls(d, new URLSearchParams(location.search).get("mock"));
  return invoke<DeviceControls | null>("device_controls", { vendorId: d.vendor_id, productId: d.product_id });
}

/** A wheel's live steering, pedals and buttons; null when the device has no live input. */
export async function deviceInputs(d: Device): Promise<LiveInputs | null> {
  if (useMock) return mockInputs(d);
  return invoke<LiveInputs | null>("device_inputs", { vendorId: d.vendor_id, productId: d.product_id });
}

/** Lights a wheel's first `count` rev lights to test them (0 turns them off). Not a setting. */
export async function deviceLights(d: Device, count: number): Promise<void> {
  if (useMock) return;
  await invoke("device_lights", { vendorId: d.vendor_id, productId: d.product_id, count });
}

export async function deviceSet(d: Device, value: CapabilityValue): Promise<DeviceControls> {
  if (useMock) return mockSet(d, value);
  return invoke<DeviceControls>("device_set", { vendorId: d.vendor_id, productId: d.product_id, value });
}

type ProfileAction = "list" | "save" | "rename" | "delete";

/** Lists, saves (current settings, as `name`), renames (`name` to `to`) or deletes profiles. */
export async function profiles(d: Device, method: ProfileAction, name?: string, to?: string): Promise<ProfileList> {
  if (useMock) return mockProfiles(d, method, name, to) as ProfileList;
  return invoke<ProfileList>("profiles_call", { method, vendorId: d.vendor_id, productId: d.product_id, name, to });
}

/** Applies a saved profile: only what differs is changed. */
export async function applyProfile(d: Device, name: string): Promise<{ controls: DeviceControls; profiles: ProfileList }> {
  if (useMock) return mockProfiles(d, "apply", name) as { controls: DeviceControls; profiles: ProfileList };
  return invoke("profiles_call", { method: "apply", vendorId: d.vendor_id, productId: d.product_id, name });
}

/** A saved profile's settings (the app reads the original keymap from it). */
export async function readProfile(d: Device, name: string): Promise<Profile> {
  if (useMock) return mockProfiles(d, "export", name) as Profile;
  return invoke<Profile>("profiles_call", { method: "export", vendorId: d.vendor_id, productId: d.product_id, name });
}

/** Saves a profile to a file the person picks; false when they cancel. */
export async function exportProfile(d: Device, name: string): Promise<boolean> {
  if (useMock) return true;
  return invoke<boolean>("profile_export", { vendorId: d.vendor_id, productId: d.product_id, name });
}

/** Adds a profile from a file the person picks; null when they cancel. */
export async function importProfile(d: Device): Promise<ProfileList | null> {
  if (useMock) return null;
  return invoke<ProfileList | null>("profile_import", { vendorId: d.vendor_id, productId: d.product_id });
}

/** Tauri rejects with the Rust error string; anything else is turned into one. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return "Something went wrong talking to the AnyGear service.";
}

/** Stops the background service so an update can replace its program file. */
export async function prepareUpdate(): Promise<void> {
  if (useMock) return;
  await invoke("prepare_update");
}

export async function audioList(): Promise<AudioDevice[]> {
  if (useMock) return mockAudioList();
  return invoke<AudioDevice[]>("audio_list");
}

export async function audioSet(id: string, value: AudioValue): Promise<AudioDevice[]> {
  if (useMock) return mockAudioSet(id, value);
  return invoke<AudioDevice[]>("audio_set", { id, value });
}

/** After a failed update, lets the app start the service again. */
export async function cancelUpdate(): Promise<void> {
  if (useMock) return;
  await invoke("cancel_update");
}

export async function audioFormats(id: string): Promise<AudioFormat[]> {
  if (useMock) return mockAudioFormats(id);
  return invoke<AudioFormat[]>("audio_formats", { id });
}

/** How loud the sound through each active endpoint is right now (0 to 1). */
export async function audioLevels(): Promise<{ id: string; peak: number }[]> {
  if (useMock) return mockAudioLevels();
  return invoke<{ id: string; peak: number }[]>("audio_levels");
}
