# Maintaining the platform

Read this only when the repo you're in **is** `trdarr/vibe-template` (its
`origin` is that repo): then you're changing the platform, not building an
app. In an app repo, ignore this file.

## What reaches existing apps, and how

App repos start as a copy of this repo, and from then on only `.vibe/` is
kept in step: each app's `just doctor` compares its `.vibe/REVISION` with the
latest commit here that changed `.vibe/`, and `just vibe-update` copies
`.vibe/` from that commit and prints the messages of every `.vibe/` commit
since the app's revision. Those messages are the only changelog, and the
agent in each app reads them and acts on them.

| You change | New apps get it | Existing apps get it |
|---|---|---|
| `.vibe/` (instructions, recipes, base setup) | yes | yes, on their next `just vibe-update` |
| anything else (`app/`, `deploy/`, `justfile`, `AGENTS.md`, `.sops.yaml`, …) | yes | **no**: those files are the app's now |

So when existing apps should also change one of their own files, the commit
must touch `.vibe/` (usually `platform.md`, which should describe the new
way anyway) and say in its message exactly what to change. Otherwise no app
ever hears about it.

## Commit messages

Every commit that touches `.vibe/` is a changelog entry for agents in app
repos that know nothing about this conversation. Write it for them:

```
<What changed, in one line>

<Why, and what it means for an app, in a few plain sentences.>

apps: <one concrete action per line, if any: which file, what to change,
how to check it worked>
apps: <...>
```

- **One logical change per commit.** Each message stands alone.
- **`apps:` lines** are instructions the app's agent follows after
  `just vibe-update`. Make them specific enough to do without guessing
  ("in deploy/setup.sh, replace `pnpm run build` with `pnpm run build:all`;
  then just deploy"), and safe for apps that have drifted from the template
  ("if app/server/index.ts still has X, …"). Leave them out when apps need
  to do nothing beyond the update itself.
- Say when an app has to redeploy (`just deploy`) for the change to take
  effect, e.g. a change to `.vibe/setup.sh`.
- Never break existing apps without an `apps:` path to fix them.

## Issues

Apps' agents report platform problems as issues on this repo (platform.md,
"Reporting a problem with the platform"). Start with
`gh issue list --repo trdarr/vibe-template`. Fix the platform, not just the
reporter's app; when the fix needs app changes, say so in an `apps:` line.
Close the issue from the commit (`Fixes trdarr/vibe-template#<n>` as the
last line before the trailers), so the changelog that `just vibe-update`
prints points back at it.

## Rules

- Never commit `.vibe/REVISION` here: it's written in app repos only.
- Keep `.vibe/platform.md` and the recipes in `.vibe/vibe.just` saying the
  same thing, and keep the landing page (repo `trdarr/vibe-hello`, its
  setup steps and prompt) in line with what `just doctor` checks.
- Test a change before pushing it: copy the repo to a scratch folder, set
  `app` to a throwaway name, run `just doctor` and `just deploy`, check the
  URL, then `just destroy` and `just destroy-data` (ask first). For anything
  involving permissions, test as a client certificate restricted to project
  `vibe`, the way Catriona connects (the homelab repo's docs/vibe.md says
  how).
- The platform side (the Incus project, the router, Caddy, the
  authorization scriptlet) lives in the homelab repo (`vibe.tf`,
  docs/vibe.md), not here.
