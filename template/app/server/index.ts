// The app's server: the API under /api, and the built frontend (dist/) for
// everything else. Runs with Node's built-in TypeScript support (no build
// step), so only erasable TypeScript here: no enums, no namespaces, and
// imports of local files end in .ts.
//
// API routes are declared with createRoute and zod schemas: requests are
// validated against them, and the OpenAPI spec at /api/openapi.json is
// generated from them, so agents and other apps can see what the API does.
import { serve } from "@hono/node-server";
import { serveStatic } from "@hono/node-server/serve-static";
import { createRoute, OpenAPIHono, z } from "@hono/zod-openapi";
import { db } from "./db.ts";

const port = Number(process.env.PORT ?? 8080);

const app = new OpenAPIHono();

const health = createRoute({
  method: "get",
  path: "/api/health",
  summary: "Is the app up?",
  responses: {
    200: {
      description: "The app is running",
      content: { "application/json": { schema: z.object({ ok: z.boolean() }) } },
    },
  },
});
app.openapi(health, (c) => c.json({ ok: true }, 200));

// Example: a counter kept in SQLite under DATA_DIR, so it survives deploys.
const recordVisit = createRoute({
  method: "post",
  path: "/api/visits",
  summary: "Record a visit and return the total",
  responses: {
    200: {
      description: "The number of visits so far",
      content: { "application/json": { schema: z.object({ count: z.number().int() }) } },
    },
  },
});
app.openapi(recordVisit, (c) => {
  db.prepare("INSERT INTO visits (at) VALUES (?)").run(new Date().toISOString());
  const { count } = db.prepare("SELECT count(*) AS count FROM visits").get() as { count: number };
  return c.json({ count }, 200);
});

app.doc31("/api/openapi.json", {
  openapi: "3.1.0",
  info: { title: "app", version: "1", description: "This app's API." },
});

// The built frontend, with index.html for any other path (client-side routing).
app.use("/*", serveStatic({ root: "./dist" }));
app.get("*", serveStatic({ path: "./dist/index.html" }));

// "::" listens on IPv6 and IPv4: the router reaches apps by name, and the
// name resolves to both.
serve({ fetch: app.fetch, port, hostname: "::" }, (info) => {
  console.log(`listening on port ${info.port}`);
});
