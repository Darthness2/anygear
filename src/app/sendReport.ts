/**
 * Sending a guided device report straight to AnyGear, with no GitHub account: a POST of the
 * report's JSON, exactly as shown, to the website's /api/device-report (api/_device-report.ts),
 * which keeps it privately for the maintainer. Pure apart from `fetch`, so it is tested.
 */

import { SITE } from "../web/links.ts";

/** Where reports go: the site itself on the website, anygear.app from the desktop app. */
export function reportEndpoint(onWebsite: boolean): string {
  return onWebsite ? "/api/device-report" : `${SITE}/api/device-report`;
}

export type SendResult = { ok: true; id: string } | { ok: false; message: string };

export async function sendReport(json: string, url: string, doFetch: typeof fetch = fetch): Promise<SendResult> {
  let res: Response;
  try {
    res = await doFetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: json });
  } catch {
    return { ok: false, message: "AnyGear couldn’t reach anygear.app. Check the connection and try again, or send it on GitHub." };
  }
  let body: { report_id?: string; error?: string; problems?: string[] } = {};
  try {
    body = await res.json();
  } catch {
    // An answer that isn't JSON (a proxy's error page, say) is handled by its status below.
  }
  if (res.ok && body.report_id) return { ok: true, id: body.report_id };
  const why = body.error ?? `anygear.app answered ${res.status}.`;
  const first = body.problems?.[0];
  return { ok: false, message: first ? `${why} ${first}` : why };
}
