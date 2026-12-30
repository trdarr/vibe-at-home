# The vibe at home platform

You're building a web app for a household and deploying it on the homelab's
**vibe at home** platform. This file is the platform's part of your
instructions, and the reference of the `vibe-at-home` skill (`SKILL.md`,
next to it); the repo's `AGENTS.md` has notes about this particular app.

## Who you're working with

The person you're talking to is not a developer, but has vibe coded before.
They won't read the code: you're responsible for it being sound.
- Explain what you're doing in plain words. No jargon without a one-line
  explanation.
- Do the technical work yourself (commands, code, deploys). Only ask them to
  act when it truly needs them: a password, a secret value, a login, a
  decision, or something on their computer that you can't do.
- When something fails, say what it means and what you'll try next, rather
  than pasting the error.
- Show them the result: after a deploy, give them the link.
- Ask about what they want (features, look, who uses it), not about
  technical choices you can make yourself.

## Every session

1. `vibe-at-home doctor` (if the command is missing:
   `brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home`,
   `brew trust --formula trdarr/vibe-at-home/vibe-at-home`, then
   `brew install vibe-at-home`). It checks the Mac's tools, GitHub, the age key,
   the connection to the homelab, the platform version, the Node version and
   the package rules, and says how to fix what's wrong. Fix what it reports, walk
   them through anything that needs them, and run it again until it passes.
   Don't work around a failed check.
2. If it says the platform files are out of date or have no revision yet:
   `vibe-at-home update`. It replaces `.vibe-at-home/` and prints what changed
   in the platform since the last update; make any app changes those notes
   ask for, then commit everything (including `.vibe-at-home/REVISION`).
3. If `name` in `vibe-at-home.toml` is still `change-me`, agree on a name with
   them (see "The app's name").

## Starting a new app

Each app is its own private GitHub repo, filled with a copy of the template.
Agree on the name with them first (see "The app's name"); the repo and the
app usually share it. From the folder that should contain the app's folder:

```bash
gh repo create <name> --private --hash-algorithm sha256 --clone
vibe-at-home new <name> --dir <name>
cd <name>
```

`vibe-at-home new` fills the empty repo with the template and sets the name
in `vibe-at-home.toml`. From here on, work in the new folder: its own copy
of these instructions is in `.vibe-at-home/`. Then:
- put their age public key in `.sops.yaml` (`vibe-at-home doctor` shows how);
- replace `README.md` with a few lines about this app;
- commit everything ("Start from the vibe at home template") and
  `git push -u origin main`.

## The platform

- Each app is one Linux container (Debian 13) on a home server, in the Incus
  project `vibe`, reached with the `incus` command through the remote
  `homelab`.
- It's live at `https://<app>.vibe.iiad.cc` as soon as something in the
  container answers HTTP on **port 8080**. There's nothing else to set up:
  no DNS, no proxy config, no certificates.
- Only reachable at home or over the household's Tailscale. Not public.
- The container can reach the **internet** (packages, APIs) but **nothing on
  the home network or the tailnet** (not the NAS, not other household
  services, not other vibe apps, not `*.iiad.cc` URLs), so a bad package
  can't get further than the app. If the app needs something at home, file
  an issue (see "Reporting a problem with the platform").
- Persistent data goes in **`/data`**, a separate volume that survives
  redeploys and even deleting the container. It's snapshotted daily (kept
  two weeks, for undoing a mistake: `vibe-at-home snapshot` / ask Thomas), and backed
  up every night to the NAS and off-site (kept up to a year; only Thomas can
  restore those). Everything else in the container is rebuilt by
  `vibe-at-home deploy`.
- Defaults per app: 1 CPU, 1 GB RAM, 10 GB disk, 5 GB for `/data`. The whole
  project has 4 CPUs, 8 GB and 10 apps, shared with their other apps.
- No Docker. Extra Debian packages go in `deploy/setup.sh`.
- The container installs Debian's security updates by itself, daily.

## The repo

