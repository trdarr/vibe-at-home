// Who is asking. The vibe router logs people in (Pocket ID) before a request
// reaches the app, and passes the user in X-Vibe-* headers that clients can't
// forge: the router deletes any they send. The app has no login code.
//
// Under `just dev` there's no router, so a stand-in user is used: DEV_USER
// (e.g. DEV_USER=catriona just dev), or "dev". In production, requests to
// /public/* and /api/health come without a user.
import type { Context } from "hono";
import { db } from "./db.ts";

export type User = {
  id: string; // Pocket ID's user ID: never changes. Key your data by this.
  username: string;
  email: string;
  groups: string[];
};

const dev = process.env.NODE_ENV !== "production";

export function currentUser(c: Context): User | null {
  const id = c.req.header("X-Vibe-User-Id");
  if (id) {
    return {
      id,
      username: c.req.header("X-Vibe-User") ?? "",
      email: c.req.header("X-Vibe-Email") ?? "",
      groups: (c.req.header("X-Vibe-Groups") ?? "").split(",").filter(Boolean),
    };
  }
  if (dev) {
    const name = process.env.DEV_USER ?? "dev";
    return { id: `dev-${name}`, username: name, email: `${name}@localhost`, groups: ["household"] };
  }
  return null;
}

// Keeps the users table up to date: a row for everyone who has used the app,
// with their current name and address (both can change in Pocket ID).
export function rememberUser(user: User) {
  db.prepare(
    `INSERT INTO users (id, username, email, first_seen, last_seen) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT (id) DO UPDATE SET username = excluded.username, email = excluded.email, last_seen = excluded.last_seen`,
  ).run(user.id, user.username, user.email, new Date().toISOString(), new Date().toISOString());
}
