/**
 * Opening AnyGear's pages from the app: bug reports, device reports and the legal pages. The
 * desktop window asks the shell to open the browser (it only opens AnyGear's own pages); the
 * website opens a new tab.
 */

import { invoke } from "@tauri-apps/api/core";
import { bugReportUrl, browserName, deviceReportUrl, osName, type ReportContext } from "../web/links.ts";
import { inTauri } from "./backend.ts";
import { onWeb } from "./platform.ts";
import { formatId, deviceName, type Device, type DeviceControls } from "./types.ts";

export { SITE } from "../web/links.ts";

/** Where the app runs, for a report: "Desktop app on Windows" or "Website in Edge 137 on macOS". */
export function whereAmI(): string {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const os = osName(navigator.userAgent, nav.userAgentData?.platform);
  return onWeb ? `Website (anygear.app/app) in ${browserName(navigator.userAgent)} on ${os}` : `Desktop app on ${os}`;
}

/** What a report may say about a device: its name, USB ID and definition. Never its serial number. */
export function reportDevice(device: Device, controls?: DeviceControls | null): NonNullable<ReportContext["device"]> {
  return { name: controls?.name ?? deviceName(device), id: formatId(device), definition: controls?.definition ?? null };
}

export function openExternal(url: string): void {
  if (inTauri) {
    void invoke("open_link", { url }).catch(() => window.open(url, "_blank", "noopener"));
    return;
  }
  window.open(url, "_blank", "noopener");
}

export function reportBug(ctx: Omit<ReportContext, "where">): void {
  openExternal(bugReportUrl({ ...ctx, where: whereAmI() }));
}

export function reportDeviceResult(ctx: Omit<ReportContext, "where">): void {
  openExternal(deviceReportUrl({ ...ctx, where: whereAmI() }));
}
