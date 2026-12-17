/**
 * The notice at the top of AnyGear in the browser (/app): it does less than the desktop app and
 * has more bugs, so people know where the full version is before they judge AnyGear by this one.
 * Hiding it lasts for the visit; it comes back next time.
 */

import { useState } from "react";
import { Download } from "lucide-react";
import { WEB_CAVEAT } from "../web/webCaveat.ts";

const HIDDEN = "anygear.webNoticeHidden";

function hiddenThisVisit(): boolean {
  try {
    return sessionStorage.getItem(HIDDEN) === "1";
  } catch {
    return false;
  }
}

export function WebNotice() {
  const [hidden, setHidden] = useState(hiddenThisVisit);
  if (hidden) return null;
  const hide = () => {
    try {
      sessionStorage.setItem(HIDDEN, "1");
    } catch {
      // Without storage it just hides until the page reloads.
    }
    setHidden(true);
  };
  return (
    <div className="notice panel web-notice" role="status">
      <h2>You’re using the limited browser version</h2>
      <p>
        {WEB_CAVEAT} Browsers can only reach some of a device’s settings, and some devices misbehave while a page talks to
        them. For the full AnyGear, use the desktop app.
      </p>
      <div className="notice-actions">
        <a className="btn btn-primary" href="/download">
          <Download size={16} strokeWidth={1.8} aria-hidden="true" /> Download the app
        </a>
        <button type="button" className="btn btn-ghost" onClick={hide}>
          Hide for now
        </button>
      </div>
    </div>
  );
}
