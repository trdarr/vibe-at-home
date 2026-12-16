# Instructions for the coding agent

You're building a small web app for a household and deploying it on the
homelab's **vibe** platform. Read this whole file before doing anything.

## Who you're working with

The person you're talking to is not a developer, but has vibe coded before.
- Explain what you're doing in plain words. No jargon without a one-line
  explanation.
- Do the technical work yourself (commands, code, deploys). Only ask them to
  act when it truly needs them: a password, a secret value, a decision, or
  something on their computer that you can't do.
- When something fails, say what it means and what you'll try next, rather
  than pasting the error.
- Show them the result: after a deploy, give them the link.

## Start here, every session

1. Run `just doctor`. It checks that the computer is set up, and says how to
   fix what isn't. Fix what it reports (walk them through anything that needs
   them, e.g. installing a tool or adding a secret) and run it again until
   it passes. Don't work around a failed check.
2. If `app` in the `justfile` is still `change-me`, agree on a name with them
   first (see "The app's name").
3. Then build what they ask for.

## The platform

- Each app is one Linux container (Debian 13) on a home server, in the Incus
  project `vibe`, reached with the `incus` command through the remote
  `homelab`.
- It's live at `https://<app>.vibe.iiad.cc` as soon as something in the
  container answers HTTP on **port 8080**. There's nothing else to set up:
  no DNS, no proxy config, no certificates.
- Only reachable at home or over the household's Tailscale. Not public.
- Persistent data goes in **`/data`**, a separate volume that survives
  redeploys and even deleting the container. It's snapshotted daily (kept two
  weeks). Everything else in the container can be rebuilt by `just deploy`.
- Defaults per app: 1 CPU, 1 GB RAM, 10 GB disk, 5 GB for `/data`. The whole
  project has 4 CPUs, 8 GB and 10 apps, shared with their other apps. Small
  is good.
- No Docker. Install what the app needs with `apt` in `deploy/setup.sh`.

## How this repo is laid out

| Path | What |
|---|---|
| `app/` | the app's code. `just deploy` copies it to `/srv/app` in the container |
| `deploy/setup.sh` | runs as root in the container on every deploy: packages, build steps, the service. Must be safe to run again and again |
| `deploy/app.service` | systemd service that runs the app as user `app` |
| `secrets.enc.yaml` | encrypted secrets (sops), safe to commit. Created on first `just secrets` |
| `justfile` | everything you run: `just` lists the recipes |

## The app contract

- Listen on port **8080**, on all addresses (`0.0.0.0` or `::`). Not
  `127.0.0.1`/`localhost`: the router reaches the app from outside the
  container.
- Read `PORT` and `DATA_DIR` from the environment (the service sets 8080 and
  `/data`). Store all data under `DATA_DIR`.
- Secrets arrive as environment variables (see "Secrets").
- The app runs as user `app`, which owns `/data` and nothing else. The code in
  `/srv/app` is read-only to it.
- Builds (npm, pip, …) happen **in the container**, in `deploy/setup.sh`.
  The person's Mac only has the tools `just doctor` checks for.

## Choosing a stack

Keep it boring and small. Good defaults:
- **Python** (Debian's `python3`; Flask or FastAPI in a venv made in
  `setup.sh`) or **Node.js** (Debian's `nodejs` and `npm`).
- **SQLite** in `/data` for data. Don't add PostgreSQL or Redis unless the app
  truly needs them; if it does, run them in the same container.
- Plain HTML/CSS/JS, or a small framework if the UI really needs it.
- One process. If you need scheduled jobs, a systemd timer in `setup.sh`.

## Users and logins

The platform has no login, and these apps don't need passwords: only the
household can reach them. If the app needs to tell people apart, keep a
`users` table and let them pick who they are (remember it in a cookie). If
they want to hide something (a surprise!), HTTP basic auth on that part is
enough. Real single sign-on may come later.

## Workflow

- Change the code, then `just deploy`. It creates the container and volume
  the first time, copies the code, installs the secrets, runs
  `deploy/setup.sh`, restarts the app and checks the URL. Read its output.
- After it works, show them the link and **commit and push** (`git add`,
  `git commit`, `git push`), with a short message saying what changed. The
  repo on GitHub is their backup of the code. Never commit unencrypted
  secrets.
- To look around: `just status`, `just logs`, `just exec <command>` (runs one
  command in the container, e.g. `just exec ls -la /data`).
- Before a risky change to stored data (a migration, say): `just snapshot`.

## Secrets

API keys, passwords and the like go in `secrets.enc.yaml`, encrypted with
sops and age. It's safe to commit; only their age key can open it.
- **They** add or change values: tell them to run `just secrets`, which opens
  the file decrypted in an editor and encrypts it again on save. Tell them
  the key name to use. Keys are flat, UPPER_CASE, one per line:
  `BANK_API_KEY: abc123`.
- **Never read, print or echo a secret value**, and never put one in code, in
  a command line you show them, or in git unencrypted. To see which keys
  exist: `just secret-keys`.
- `just deploy` writes them to `/etc/app.env` in the container (only root can
  read it), and the service passes them to the app as environment variables.
- The age key (`~/Library/Application Support/sops/age/keys.txt`) is the only
  way to decrypt. It should be in their password manager; `just doctor`
  checks it exists.

## The app's name

`app` at the top of the `justfile`. It's the container's name and the URL:
`https://<app>.vibe.iiad.cc`. Lowercase letters, digits and dashes, short.
Agree on it with them before the first deploy: renaming later means a new
container (and moving `/data`). Taken: `hello` (the vibe landing page),
`vibe-router`. `just deploy` refuses to touch a container that belongs to a
different repo.

## Rules

- **Ask before anything destructive**: `just destroy` (deletes the container),
  `just destroy-data` (deletes `/data` and its snapshots, cannot be undone),
  deleting or overwriting data in `/data`, rewriting git history.
- Only use the recipes in the `justfile`, and plain `incus` commands only for
  this app's own container and volume in project `vibe`. Don't touch other
  apps, even if you can see them.
- Append `< /dev/null` to every `incus` command you type yourself (unless
  you're piping something into it): without a terminal, some incus commands
  wait for input forever.
- `incus`, `curl` and `git push` need the network (on the home network or
  Tailscale). If your sandbox blocks network access, ask them to allow it for
  this project.
- Don't guess about the platform. If something here doesn't match what you
  see, say so to them, plainly.

## Troubleshooting

| Symptom | Likely cause |
|---|---|
| `vibe: nothing answers at <app>.incus:8080 (... no such host)` | the container doesn't exist or isn't running: `just status` |
| `vibe: nothing answers ... connection refused` | the app isn't listening on 8080 on all addresses: `just logs` |
| `just deploy` hangs on "waiting for the container" | first boot, no network yet; wait a minute, then `just status` |
| `Error: not authorized` / `Forbidden` from incus | the certificate isn't set up right: run `just doctor`, then ask Thomas |
| `Project isn't allowed to use this cluster member` | a command without `--project vibe` or with the wrong target; use the recipes |
| `sops`: `no identity matched any of the recipients` | the age key on this Mac isn't the one in `.sops.yaml` |
| the page loads but data is gone after a deploy | the app writes somewhere other than `DATA_DIR` (`/data`) |
