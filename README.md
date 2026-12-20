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
- Two agent skills: `vibe-at-home` (in the template:
  [`template/.vibe-at-home/SKILL.md`](template/.vibe-at-home/SKILL.md)) for
  building household apps from the template, in plain language, with Codex
  or Claude; and [`vibe-at-home-pro`](plugins/vibe-at-home-pro) (a Claude
  plugin) for deploying an existing repo of any stack.
- [`Formula/`](Formula): the Homebrew tap.

## Install

```bash
brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home
brew trust --formula trdarr/vibe-at-home/vibe-at-home
brew install vibe-at-home
```

It uses the `incus` CLI's login (a remote called `homelab`), so `incus
remote add homelab <token>` first. Then `vibe-at-home doctor`.

The skills:

```bash
# vibe-at-home, for Codex and Claude (in ~/.agents/skills, linked from ~/.claude/skills)
vibe-at-home install-skill
# vibe-at-home-pro, for Claude
claude plugin marketplace add trdarr/vibe-at-home
claude plugin install vibe-at-home-pro@vibe-at-home
```

App repos made from the template carry the `vibe-at-home` skill themselves
(`.agents/skills/` and `.claude/skills/` link to `.vibe-at-home/`).

## Changing the platform

[AGENTS.md](AGENTS.md).
