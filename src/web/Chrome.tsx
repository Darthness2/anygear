/** The header and footer every website page shares. */

import { Analytics } from "@vercel/analytics/react";
import { SpeedInsights } from "@vercel/speed-insights/react";
import { Bug } from "lucide-react";
import { REPO, browserName, bugReportUrl, osName } from "./links.ts";

export { REPO };

type Page = "home" | "download" | "devices" | "privacy" | "legal" | "missing";

/** A bug report from the website, saying which browser and system it came from. */
function siteReportUrl(): string {
  const nav = navigator as Navigator & { userAgentData?: { platform?: string } };
  const where = `Website (${location.pathname}) in ${browserName(navigator.userAgent)} on ${osName(navigator.userAgent, nav.userAgentData?.platform)}`;
  return bugReportUrl({ where });
}

export function SiteHeader({ page }: { page: Page }) {
  const current = (p: Page) => (page === p ? "page" : undefined);
  return (
    <header className="site-header">
      <div className="wrap site-header-inner">
        <a className="wordmark" href="/">
          AnyGear
        </a>
        <nav className="site-nav" aria-label="Site">
          {/* Phones can't reach USB devices from a browser, so the link waits for a bigger screen. */}
          <a className="nav-browser" href="/app">
            Use in browser
          </a>
          <a href="/devices" aria-current={current("devices")}>
            Devices
          </a>
          <a href="/download" aria-current={current("download")}>
            Download
          </a>
          <a className="btn btn-secondary" href={REPO}>
            GitHub
          </a>
        </nav>
      </div>
    </header>
  );
}

export function SiteFooter() {
  return (
    <footer className="site-footer">
      <div className="wrap site-footer-inner">
        <div className="footer-about">
          <p>AnyGear is free software under the GPL 3.0 licence.</p>
          <p>Not made by or affiliated with any device maker. Product names belong to their owners.</p>
        </div>
        <nav className="footer-nav" aria-label="More">
          <a className="btn btn-secondary footer-report" href={siteReportUrl()}>
            <Bug size={15} strokeWidth={1.8} aria-hidden="true" /> Report a bug
          </a>
          <a href="/devices">Supported devices</a>
          <a href="/privacy">Privacy</a>
          <a href="/legal">Terms and licences</a>
          <a href={REPO}>Source on GitHub</a>
        </nav>
      </div>
      {/* Cookieless page-view counts and loading-speed measurements, website only (never the app). */}
      <Analytics />
      <SpeedInsights />
    </footer>
  );
}
