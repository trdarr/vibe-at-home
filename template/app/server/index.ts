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
import { currentUser, rememberUser, type User } from "./user.ts";

const port = Number(process.env.PORT ?? 8080);

const app = new OpenAPIHono<{ Variables: { user: User } }>();

// Required of every app, and reachable without a login (vibe-at-home deploy checks it).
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

// Every other /api route needs a user (the router makes sure there is one).
// The router lets these two through without a login: they hold no data.
const noLogin = ["/api/health", "/api/openapi.json"];
// Routes anyone may call in a login-optional app (platform.md, "Login-optional
// apps"); a trailing * matches a prefix. They get c.get("user") only when
// someone is signed in: use currentUser(c), which can be null. In a
// login-required app the router lets nobody anonymous through, so this list
// changes nothing there.
const anonymous = ["/api/me"];
const isAnonymous = (path: string) =>
  anonymous.some((p) => (p.endsWith("*") ? path.startsWith(p.slice(0, -1)) : path === p));
app.use("/api/*", async (c, next) => {
  if (noLogin.includes(c.req.path)) return next();
  const user = currentUser(c);
  if (user) {
    rememberUser(user);
    c.set("user", user);
  } else if (!isAnonymous(c.req.path)) {
    return c.json({ error: "not logged in" }, 401);
  }
  return next();
});

const UserSchema = z
  .object({
    id: z.string().describe("Pocket ID user ID; never changes"),
    username: z.string(),
    email: z.string(),
    groups: z.array(z.string()),
  })
  .openapi("User");

const me = createRoute({
  method: "get",
  path: "/api/me",
  summary: "Who is logged in",
  responses: {
    200: {
      description: "The current user; null when nobody is (login-optional apps only)",
      content: { "application/json": { schema: UserSchema.nullable() } },
    },
  },
});
app.openapi(me, (c) => c.json(currentUser(c), 200));

// Example: a counter kept in SQLite under DATA_DIR, so it survives deploys,
// per person.
const recordVisit = createRoute({
  method: "post",
  path: "/api/visits",
  summary: "Record a visit by the current user",
  responses: {
    200: {
      description: "Visits so far",
      content: {
        "application/json": {
          schema: z.object({
            you: z.number().int().describe("visits by the current user"),
            everyone: z.number().int().describe("visits by everyone"),
          }),
        },
      },
    },
  },
});
app.openapi(recordVisit, (c) => {
  const user = c.get("user");
  db.prepare("INSERT INTO visits (user_id, at) VALUES (?, ?)").run(user.id, new Date().toISOString());
  const count = (sql: string, ...args: string[]) => (db.prepare(sql).get(...args) as { n: number }).n;
  return c.json(
    {
      you: count("SELECT count(*) AS n FROM visits WHERE user_id = ?", user.id),
      everyone: count("SELECT count(*) AS n FROM visits"),
    },
    200,
  );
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