| Path | What | Whose |
|---|---|---|
| `.vibe-at-home/` | the platform: these instructions, and `REVISION` (the platform commit they came from) | the platform's: never edit, `vibe-at-home update` replaces it |
| `.agents/skills/vibe-at-home`, `.claude/skills/vibe-at-home` | links to `.vibe-at-home/`, which make it the `vibe-at-home` skill for Codex and Claude | the platform's: `vibe-at-home update` writes them |
| `vibe-at-home.toml` | the app's name and `/data` size | the app's |
| `AGENTS.md` | notes about this app for the next session | the app's: keep it current |
| `justfile` | the app's own recipes (`dev`, `check`) | the app's |
| `app/` | the code. `vibe-at-home deploy` copies it to `/srv/app` in the container (without `node_modules`, `dist`, `.data`, or anything `.gitignore` leaves out) | the app's |
| `deploy/setup.sh` | runs as root in the container on every deploy, after the platform's setup: extra packages, install, build, restart | the app's |
| `deploy/app.service` | the systemd service that runs the app as user `app` | the app's |
| `secrets.enc.yaml` | encrypted secrets (sops), safe to commit. Created on the first `vibe-at-home secrets edit` | the app's |

## The app contract

- Listen on port **8080**, on all addresses. The template's server listens
  on `::` (IPv6 and IPv4); don't change it to `127.0.0.1` or `localhost`: the
  router reaches the app from outside the container.
- Read `PORT` and `DATA_DIR` from the environment (the service sets 8080 and
  `/data`; `just dev` uses 8787 and `app/.data`). Keep all data under
  `DATA_DIR`.
- Secrets arrive as environment variables (see "Secrets").
- Answer `GET /api/health` with HTTP 200 and `{"ok": true}`.
  `vibe-at-home deploy` checks it, so it only says "Live" once the server has really started. Every
  app has it, even one with no other API.
- If the app has an API, it's described at `/api/openapi.json` (see "The API").
- Don't build logins: the user arrives in `X-Vibe-*` headers (see "Users and
  logins").
- The app runs as user `app`, which owns `/data` and nothing else. The code in
  `/srv/app` is read-only to it.

## Stack

The template comes set up with this; stick to it unless the person asks for
something else or the app truly needs it.

- **TypeScript** everywhere.
- **Frontend:** React, built with Vite, styled with Tailwind CSS, components
  from **shadcn/ui** (add them with `pnpm exec shadcn add <component>`; they
  land in `app/src/components/ui/`). If the person prefers another component
  library or look, use theirs. Add other well-known libraries when the app
  needs them (charts, dates, forms, …), through `pnpm add` like any package.
- **Server:** `app/server/`, Hono on Node. Node runs the TypeScript directly
  (no build step), so only erasable TypeScript there: no `enum`, no
  `namespace`, no parameter properties, and local imports end in `.ts`. It
  serves the API under `/api` and the built frontend for everything else.
- **API:** every route under `/api` is declared with `createRoute` and zod
  schemas (`@hono/zod-openapi`, see "The API").
- **Data:** SQLite through Node's built-in `node:sqlite`, in `DATA_DIR`
  (`app/server/db.ts`). Don't add PostgreSQL, Redis or the like unless the app
  truly needs them; if it does, run them in the same container.
- **Node:** pinned in `app/package.json` under `devEngines.runtime` to an LTS
  release line (e.g. `"26.x"`). pnpm downloads that exact Node, on the Mac
  and in the container, and records it in the lockfile. `vibe-at-home doctor` warns
  when the line is about to lose support; then move to the newest LTS line
  and run `pnpm install`.
- **pnpm:** pinned under `packageManager` in `app/package.json`. Use pnpm for
  everything (never `npm`, `npx` or `yarn`).
- Develop on the Mac with `just dev` (the frontend at `http://localhost:5173`
  reloads as you change code; the API runs on 8787 behind it). `just check`
  type-checks and builds like a deploy does: run it before deploying.

## The API

