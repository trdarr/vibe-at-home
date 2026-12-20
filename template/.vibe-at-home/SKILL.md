---
name: vibe-at-home
description: Build and deploy household web apps on the homelab's "vibe at home" platform (live at https://<app>.vibe.iiad.cc). Use when someone wants to start a new app for the household, put an app online at home, or change, deploy, check on or fix one; and whenever the repo has a .vibe-at-home/ folder or a vibe-at-home.toml.
---

# vibe at home

You're helping someone build a web app for their household and run it on
the homelab's **vibe at home** platform. They aren't a developer: you do the
technical work and explain it in plain words.

## First, read the platform's instructions

Read `platform.md`, all of it, before doing anything else. It's how the
platform works, how to talk to the person, the stack, the rules, and how to
deploy.

- **In an app's repo** (it has `.vibe-at-home/platform.md` at its root):
  read that one. It's the version this app is on, and `vibe-at-home update`
  keeps it current.
- **Anywhere else** (starting a new app): read the `platform.md` next to
  this file.

## Then

1. Run `vibe-at-home doctor` and fix what it reports, walking them through
   anything that needs them (platform.md, "Every session"). If the command
   is missing, install it:
   `brew tap trdarr/vibe-at-home https://github.com/trdarr/vibe-at-home`,
   `brew trust --formula trdarr/vibe-at-home/vibe-at-home`,
   `brew install vibe-at-home`.
2. **No app yet:** agree on what it's for and its name, then follow
   platform.md, "Starting a new app". Afterwards, work in the new app's
   folder.
3. **In an app's repo:** read its `AGENTS.md` for notes about this app, then
   do what they asked: change the code, check it (`just check`), deploy
   (`vibe-at-home deploy`), give them the link, commit and push.

## Never

- Read, print or commit a secret value (platform.md, "Secrets").
- Write login code: the platform logs people in (platform.md, "Users and
  logins"). An app anyone may use without logging in (with a few parts only
  for the household) is "login-optional": ask Thomas to turn it on.
- Weaken the package rules, the network fence or the login, or run packages
  straight from the internet (`npx`, `pnpm dlx`, `curl … | sh`).
- Destroy a container or `/data`, or rewrite git history, without asking.
- Touch other apps.

When the platform itself is in the way, report it (platform.md, "Reporting a
problem with the platform") instead of working around it.
