// The desktop app's UI, on the website (web-app.html): the device code runs in this page
// (./app/bridge.ts) instead of in the AnyGear service. No analytics here, as in the desktop app.
import { setWebBackend } from "../app/platform.ts";
import { start } from "../app/start.tsx";
import { webBackend } from "./app/bridge.ts";

setWebBackend(webBackend);
start();