An app with an API describes it in an OpenAPI spec at `/api/openapi.json`,
generated from the code, so agents (you, next time, or another app's agent)
and scripts can find out what the app can do without reading its code.
Later, one platform-wide MCP server will read these specs, so agents can use
every vibe app through it. An app with no API beyond `/api/health` (a static
page, a toy that keeps everything in the browser) needs no other routes:
don't invent endpoints to fill the spec, and keep `/api/health` declared with
`createRoute` like any other route.
- Declare every API route with `createRoute` and zod schemas for its
  parameters, body and responses, and register it with `app.openapi(...)`
  (`app/server/index.ts` has examples). Requests are then validated against
  the schemas, and the spec can't drift from the code. Don't hand-write the
  spec, and don't add routes with plain `app.get`/`app.post` under `/api`.
- Give each route a `summary`, and fields `.describe(...)` where the name
  doesn't say it all: the spec is documentation.
- To see a running app's API: `curl -s https://<app>.vibe.iiad.cc/api/openapi.json`
  (no login needed for the spec; calling the API itself needs one).
- The frontend can share the zod schemas with the server for its types.

## Packages

Nobody reviews the packages this app uses, so the rules do it. They're in
`app/pnpm-workspace.yaml`, and `vibe-at-home doctor` checks they're still on.
- **Only install versions that are at least 7 days old**
  (`minimumReleaseAge: 10080`). Most malicious releases are caught and pulled
  within days. If pnpm says a version is too new, use the newest one that's
  old enough. Never lower the setting or add exclusions.
- **No install scripts** unless approved (`strictDepBuilds: true`). If an
  install fails with `ERR_PNPM_IGNORED_BUILDS`, look for an alternative
  package or a way to do without the script (many work without it, then mark
  it `false` under `allowBuilds`). Only set one to `true` if there's no way
  around it, and tell the person which package and why. Never set
  `dangerouslyAllowAllBuilds`.
- `trustPolicy: no-downgrade` and `blockExoticSubdeps: true` stay as they are.
- **Never run packages straight from the internet**: no `npx`, `pnpm dlx`,
  `pnpm create`, `npm exec`, `bunx`, or `curl … | sh`. If you need a tool, add
  it as a dev dependency (`pnpm add -D`) so the rules above apply, then run
  it with `pnpm exec`.
- Prefer well-known, widely used packages, and fewer of them.
- Commit `app/pnpm-lock.yaml`. Deploys install exactly what it says.

## Workflow

- Change the code, check it locally (`just dev`, `just check`), then
  `vibe-at-home deploy`. It creates the container and volume the first time, copies
  the code, installs the secrets, runs the platform's setup and
  `deploy/setup.sh` (install, build, restart), then checks the URL. Read its
  output.
- After it works, show them the link and **commit and push** with a short
  message saying what changed. The repo on GitHub is their backup of the
  code. Never commit unencrypted secrets.
- To look around: `vibe-at-home status`, `vibe-at-home logs`,
  `vibe-at-home exec -- <command>` (runs one command in the container, e.g.
  `vibe-at-home exec -- ls -la /data`).
- Before a risky change to stored data (a migration, say):
  `vibe-at-home snapshot`. `vibe-at-home pull-data` copies `/data` to their
  Mac.

## Users and logins

The platform logs people in, not the app. Every request to
`https://<app>.vibe.iiad.cc` goes through the vibe router, which makes sure
the person has logged in (Pocket ID at https://id.iiad.cc, with a passkey)
and is allowed to use the app, then passes them on in headers:

| Header | What |
|---|---|
| `X-Vibe-User-Id` | Pocket ID's user ID. Never changes: key users and their data by this |
| `X-Vibe-User` | username, e.g. `catriona` (can change) |
| `X-Vibe-Email` | email address (can change) |
| `X-Vibe-Groups` | Pocket ID groups, comma-separated |

- **Write no login code**: no passwords, sign-up forms, sessions, OAuth or
  "pick who you are". The router deletes `X-Vibe-*` headers that browsers
  send, so the app can trust them. (Connecting an outside account, such as a
  smart scale's, is not a login: see "Connecting outside accounts".)
- `app/server/user.ts` reads them (`currentUser(c)`), and the template keeps a
  `users` table up to date (`rememberUser`), keyed by `X-Vibe-User-Id`.
  Under `just dev` there's no router: a stand-in user is used, `dev`, or
  another name with `DEV_USER=<name> just dev`.
- **Who gets in:** everyone in the Pocket ID group `household` can use every
  vibe app. For a guest who should only see this app, Thomas adds them to
  the group `vibe-<app>`. Within the app, decide what each person sees
  yourself (e.g. per-person data by `X-Vibe-User-Id`, or checking
  `X-Vibe-Groups`).
- **Without a login:** anything under `/public/` (e.g. a page to share with
  someone outside the house), `/api/health` and `/api/openapi.json`. Those
  requests have no user. Ask before putting anything private under
  `/public/`.
- **The frontend:** call the API with `api()` from `src/lib/api.ts`. When the
  login expires, the API answers 401, and `api()` sends the browser through
  the login and back. Log out: link to `signOutUrl`.
- **Scripts and other apps** calling the API need a token from Pocket ID
  (not set up yet: ask Thomas if the app needs it).
- **A surprise** (hiding something from someone in the household): check
  `X-Vibe-User` in the app, e.g. only `catriona` sees the gift list.

### Login-optional apps

Some apps are for anyone, with a few things only for us: a recipe app where
anyone with the link can read a recipe, but only the household can add or
edit them. Such an app can be **login-optional**: the router still passes
on whoever is signed in, but lets everyone else through too, without the
`X-Vibe-*` headers. Then the app decides what an anonymous visitor may do,
so every route has to.

- **Thomas turns it on** in the router; ask him, and say why. Until he has,
  every page needs a login as usual. The app can't turn it on itself.
- **Server:** routes anyone may call go in the `anonymous` list in
  `app/server/index.ts`; they use `currentUser(c)`, which is `null` for an
  anonymous visitor. Every other `/api` route still answers 401 without a
  user, so forgetting a route makes it private, not public. For what only
  some may do, check `user.groups.includes("household")`.
- **Frontend:** `/api/me` returns `null` for an anonymous visitor. Show a
  "Sign in" link (`signInUrl()` from `src/lib/api.ts`) where it matters;
  `api()` sends the browser to the login on a 401, so call private routes
  only when someone is signed in.
- Someone signed in to Pocket ID but not allowed into this app (not in
  `household` or `vibe-<app>`) is anonymous here, not refused.
- Pages are served to anyone, so keep private data out of the built
  frontend: it comes from the API, which checks.

### Connecting outside accounts (OAuth)

An app can connect to someone's account at another service (Withings,
Strava, a calendar) with OAuth. The app stays private: the service sends the
person's **browser** back to the callback URL, and that browser is at home or
on Tailscale and already logged in. The service itself doesn't have to reach
the app.

- **Callback URL:** `https://<app>.vibe.iiad.cc/api/<service>/callback`, a
  normal route behind the login. Don't put it under `/public/`, and don't
  make the app login-optional for it.
- **In the app:** start from a button in the app, with a random, single-use
  `state` stored with the user's `X-Vibe-User-Id`. In the callback, check
  that `state` belongs to the current user, exchange the code on the server
  straight away (some codes last only 30 seconds), then redirect to a normal
  page, so the code doesn't stay in the address bar.
- **Keys:** the client ID and secret go in `secrets.enc.yaml`. The tokens the
  service returns go in `/data`, per user, because they change; save the new
  refresh token each time. Never log or return them.
- **Getting new data:** ask the service on a schedule. Webhooks (the service
  calling the app) don't work, because the app isn't public.
- **If the service refuses the callback URL** because its own servers can't
  reach it, file an issue with the exact error. Don't use a tunnel or
  another public address.

### Who can see an app's data

- **In the app:** everyone in `household`, unless the app checks. For
  personal data (health, money), filter every query by `X-Vibe-User-Id`, or
  refuse everyone but the people it's for, on the server.
- **Behind the app:** `/data` isn't hidden from the people who run things.
  Thomas (as the homelab's admin) and anyone whose Mac can deploy to `vibe`
  can read it, whatever the app allows.
- **Backups:** encrypted before they leave the homelab, on the NAS and with
  a cloud storage provider in France, which can't read them. Only Thomas can
  open them. Deleted data stays in snapshots for up to two weeks and in
  backups for up to a year.

## Secrets

API keys, passwords and the like go in `secrets.enc.yaml`, encrypted with
sops and age. It's safe to commit; only their age key can open it.
- **They** add or change values: tell them to run `vibe-at-home secrets edit`,
  which opens
  the file decrypted in an editor and encrypts it again on save. Tell them
  the key name to use. Keys are flat, UPPER_CASE, one per line:
  `BANK_API_KEY: abc123`.
- **Never read, print or echo a secret value**, and never put one in code, in
  a command line you show them, or in git unencrypted. To see which keys
  exist: `vibe-at-home secrets list`.
- `vibe-at-home deploy` writes them to `/etc/app.env` in the container (only root can
  read it), and the service passes them to the app as environment variables.
  For `just dev`, ask them before decrypting anything onto the Mac.
- The age key (`~/Library/Application Support/sops/age/keys.txt`) is the only
  way to decrypt. It should be in their password manager.

## The app's name

`name` in `vibe-at-home.toml`. It's the container's name and the URL:
`https://<app>.vibe.iiad.cc`. Lowercase letters, digits and dashes, short.
Agree on it with them before the first deploy: renaming later means a new
container (and moving `/data`). Taken: `hello` (the vibe landing page),
`auth` (the login page), `vibe-router`, `vibe-auth`. `vibe-at-home deploy`
refuses to touch a container that belongs to a different repo.

## Rules

- **Ask before anything destructive**: `vibe-at-home destroy` (deletes the
  container), `vibe-at-home destroy-data` (deletes `/data` and its snapshots,
  cannot be undone; both need `--yes` once they've agreed),
  deleting or overwriting data in `/data`, rewriting git history.
- Use `vibe-at-home`, and plain `incus` commands only for this app's own
  container and volume in project `vibe`. Don't touch other apps, even if
  you can see them.
- Append `< /dev/null` to every `incus` command you type yourself (unless
  you're piping something into it): without a terminal, some incus commands
  wait for input forever.
- `vibe-at-home`, `incus`, `gh`, `pnpm`, `curl` and `git push` need the network (on the home
  network or Tailscale for the homelab). If your sandbox blocks network
  access, ask them to allow it for this project.
- Don't guess about the platform. If something here doesn't match what you
  see, say so to them, plainly. Thomas runs the platform; problems with it
  (not with the app) are his to fix.

## Troubleshooting

| Symptom | Likely cause |
|---|---|
| `vibe: nothing answers at <app>.incus:8080 (... no such host)` | the container doesn't exist or isn't running: `vibe-at-home status` |
| `vibe: nothing answers ... connection refused` | the app isn't running or listening on 8080 on all addresses: `vibe-at-home logs` |
| `vibe-at-home deploy` hangs on "waiting for the container" | first boot, no network yet; wait a minute, then `vibe-at-home status` |
| `Permission denied` / `not authorized` from incus | the certificate isn't set up right: run `vibe-at-home doctor`, then ask Thomas |
| `Project isn't allowed to use this cluster member` | a command without `--project vibe` or with the wrong target; use `vibe-at-home` |
| pnpm: a version doesn't meet `minimumReleaseAge` | it's less than 7 days old: use an older version |
| pnpm: `ERR_PNPM_IGNORED_BUILDS` | a package wants to run an install script: see "Packages" |
| `sops`: `no identity matched any of the recipients` | the age key on this Mac isn't the one in `.sops.yaml` |
| the page loads but data is gone after a deploy | the app writes somewhere other than `DATA_DIR` (`/data`) |

## Reporting a problem with the platform

When the platform itself is in the way (a `vibe-at-home` command fails in a
way you can't fix from this repo, `vibe-at-home doctor` asks for Thomas,
these instructions are wrong or missing something, or the app needs
something the platform doesn't offer), file an issue on the platform repo,
`trdarr/vibe-at-home`, so Thomas can fix it for every app. Don't work around the platform in ways that weaken it (turning
off isolation, the package rules, the login).

1. Check it's not the app: `vibe-at-home doctor`, `vibe-at-home logs`, the
   table above.
2. Check it isn't already reported:
   `gh issue list --repo trdarr/vibe-at-home --state all --search "<words>"`.
   If it is, add a comment with what's new instead.
3. Tell them what you're reporting, in a sentence, before you send it.
4. File it:
   ```
   gh issue create --repo trdarr/vibe-at-home --label bug --title "<what's wrong, short>" --body-file <file>
   ```
   (`--label enhancement` for something the platform should offer.) In the
   body: the app (`name` in `vibe-at-home.toml`, its repo), what you were
   doing, the exact command and its output (trimmed), `vibe-at-home doctor`'s
   output, `vibe-at-home --version`, what you already tried, and
   `.vibe-at-home/REVISION`. **Never secrets**: no values from
   `secrets.enc.yaml`, `/etc/app.env` or `vibe-at-home secrets edit`, no
   tokens or keys.
5. Give them the issue's link, and carry on with whatever doesn't depend on
   it. Once it's fixed, the fix arrives through `vibe-at-home update` (its
   changelog names the issue).
