/** The header and footer every website page shares. */

export const REPO = "https://github.com/Darthness2/anygear";

export function SiteHeader({ page }: { page: "home" | "download" }) {
  return (
    <header className="site-header">
      <div className="wrap site-header-inner">
        <a className="wordmark" href="/">
          AnyGear
        </a>
        <nav className="site-nav" aria-label="Site">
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
    </footer>
  );
}
