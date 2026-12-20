# Maintaining vibe at home

This repo is the **vibe at home** platform: everything an app repo uses,
kept in one place so nothing has to be kept in sync. You're changing the
platform here, not building an app.

| Path | What |
|---|---|
| `cli/` | `vibe-at-home`, the Rust CLI: doctor, new, update, deploy, logs, … It talks to the Incus REST API with the incus CLI's own login. |
| `template/` | what `vibe-at-home new` copies into a new app repo. `template/.vibe-at-home/` is the platform's part of every app repo. |
| `template/.vibe-at-home/SKILL.md` | the `vibe-at-home` skill (Catriona's, Codex or Claude): `.vibe-at-home/` is the skill folder, `platform.md` its reference. App repos link it from `.agents/skills/` (Codex) and `.claude/skills/` (Claude); `vibe-at-home install-skill` copies it to `~/.agents/skills/` (linked from `~/.claude/skills/`) to start new apps |
| `.claude-plugin/marketplace.json`, `plugins/vibe-at-home-pro/` | the Claude plugin marketplace and the `vibe-at-home-pro` skill (Thomas's: any stack, `[deploy]` in `vibe-at-home.toml`). Its `platform.md` is a link to the template's, copied in when the plugin is installed |
| `Formula/` | the Homebrew tap: `brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home` (written by the release workflow) |

The platform side on the homelab (the Incus project, the router, Caddy, the
authorization scriptlet) lives in the homelab repo (`vibe.tf`,
docs/vibe.md), not here.

## What reaches existing apps, and how

App repos start as a copy of `template/`, and from then on only
`.vibe-at-home/` is kept in step: each app's `vibe-at-home doctor` compares
its `.vibe-at-home/REVISION` with the latest commit here that changed
`template/.vibe-at-home/`, and `vibe-at-home update` copies that folder from
that commit and prints the messages of every such commit since the app's
revision. Those messages are the only changelog, and the agent in each app
reads them and acts on them.

| You change | New apps get it | Existing apps get it |
|---|---|---|
| `template/.vibe-at-home/` (the agent's instructions) | yes | yes, on their next `vibe-at-home update` |
| `cli/` (deploy, doctor, the container's base setup in `cli/src/container-setup.sh`) | yes | yes, once they `brew upgrade vibe-at-home` after a release |
| the links `template/.agents/skills/vibe-at-home`, `template/.claude/skills/vibe-at-home` | yes | yes, `vibe-at-home update` writes them (0.2.0 on) |
| anything else in `template/` (`app/`, `deploy/`, `justfile`, `AGENTS.md`, `.sops.yaml`, …) | yes | **no**: those files are the app's now |
| `plugins/vibe-at-home-pro/` | | Thomas's Claude, on `claude plugin marketplace update vibe-at-home` (no `version` in plugin.json: every commit is a new version) |

The home-folder copy of the `vibe-at-home` skill updates with `vibe-at-home
install-skill`; `vibe-at-home doctor` warns when it's out of date.

So when existing apps should also change one of their own files, the commit
must touch `template/.vibe-at-home/` (usually `platform.md`, which should
describe the new way anyway) and say in its message exactly what to change.
Otherwise no app ever hears about it.

Apps not made from the template describe themselves with `[deploy]` in
`vibe-at-home.toml` (source, packages, build, start, health) and have no
`.vibe-at-home/`: deploy writes their `deploy/setup.sh` and `app.service`
from it (`cli/src/deploy-setup.sh`, `deploy-app.service`). Changes to those
reach them with the CLI, so keep them working the same way.

The CLI must keep working with every app's files as they are: apps update
`.vibe-at-home/` and the CLI at different times. When a CLI change needs app
changes, keep the old behavior working until the apps have moved.

## Commit messages

Every commit that touches `template/.vibe-at-home/` is a changelog entry for
agents in app repos that know nothing about this conversation. Write it for
them:

```
<What changed, in one line>

<Why, and what it means for an app, in a few plain sentences.>

apps: <one concrete action per line, if any: which file, what to change,
how to check it worked>
apps: <...>
```

- **One logical change per commit.** Each message stands alone.
- **`apps:` lines** are instructions the app's agent follows after
  `vibe-at-home update`. Make them specific enough to do without guessing
  ("in deploy/setup.sh, replace `pnpm run build` with `pnpm run build:all`;
  then vibe-at-home deploy"), and safe for apps that have drifted from the
  template ("if app/server/index.ts still has X, …"). Leave them out when
  apps need to do nothing beyond the update itself.
- Say when an app has to redeploy for the change to take effect.
- Never break existing apps without an `apps:` path to fix them.

## Issues

Apps' agents report platform problems as issues on this repo (platform.md,
"Reporting a problem with the platform"). Start with
`gh issue list --repo trdarr/vibe-at-home`. Fix the platform, not just the
reporter's app; when the fix needs app changes, say so in an `apps:` line.
Close the issue from the commit (`Fixes trdarr/vibe-at-home#<n>` as the
last line before the trailers), so the changelog that `vibe-at-home update`
prints points back at it.

## Testing a change

- `cargo build` (or `cargo run --`) in the repo root. `cargo clippy` should be
  clean.
- `VIBE_AT_HOME_SOURCE=<path to this checkout>` makes `new`, `update` and
  `doctor` read the template and the changelog from the local checkout's
  commits instead of GitHub, so a change can be tried before it's pushed.
- End to end: `vibe-at-home new <throwaway> --dir <scratch folder>` with that
  variable set, then `doctor`, `deploy`, check the URL, and finally
  `destroy --yes` and `destroy-data --yes` (ask first). For anything
  involving permissions, test as a client certificate restricted to project
  `vibe`, the way Catriona connects (the homelab repo's docs/vibe.md says
  how).

## Rules

- Never commit `template/.vibe-at-home/REVISION`: it's written in app repos
  only.
- Keep `template/.vibe-at-home/platform.md` and the CLI saying the same
  thing, and keep the landing page (repo `trdarr/vibe-hello`, its setup steps
  and prompt) in line with what `vibe-at-home doctor` checks.
- Shell out only to the tools a person already has for other reasons (git,
  sops, incus for a terminal); no shell scripts on the Mac.
