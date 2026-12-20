#!/bin/bash
# deploy/setup.sh for an app described by [deploy] in vibe-at-home.toml,
# written by vibe-at-home (it isn't in the app's repo). Runs as root on
# every deploy, after the code is copied to /srv/app and the platform's
# setup has run. Safe to run again.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive CI=true
here=/opt/vibe/deploy

# [deploy] packages
mapfile -t packages < <(grep -v '^$' "$here/packages" || true)
missing=()
for p in "${packages[@]}"; do
  dpkg-query -W -f='${Status}' "$p" 2>/dev/null | grep -q 'ok installed' || missing+=("$p")
done
if ((${#missing[@]})); then
  apt-get update -q
  apt-get install -yq --no-install-recommends "${missing[@]}"
fi

# [deploy] build
if [[ -f "$here/build.sh" ]]; then
  echo "+ build"
  bash "$here/build.sh"
fi
chown -R root:root /srv/app

install -m 0644 "$here/app.service" /etc/systemd/system/app.service
systemctl daemon-reload
systemctl enable --quiet app
systemctl restart app
