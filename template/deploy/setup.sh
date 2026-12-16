#!/bin/bash
# The app's part of the container setup. Runs as root on every `just deploy`,
# after the code is copied to /srv/app and the platform's .vibe/setup.sh has
# run (system updates, the `app` user, pnpm). Must be safe to run again.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive CI=true

# Extra Debian packages the app needs (https://packages.debian.org, "trixie").
PACKAGES=()

missing=()
for p in "${PACKAGES[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing+=("$p")
done
if ((${#missing[@]})); then
  apt-get update -q
  apt-get install -yq --no-install-recommends "${missing[@]}"
fi

# Install exactly what the lockfile says (Node included), then build. The
# store lives outside /root so the app user can read what's linked from it.
cd /srv/app
pnpm install --frozen-lockfile --store-dir /var/cache/pnpm-store
pnpm run build
chown -R root:root /srv/app

install -m 0644 /opt/vibe/deploy/app.service /etc/systemd/system/app.service
systemctl daemon-reload
systemctl enable --quiet app
systemctl restart app
