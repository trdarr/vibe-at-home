#!/bin/bash
# Runs as root inside the container on every `just deploy`, after the code is
# copied to /srv/app. It must be safe to run again and again.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

# Debian packages the app needs (https://packages.debian.org, "trixie").
PACKAGES=(python3)

missing=()
for p in "${PACKAGES[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing+=("$p")
done
if ((${#missing[@]})); then
  apt-get update -q
  apt-get install -yq --no-install-recommends "${missing[@]}"
fi

# The app runs as `app`, which owns /data and nothing else.
id app >/dev/null 2>&1 || useradd --system --home-dir /data --shell /usr/sbin/nologin app
chown app:app /data
chown -R root:root /srv/app

# Build steps go here, e.g.
#   python3 -m venv /opt/venv && /opt/venv/bin/pip install -q -r /srv/app/requirements.txt
#   cd /srv/app && npm ci --omit=dev
# (and point ExecStart in app.service at /opt/venv/bin/python, node, ...)

install -m 0644 /opt/vibe/deploy/app.service /etc/systemd/system/app.service
systemctl daemon-reload
systemctl enable --quiet app
systemctl restart app
