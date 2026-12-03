import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "../styles/tokens.css";
import "../styles/base.css";
import "./site.css";
import { DevicesPage } from "./DevicesPage.tsx";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <DevicesPage />
  </StrictMode>,
);
