---
name: vibe-at-home-pro
description: Deploy an existing repo of any stack to the homelab's vibe at home platform (https://<app>.vibe.iiad.cc), by working out its build and start commands and writing a vibe-at-home.toml; or start a new project there, asking the technical decisions. For Thomas, who runs the platform. Use when asked to put a repo or project "on vibe", "on vibe at home", or "on the homelab as a vibe app".
---

# vibe at home, pro

You're working with Thomas, who built and runs the platform. He's a
developer: be technical and brief, and ask him the decisions (not the
household-friendly defaults the `vibe-at-home` skill makes for Catriona).

The platform's reference is [platform.md](platform.md). It's written for
apps made from the template, with a non-developer: the parts on the
platform, the app contract, logins, secrets, the rules and troubleshooting
apply to every app; the parts on the stack, pnpm and how to talk to the
person don't.

## The contract, for any stack

- One Debian 13 container per app in Incus project `vibe` on homelab1 (no
  Docker). Defaults 1 CPU, 1 GiB RAM, 10 GiB root; a `/data` volume.
- Live at `https://<name>.vibe.iiad.cc` once something answers HTTP on
  **port 8080 on all addresses** (not 127.0.0.1: the router comes from
  outside). LAN and tailnet only.
- The app runs as user `app` under systemd, in `/srv/app`, which it can
  read but not write. It writes only to `/data` (`DATA_DIR`), which
  survives redeploys and is snapshotted daily and backed up nightly.
- Environment: `PORT=8080`, `DATA_DIR=/data`, plus the secrets from
  `secrets.enc.yaml` (sops + age, flat `KEY: value`).
- Logins are the router's: every request needs a Pocket ID login and
  arrives with `X-Vibe-User-Id`, `X-Vibe-User`, `X-Vibe-Email`,
  `X-Vibe-Groups`. No login needed for `/public/*`, `/api/health`,
  `/api/openapi.json`. An app with its own login keeps working, behind this
  one.
- The network fence: the internet, nothing at home (no LAN, no tailnet, no
  `*.iiad.cc`, no other vibe apps).

## Deploying an existing repo

1. `vibe-at-home doctor` in the repo (install the CLI if it's missing: brew
   tap, `brew trust --formula trdarr/vibe-at-home/vibe-at-home`, install).
   Without a `vibe-at-home.toml` it checks only the Mac and the homelab.
2. Work out, from the repo itself (README, manifests, lockfiles, Dockerfile,
   Procfile, CI): the language and toolchain version, how it installs and
   builds, the command that runs the server, how it's told its port and
   listen address, where it writes data, what it needs besides itself
   (database, Redis, an API key), and a health URL if it has one.
3. Propose the mapping to Thomas in one short table, and wait for his OK:
   the name, each `[deploy]` key below, `data_size`, the secrets it needs,
   and any change the code needs (see "Fitting the app"). Name collisions:
   `vibe-at-home status` shows whether the name is taken.
4. Write `vibe-at-home.toml`. **Add nothing else** to the repo, except
   `.sops.yaml` if the app needs secrets (Thomas's age public key:
   `age-keygen -y ~/Library/Application\ Support/sops/age/keys.txt`); he
   adds the values with `vibe-at-home secrets edit`.
5. `vibe-at-home deploy`, then give him the link. When it fails, read
   `vibe-at-home logs`, fix the toml (or ask about a code change), deploy
   again.
6. Commit only if he asks.

### vibe-at-home.toml

```toml
name = "myapp"            # container name and https://myapp.vibe.iiad.cc
data_size = "5GiB"        # /data; can grow later, not shrink

[deploy]
source = "."              # folder copied to /srv/app (default: the repo root)
packages = ["python3-venv"]  # Debian 13 packages, installed before the build
build = """
python3 -m venv .venv
.venv/bin/pip install -r requirements.txt
"""                       # bash, as root, in /srv/app, on every deploy (set -euxo pipefail)
start = ".venv/bin/gunicorn -b [::]:$PORT app:app"  # bash, as `app`, in /srv/app
health = "/healthz"       # must answer 2xx; without it, any HTTP answer on 8080 will do
```

- Without `[deploy]`, the CLI expects the template's shape (`app/`,
  `deploy/setup.sh`). With it, the CLI writes the equivalent `deploy/`
  itself; the container doesn't know the difference.
