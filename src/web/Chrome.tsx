/** The header and footer every website page shares. */

import { Analytics } from "@vercel/analytics/react";
import { SpeedInsights } from "@vercel/speed-insights/react";

export const REPO = "https://github.com/Darthness2/anygear";

export function SiteHeader({ page }: { page: "home" | "download" }) {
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
          <a href="/download" aria-current={page === "download" ? "page" : undefined}>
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
        <span>AnyGear is free software under the GPL 3.0 licence.</span>
        <a href={REPO}>Source on GitHub</a>
      </div>
      {/* Cookieless page-view counts and loading-speed measurements, website only (never the app). */}
      <Analytics />
      <SpeedInsights />
    </footer>
  );
}
