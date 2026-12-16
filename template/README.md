# vibe-template

Template for household apps on the homelab's **vibe** platform: each app is
one container, live at `https://<app>.vibe.iiad.cc` (home network and
Tailscale only). New apps are created from it with "Use this template" (or
`gh repo create <name> --private --template trdarr/vibe-template --clone`).

**Start at <https://vibe.iiad.cc>**: how to set up your Mac and get going
with your coding agent.

- For the agent: [AGENTS.md](AGENTS.md), which points to
  [.vibe/platform.md](.vibe/platform.md).
- `.vibe/` is the platform's: app repos get updates with `just vibe-update`.
  Bump `.vibe/VERSION` and add a `.vibe/CHANGELOG.md` entry with every change
  to it, or existing apps won't notice.
- For people: `just` lists what you can run; `just doctor` checks your setup.