- What's copied: the source folder, minus `.gitignore`d files, `.git`,
  `node_modules`, `dist`, `.data`. So the build runs in the container, from
  source.
- `curl`, `ca-certificates` and pnpm are always there. Debian 13's own
  toolchains are a fine default (`python3`, `golang-go`, `rustc`/`cargo`,
  `nodejs`): check the version against what the repo needs
  (`vibe-at-home exec -- apt-cache policy <package>` once the container
  exists). For a Node app, pnpm with `devEngines.runtime` in package.json
  pins Node itself. If the repo needs a toolchain Debian doesn't have,
  install a pinned release with its checksum in `build`, the way the
  platform installs pnpm (`cli/src/container-setup.sh` in
  trdarr/vibe-at-home); no `curl | sh`.
- A build that produces a binary: build it in `build`, run it in `start`
  (e.g. `cargo build --release --locked`, then `start =
  "target/release/myapp"`). Build caches live under `/root` and persist
  between deploys.
- A database server (PostgreSQL, Redis) goes in the same container:
  `packages`, plus its data under `/data` and starting it from `build`.
  Ask first: SQLite in `/data` is the platform's default.

### Fitting the app

Prefer configuring through `start` (flags, environment) to changing code.
Code changes Thomas has to agree to, one by one:
- It listens on a fixed port or on localhost only: make it read `PORT` and
  listen on all addresses. Usually a flag or variable is enough. Use
  `0.0.0.0`, not `::`, for Python's asyncio servers (uvicorn, hypercorn):
  asyncio makes `::` IPv6-only, and the router comes over IPv4 (deploy's
  check catches it: "nothing answers").
- It writes next to its code or to a fixed path: make it write under
  `DATA_DIR`.
- It has its own login: keep it, or trust the `X-Vibe-*` headers instead
  (his call).

## A new project

Ask Thomas the decisions `/vibe-at-home` would make for Catriona, with the
template's choice as the default to accept:
- **Start from the template** (`vibe-at-home new`: TypeScript, React + Vite
  + Tailwind + shadcn/ui, Hono on Node, SQLite via `node:sqlite`, OpenAPI at
  `/api/openapi.json`, pnpm with the supply-chain rules), or a stack of his
  choice described by `[deploy]`? If not the template: language, framework,
  storage, package manager.
- The name, the repo (private or public; SHA-256 like the platform's:
  `gh repo create <name> --private --hash-algorithm sha256 --clone`).
- Secrets it needs, and who should use it (the household, or guests too).

With the template, follow platform.md, "Starting a new app" (but be
technical with him). Otherwise build it, then deploy it as above.

## Rules

- Never read, print or commit a secret value; pipe them.
- Ask before `vibe-at-home destroy` or `destroy-data` (`--yes` once he's
  agreed), and before deleting anything in `/data`.
- Don't touch Catriona's apps, or any container this repo didn't create
  (the CLI refuses another repo's container; don't work around it).
- Append `< /dev/null` to `incus` commands typed by hand; prefer
  `vibe-at-home`.
- Platform bugs and gaps go to `trdarr/vibe-at-home` (issues), or get fixed
  there: its `AGENTS.md` says how.

## Login-optional

An app whose visitors mostly don't log in (shared links, a public page with
an admin part): the router passes signed-in users on with `X-Vibe-*` and
everyone else without (platform.md, "Login-optional apps", says what the
app must do). Turn it on in the homelab repo
(`~/Development/trdarr/homelab`): add `<app>.vibe.iiad.cc` to the
`@optional host` line in `apps/vibe-router/Caddyfile`, then `just
vibe-router-reload` (pushes what tofu would; Thomas commits). Check:
`curl https://<app>.vibe.iiad.cc/api/me` answers `null`, not the router's
401. A non-template app reads the same headers itself, and links to
`https://auth.vibe.iiad.cc/oauth2/start?rd=<url>` to sign in.

## Not here yet

These are planned (homelab repo, docs/roadmap.md, "Plan: vibe at home"):
- **Who gets in** (step 6): guest groups `vibe-<app>` in Pocket ID. Until
  then, Thomas adds guests by hand in Pocket ID (the group, and the group
  on the `vibe` client).
- **Publishing to the internet** (step 5): every app is home-only.
