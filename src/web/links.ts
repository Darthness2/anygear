/**
 * Where AnyGear lives online, and the links that open a prefilled bug report or device request on
 * GitHub. Shared by the website and the app, so it imports nothing (the website's footer, which
 * loads analytics, must never end up in the app).
 *
 * A report carries only what the person can see in the form before sending it: the app version,
 * where it runs, and the device's name and USB ID. Never a serial number or anything typed.
 */

export const REPO = "https://github.com/Darthness2/anygear";
export const SITE = "https://anygear.app";

/** The issue forms in .github/ISSUE_TEMPLATE; each query parameter fills the field with that id. */
const NEW_ISSUE = `${REPO}/issues/new`;

export interface ReportContext {
  /** The app's version, when known. */
  version?: string | null;
  /** Where it runs, like "Desktop app on Windows" or "Website in Chrome 137 on macOS". */
  where?: string;
  /** The device the report is about. */
  device?: { name: string; id: string; definition?: string | null } | null;
  /** An error message the app showed. */
  problem?: string | null;
}

/** A new bug report with what the app already knows filled in. */
export function bugReportUrl(ctx: ReportContext = {}): string {
  const p = new URLSearchParams({ template: "bug_report.yml" });
  if (ctx.version) p.set("version", ctx.version);
  if (ctx.where) p.set("where", ctx.where);
  if (ctx.device) {
    const def = ctx.device.definition ? `, ${ctx.device.definition}` : "";
    p.set("device", `${ctx.device.name} (${ctx.device.id}${def})`);
  }
  if (ctx.problem) p.set("what", `AnyGear said: “${ctx.problem}”\n\n`);
  return `${NEW_ISSUE}?${p}`;
}

/** A request to support a device, with its name or ID if known. */
export function deviceRequestUrl(device?: { name?: string; id?: string }): string {
  const p = new URLSearchParams({ template: "device_request.yml" });
  if (device?.name) p.set("device", device.name);
  if (device?.id) p.set("id", device.id);
  return `${NEW_ISSUE}?${p}`;
}

/** The device report form's own words for a guided report's result. */
const RESULTS: Record<string, string> = {
  all_worked: "Everything I tried worked",
  some_worked: "Some things worked",
  nothing_worked: "Nothing worked",
};

/** Longest address a browser and GitHub take without trouble; a longer report is pasted instead. */
export const MAX_LINK = 7000;

/**
 * A report on how an untested device went, so it can become tested. A guided report
 * (`tested`) fills in the result, a summary and the report itself; `fits` says whether the
 * report is in the link or has to be pasted into the form. `max` is the longest link the opener
 * takes: the desktop app hands the link to the system, where Windows may cut it near 2,000.
 */
export function deviceReportLink(
  ctx: ReportContext = {},
  tested?: { result: string; summary: string; json: string },
  max = MAX_LINK,
): { url: string; fits: boolean } {
  const p = new URLSearchParams({ template: "device_report.yml" });
  if (ctx.device) p.set("device", `${ctx.device.name} (${ctx.device.id})`);
  if (ctx.version) p.set("version", ctx.version);
  if (ctx.where) p.set("where", ctx.where);
  if (!tested) return { url: `${NEW_ISSUE}?${p}`, fits: true };
  if (RESULTS[tested.result]) p.set("result", RESULTS[tested.result]);
  p.set("what", tested.summary);
  const without = `${NEW_ISSUE}?${p}`;
  p.set("report", tested.json);
  const withReport = `${NEW_ISSUE}?${p}`;
  return withReport.length <= max ? { url: withReport, fits: true } : { url: without, fits: false };
}

export function deviceReportUrl(ctx: ReportContext = {}): string {
  return deviceReportLink(ctx).url;
}

/** "Windows", "macOS" or "Linux" from a browser's description of itself. */
export function osName(userAgent: string, platform?: string): string {
  const s = `${platform ?? ""} ${userAgent}`;
  if (/windows|win32|win64/i.test(s)) return "Windows";
  if (/mac ?os|macintosh|darwin/i.test(s)) return "macOS";
  if (/cros/i.test(s)) return "ChromeOS";
  if (/android/i.test(s)) return "Android";
  if (/iphone|ipad|ios/i.test(s)) return "iOS";
  if (/linux|x11/i.test(s)) return "Linux";
  return "an unknown system";
}

/** "Edge 137", "Chrome 137", "Firefox 140" and so on. */
export function browserName(userAgent: string): string {
  const pick = (re: RegExp, name: string) => {
    const m = re.exec(userAgent);
    return m ? `${name} ${m[1]}` : null;
  };
  return (
    pick(/Edg\/(\d+)/, "Edge") ??
    pick(/OPR\/(\d+)/, "Opera") ??
    pick(/Firefox\/(\d+)/, "Firefox") ??
    pick(/Chrome\/(\d+)/, "Chrome") ??
    pick(/Version\/(\d+).*Safari/, "Safari") ??
    "an unknown browser"
  );
}
