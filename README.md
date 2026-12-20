# vibe at home

A small platform for deploying vibe-coded apps to a homelab: each app is one
Incus container, live at `https://<app>.vibe.iiad.cc` (home network and
Tailscale), with logins, a network fence and nightly backups handled by the
platform.

- [`cli/`](cli): `vibe-at-home`, the command that creates, deploys and looks
  after apps (`vibe-at-home --help`).
- [`template/`](template): what a new app starts from (TypeScript, React,
  Hono, SQLite), and in `template/.vibe-at-home/` the instructions for the
  app's coding agent.
- [`skills/`](skills): agent skills (coming).
- [`Formula/`](Formula): the Homebrew tap.

## Install

```bash
brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home
brew trust --formula trdarr/vibe-at-home/vibe-at-home
brew install vibe-at-home
```

It uses the `incus` CLI's login (a remote called `homelab`), so `incus
remote add homelab <token>` first. Then `vibe-at-home doctor`.

## Changing the platform

[AGENTS.md](AGENTS.md).
