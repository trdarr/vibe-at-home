#!/bin/bash
# The platform's part of the container setup. Runs as root on every
# `just deploy`, before the app's own deploy/setup.sh. Safe to run again.
#
# Owned by the platform (vibe-template's .vibe/): don't edit it in an app
# repo, `just vibe-update` replaces it. App-specific setup goes in
# deploy/setup.sh.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

# Only to bootstrap pnpm: it then switches itself to the version the app pins
# in app/package.json ("packageManager"), checked against the registry.
PNPM_BOOTSTRAP_VERSION=12.29.0
PNPM_BOOTSTRAP_SHA256=a53b536f534d100d1b1d7e7409495910bd52b2014a73156ae1dd463db8b61eaf

installed() { dpkg-query -W -f='${Status}' "$1" 2>/dev/null | grep -q 'ok installed'; }

# First deploy: bring the system up to date. After that, unattended-upgrades
# installs Debian's security updates every day on its own.
if ! installed unattended-upgrades; then
  apt-get update -q
  apt-get upgrade -yq
  apt-get install -yq --no-install-recommends unattended-upgrades ca-certificates curl
fi
cat > /etc/apt/apt.conf.d/20auto-upgrades <<'APT'
APT::Periodic::Update-Package-Lists "1";
APT::Periodic::Unattended-Upgrade "1";
APT

# The app runs as `app`, which owns /data and nothing else.
id app >/dev/null 2>&1 || useradd --system --home-dir /data --shell /usr/sbin/nologin app
chown app:app /data

# pnpm, from its release binary (checksum pinned above).
if [[ ! -x /opt/pnpm/pnpm ]]; then
  tmp="$(mktemp -d)"
  curl -fsSLo "$tmp/pnpm.tar.gz" \
    "https://github.com/pnpm/pnpm/releases/download/v${PNPM_BOOTSTRAP_VERSION}/pnpm-linux-x64.tar.gz"
  echo "${PNPM_BOOTSTRAP_SHA256}  $tmp/pnpm.tar.gz" | sha256sum -c --quiet
  mkdir -p /opt/pnpm
  tar -xzf "$tmp/pnpm.tar.gz" -C /opt/pnpm
  ln -sf /opt/pnpm/pnpm /usr/local/bin/pnpm
  rm -rf "$tmp"
fi
