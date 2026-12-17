import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "../styles/tokens.css";
import "../styles/base.css";
import "./app.css";
import "./home.css";
import "./device.css";
import { App } from "./App.tsx";
import { Crashed } from "./Crashed.tsx";

/** Shows the app in the page's #root. */
export function start() {
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <Crashed>
        <App />
      </Crashed>
    </StrictMode>,
  );
}
