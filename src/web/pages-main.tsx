import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "../styles/tokens.css";
import "../styles/base.css";
import "./site.css";
import { LegalPage, NotFoundPage, PrivacyPage } from "./LegalPages.tsx";

// The privacy, terms and not-found pages share one script; the HTML says which page it is.
const root = document.getElementById("root")!;
const Page = { privacy: PrivacyPage, legal: LegalPage }[root.dataset.page ?? ""] ?? NotFoundPage;

createRoot(root).render(
  <StrictMode>
    <Page />
  </StrictMode>,
);
