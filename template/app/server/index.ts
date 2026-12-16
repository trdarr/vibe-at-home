// The app's server: the API under /api, and the built frontend (dist/) for
// everything else. Runs with Node's built-in TypeScript support (no build
// step), so only erasable TypeScript here: no enums, no namespaces, and
// imports of local files end in .ts.
import { serve } from "@hono/node-server";
import { serveStatic } from "@hono/node-server/serve-static";
import { Hono } from "hono";
import { db } from "./db.ts";

const port = Number(process.env.PORT ?? 8080);

const app = new Hono();

app.get("/api/health", (c) => c.json({ ok: true }));

// Example: a counter kept in SQLite under DATA_DIR, so it survives deploys.
app.post("/api/visits", (c) => {
  db.prepare("INSERT INTO visits (at) VALUES (?)").run(new Date().toISOString());
  const { count } = db.prepare("SELECT count(*) AS count FROM visits").get() as { count: number };
  return c.json({ count });
});

// The built frontend, with index.html for any other path (client-side routing).
app.use("/*", serveStatic({ root: "./dist" }));
app.get("*", serveStatic({ path: "./dist/index.html" }));

// "::" listens on IPv6 and IPv4: the router reaches apps by name, and the
// name resolves to both.
serve({ fetch: app.fetch, port, hostname: "::" }, (info) => {
  console.log(`listening on port ${info.port}`);
});
