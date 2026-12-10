// The route for POST /api/device-report. The work is in _device-report.ts; this only connects it
// to the project's private Vercel Blob store. With no store connected it answers 503, so the app
// falls back to Send on GitHub.

import { put } from "@vercel/blob";
import { Limiter, receive, type Store } from "./_device-report.js";

const limiter = new Limiter();

// Connecting a Blob store to the project gives the function its credentials (OIDC and
// BLOB_STORE_ID, or BLOB_READ_WRITE_TOKEN on older stores).
const connected = Boolean(process.env.BLOB_STORE_ID || process.env.BLOB_READ_WRITE_TOKEN);

const store: Store = async (path, body) => {
  await put(path, body, { access: "private", contentType: "application/json", addRandomSuffix: false });
};

export default {
  fetch(request: Request): Promise<Response> {
    return receive(request, { store: connected ? store : null, limiter, env: process.env.VERCEL_ENV });
  },
};
