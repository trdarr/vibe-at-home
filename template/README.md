# vibe-template

Template for household apps on the homelab's **vibe** platform: each app is
one container, live at `https://<app>.vibe.iiad.cc` (home network and
Tailscale only). New apps are created from it with "Use this template" (or
`gh repo create <name> --private --template trdarr/vibe-template --clone`).

**Start at <https://vibe.iiad.cc>**: how to set up your Mac and get going
with your coding agent.

- For the agent: [AGENTS.md](AGENTS.md), which points to
  [.vibe/platform.md](.vibe/platform.md).
- `.vibe/` is the platform's. App repos record the template commit their
  copy came from in `.vibe/REVISION`; `just doctor` compares it with the
  template's latest commit that changed `.vibe/`, and `just vibe-update`
  brings in the new files and prints the messages of those commits. **Those
  commit messages are the changelog**: when apps need to change something
  too, say so in the message (e.g. "apps: rename X to Y in deploy/setup.sh").
  How to write them, and what does and doesn't reach existing apps:
  [.vibe/maintaining.md](.vibe/maintaining.md). Agents working on this repo
  are pointed there by `AGENTS.md`.
- For people: `just` lists what you can run; `just doctor` checks your setup.
