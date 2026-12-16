# The platform's recipes, imported by the app's justfile. It defines `app`
# and `data_size`; everything else is here.
#
# Owned by the platform (vibe-template's .vibe/): don't edit it in an app
# repo, `just vibe-update` replaces it.
#
# Every incus command reads from /dev/null unless something is piped into it:
# without a terminal, some incus commands wait for input forever.

set shell := ["bash", "-euo", "pipefail", "-c"]
set quiet

vibe_template := "trdarr/vibe-template"
remote := "homelab"
project := "vibe"
image := "images:debian/13/cloud"
# The project only allows homelab1; volumes still need it spelled out.
member := "homelab1"
url := "https://" + app + ".vibe.iiad.cc"
incus := "incus --project " + project

# Check this Mac's setup, the connection to the homelab and the platform version
[group('vibe')]
doctor:
    #!/usr/bin/env bash
    set -uo pipefail
    failed=0
    ok()   { printf '  \033[32m✓\033[0m %s\n' "$1"; }
    bad()  { printf '  \033[31m✗\033[0m %s\n      → %s\n' "$1" "$2"; failed=1; }
    warn() { printf '  \033[33m!\033[0m %s\n      → %s\n' "$1" "$2"; }

    echo "Tools"
    for t in brew git gh just incus sops age jq pnpm curl; do
      if command -v "$t" >/dev/null; then ok "$t"; else
        if [[ "$t" == brew ]]; then bad "Homebrew is missing" "install it from https://brew.sh, then run just doctor again"
        else bad "$t is missing" "brew install $t"; fi
      fi
    done

    echo "GitHub"
    if ! command -v gh >/dev/null; then :
    elif ! gh auth status >/dev/null 2>&1; then
      bad "gh isn't logged in" "gh auth login (pick GitHub.com, HTTPS, log in with a browser)"
    elif ! gh api "repos/{{ vibe_template }}" --silent 2>/dev/null; then
      bad "can't see {{ vibe_template }}" "ask Thomas to add your GitHub account to it"
    else
      ok "logged in, and {{ vibe_template }} is reachable"
      # .vibe/REVISION: the template commit the platform files were copied
      # from (written by vibe-update). Compared with the template's latest
      # commit that changed .vibe/.
      have="$(cat .vibe/REVISION 2>/dev/null)"
      latest="$(gh api "repos/{{ vibe_template }}/commits?path=.vibe&per_page=1" --jq '.[0].sha' 2>/dev/null)"
      if git remote get-url origin 2>/dev/null | grep -q '[:/]{{ vibe_template }}\(\.git\)\?$'; then ok "this is the template itself"
      elif [[ -z "$latest" ]]; then warn "couldn't read the latest platform revision" "try again later"
      elif [[ -z "$have" ]]; then bad "the platform files (.vibe/) have no revision yet" "run just vibe-update, then commit"
      elif [[ "$have" != "$latest" ]]; then bad "the platform files (.vibe/) are out of date (${have:0:10}, latest ${latest:0:10})" "run just vibe-update, read what it says changed, then commit"
      else ok "platform files up to date (${have:0:10})"; fi
    fi

    echo "Age key (decrypts secrets.enc.yaml)"
    keyfile="${SOPS_AGE_KEY_FILE:-$HOME/Library/Application Support/sops/age/keys.txt}"
    if [[ ! -f "$keyfile" ]]; then
      bad "no age key at $keyfile" "follow 'Set up your Mac' on https://vibe.iiad.cc (make the key, save it in your password manager)"
    elif ! pub="$(age-keygen -y "$keyfile" 2>/dev/null)"; then
      bad "the age key file can't be read" "check $keyfile"
    elif grep -qF "$pub" .sops.yaml; then
      ok "age key found, and it's the one in .sops.yaml"
    elif grep -q 'AGE_PUBLIC_KEY' .sops.yaml; then
      bad ".sops.yaml still has the placeholder" "put your public key in .sops.yaml (age-keygen -y \"$keyfile\" shows it), then commit"
    else
      bad "your age key isn't the one in .sops.yaml" "use the age key from your password manager, or put this Mac's public key in .sops.yaml"
    fi
    if [[ -f secrets.enc.yaml ]]; then
      if sops -d secrets.enc.yaml >/dev/null 2>&1; then ok "secrets.enc.yaml decrypts"; else
        bad "secrets.enc.yaml doesn't decrypt" "the age key on this Mac isn't one it was encrypted for"; fi
    fi

    echo "Homelab"
    if ! command -v incus >/dev/null; then :
    elif ! incus remote list -f csv < /dev/null 2>/dev/null | grep -q '^{{ remote }}[ ,]'; then
      bad "no incus remote called {{ remote }}" "ask Thomas for a token, then: incus remote add {{ remote }} <token>"
    elif ! err="$({{ incus }} list {{ remote }}: -f csv -c n < /dev/null 2>&1 >/dev/null)"; then
      bad "can't list the vibe project: $err" "check the network (home network or Tailscale), then ask Thomas"
    else
      ok "connected to {{ remote }}, project {{ project }}"
    fi
    code="$(curl -sS -o /dev/null -m 10 -w '%{http_code}' https://vibe.iiad.cc/ 2>/dev/null)"
    if [[ "$code" =~ ^[1-5] ]]; then ok "https://vibe.iiad.cc answers"; else
      bad "can't reach https://vibe.iiad.cc" "be on the home network, or turn on Tailscale"; fi

    echo "This app"
    if [[ "{{ app }}" == change-me ]]; then
      bad "the app has no name yet" "set app := \"…\" at the top of the justfile"
    elif [[ ! "{{ app }}" =~ ^[a-z]([a-z0-9-]{0,28}[a-z0-9])?$ ]]; then
      bad "app name '{{ app }}' isn't valid" "lowercase letters, digits and dashes, starting with a letter"
    elif [[ " auth vibe-auth vibe-router " == *" {{ app }} "* ]]; then
      bad "app name '{{ app }}' is taken by the platform" "pick another name (see .vibe/platform.md, \"The app's name\")"
    else
      ok "app name: {{ app }} → {{ url }}"
    fi
    # The network rules keep the app to the internet: no LAN (the ACL), no
    # other apps (port isolation), no sending as someone else (filtering).
    # They come from the project's default profile; nothing should turn them
    # off.
    if {{ incus }} info "{{ app }}" < /dev/null >/dev/null 2>&1; then
      nic="$({{ incus }} config show "{{ app }}" -e < /dev/null 2>/dev/null | sed -n '/^  eth0:/,/type: nic/p')"
      missing=()
      grep -q 'security.port_isolation: "true"' <<<"$nic" || missing+=(port_isolation)
      grep -q 'security.acls: vibe-apps' <<<"$nic" || missing+=("acls (vibe-apps)")
      grep -q 'security.ipv4_filtering: "true"' <<<"$nic" || missing+=(ipv4_filtering)
      grep -q 'security.ipv6_filtering: "true"' <<<"$nic" || missing+=(ipv6_filtering)
      if ((${#missing[@]} == 0)); then
        ok "container {{ app }} is fenced in (internet only, no LAN, no other apps)"
      else
        bad "container {{ app }} is missing network rules: ${missing[*]}" "ask Thomas (or file an issue): its network rules (security.*) aren't all on"
      fi
    fi
    if origin="$(git remote get-url origin 2>/dev/null)"; then ok "git origin: $origin"; else
      bad "this repo has no GitHub remote (origin)" "create the repo from the template with gh (see .vibe/platform.md)"; fi
    git config user.name >/dev/null || bad "git doesn't know your name" "git config --global user.name \"Your Name\""

    # Node: pinned in app/package.json (devEngines.runtime). Keep it on a
    # supported LTS line; endoflife.date says which ones those are.
    pin="$(jq -r '.devEngines.runtime.version // empty' app/package.json 2>/dev/null)"
    major="${pin%%[.x]*}"; major="${major#^}"; major="${major#~}"
    if [[ -z "$pin" ]]; then
      bad "no Node version pinned in app/package.json" "add devEngines.runtime (see .vibe/platform.md, \"Stack\")"
    elif releases="$(curl -fsS -m 10 https://endoflife.date/api/v1/products/nodejs 2>/dev/null)"; then
      read -r lts eol eolfrom < <(jq -r --arg m "$major" '.result.releases[] | select(.name == $m) | "\(.isLts) \(.isEol) \(.eolFrom)"' <<<"$releases")
      newest="$(jq -r '[.result.releases[] | select(.isLts and (.isEol | not))][0].name' <<<"$releases")"
      soon="$(date -v+90d +%F)"
      if [[ "$lts" != true ]]; then bad "Node $pin isn't an LTS release" "pin the current LTS: \"$newest.x\" in app/package.json, then pnpm install"
      elif [[ "$eol" == true ]]; then bad "Node $pin is no longer supported (since $eolfrom)" "move to \"$newest.x\" in app/package.json, then pnpm install"
      elif [[ "$eolfrom" < "$soon" ]]; then warn "Node $pin stops being supported on $eolfrom" "move to \"$newest.x\" soon"
      else ok "Node $pin (LTS, supported until $eolfrom)"; fi
    else
      warn "couldn't check the Node version against endoflife.date" "try again later"
    fi

    # The supply-chain rules in app/pnpm-workspace.yaml must stay on.
    ws=app/pnpm-workspace.yaml
    age="$(sed -n 's/^minimumReleaseAge: *\([0-9]*\).*/\1/p' "$ws" 2>/dev/null)"
    if [[ -z "$age" || "$age" -lt 10080 ]]; then bad "minimumReleaseAge in $ws is missing or below 10080 (7 days)" "set it back to 10080 (see .vibe/platform.md, \"Packages\")"
    elif ! grep -q '^strictDepBuilds: *true' "$ws" || ! grep -q '^blockExoticSubdeps: *true' "$ws"; then
      bad "strictDepBuilds or blockExoticSubdeps is off in $ws" "set both back to true (see .vibe/platform.md, \"Packages\")"
    elif grep -q '^dangerouslyAllowAllBuilds: *true' "$ws"; then
      bad "dangerouslyAllowAllBuilds is on in $ws" "remove it (see .vibe/platform.md, \"Packages\")"
    else ok "package rules in $ws are on"; fi

    echo
    if (( failed )); then echo "Some checks failed: fix them and run just doctor again."; exit 1; fi
    echo "All good."

# Create the app if needed, copy the code and secrets, set up and build in the container, check the URL
[group('vibe')]
deploy: _check-name
    #!/usr/bin/env bash
    set -euo pipefail
    target="{{ remote }}:{{ app }}"
    owner="$(git remote get-url origin 2>/dev/null || pwd)"

    if {{ incus }} info "$target" < /dev/null >/dev/null 2>&1; then
      # Refuse to deploy over a container that another repo created.
      have="$({{ incus }} config get "$target" user.vibe.repo < /dev/null)"
      if [[ "$have" != "$owner" ]]; then
        echo "The container {{ app }} belongs to another repo (${have:-none})." >&2
        echo "Pick another app name in the justfile." >&2
        exit 1
      fi
      {{ incus }} start "$target" < /dev/null 2>/dev/null || true
    else
      echo "→ creating the container {{ app }}"
      if ! {{ incus }} storage volume show {{ remote }}:local {{ app }}-data < /dev/null >/dev/null 2>&1; then
        {{ incus }} storage volume create {{ remote }}:local {{ app }}-data --target {{ member }} \
          size={{ data_size }} snapshots.schedule=@daily snapshots.expiry=2w < /dev/null
      fi
      {{ incus }} init {{ image }} "$target" -c user.vibe.repo="$owner" < /dev/null
      {{ incus }} config device add "$target" data disk pool=local source={{ app }}-data path=/data < /dev/null
      {{ incus }} start "$target" < /dev/null
    fi

    echo "→ waiting for the container to finish booting"
    {{ incus }} exec "$target" -- cloud-init status --wait < /dev/null >/dev/null || true

    echo "→ copying the code"
    # Replace /srv/app and /opt/vibe as a whole, so deleted files go too.
    # Local build output, dependencies and dev data stay on the Mac.
    tarc() { COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata \
      --exclude node_modules --exclude dist --exclude .data --exclude '*.tsbuildinfo' "$@"; }
    tarc -C app -cf - . | {{ incus }} exec "$target" -- sh -c \
      'rm -rf /srv/app.new && mkdir -p /srv/app.new && tar -C /srv/app.new -xf - && rm -rf /srv/app && mv /srv/app.new /srv/app'
    tarc -cf - deploy .vibe/setup.sh | {{ incus }} exec "$target" -- sh -c \
      'rm -rf /opt/vibe && mkdir -p /opt/vibe && tar -C /opt/vibe -xf -'

    echo "→ secrets"
    # Decrypted straight into the container: never printed, never on disk here.
    if [[ -f secrets.enc.yaml ]]; then
      sops -d --output-type dotenv secrets.enc.yaml | {{ incus }} exec "$target" -- sh -c \
        'umask 077 && cat > /etc/app.env.new && mv /etc/app.env.new /etc/app.env'
    else
      {{ incus }} exec "$target" -- sh -c 'umask 077 && : > /etc/app.env' < /dev/null
    fi

    echo "→ platform setup (system updates, pnpm)"
    {{ incus }} exec "$target" -- bash /opt/vibe/.vibe/setup.sh < /dev/null
    echo "→ app setup (deploy/setup.sh: install, build, restart)"
    {{ incus }} exec "$target" -- bash /opt/vibe/deploy/setup.sh < /dev/null

    # /api/health, not /: it shows the server itself started, and every app has it.
    echo "→ checking {{ url }}/api/health"
    for i in $(seq 1 30); do
      code="$(curl -sS -o /dev/null -m 5 -w '%{http_code}' "{{ url }}/api/health" 2>/dev/null || true)"
      if [[ "$code" == 200 ]]; then echo "Live: {{ url }}"; exit 0; fi
      sleep 2
    done
    echo "{{ url }}/api/health doesn't answer 200 (last HTTP status: $code). Recent logs:" >&2
    {{ incus }} exec "$target" -- journalctl -u app -n 30 --no-pager < /dev/null >&2 || true
    exit 1

# Is the container running, and does the URL answer?
[group('vibe')]
status: _check-name
    {{ incus }} list {{ remote }}: {{ app }} -c nsL4 < /dev/null
    {{ incus }} exec {{ remote }}:{{ app }} -- systemctl status app --no-pager -n 0 < /dev/null || true
    curl -sS -o /dev/null -m 10 -w '{{ url }} → HTTP %{http_code}\n' {{ url }} || true

# Show the app's recent log lines
[group('vibe')]
logs lines="100": _check-name
    {{ incus }} exec {{ remote }}:{{ app }} -- journalctl -u app -n {{ lines }} --no-pager < /dev/null

# Restart the app (without redeploying)
[group('vibe')]
restart: _check-name
    {{ incus }} exec {{ remote }}:{{ app }} -- systemctl restart app < /dev/null

# Run one command in the container, e.g. `just exec ls -la /data`
[group('vibe')]
[positional-arguments]
exec +command: _check-name
    {{ incus }} exec {{ remote }}:{{ app }} -- "$@" < /dev/null

# Open a shell in the container (for a person, not an agent)
[group('vibe')]
shell: _check-name
    {{ incus }} exec {{ remote }}:{{ app }} -- bash

# Edit the secrets (opens them decrypted in an editor, encrypts on save)
[group('vibe')]
secrets:
    sops secrets.enc.yaml

# List the names of the secrets (never the values)
[group('vibe')]
secret-keys:
    if [[ -f secrets.enc.yaml ]]; then sops -d --output-type dotenv secrets.enc.yaml | cut -d= -f1; else echo "no secrets yet"; fi

# Snapshot /data now (it's also snapshotted daily; all snapshots are kept two weeks)
[group('vibe')]
snapshot name=`date +manual-%Y%m%d-%H%M%S`: _check-name
    {{ incus }} storage volume snapshot create {{ remote }}:local {{ app }}-data {{ name }} < /dev/null
    {{ incus }} storage volume info {{ remote }}:local {{ app }}-data < /dev/null | sed -n '/^Snapshots:/,$p'

# Copy /data to this Mac as a .tar.gz (in ~/vibe-backups/<app>/)
[group('vibe')]
pull-data: _check-name
    mkdir -p ~/vibe-backups/{{ app }}
    {{ incus }} exec {{ remote }}:{{ app }} -- tar -C /data -czf - . < /dev/null > ~/vibe-backups/{{ app }}/{{ app }}-data-$(date +%Y%m%d-%H%M%S).tar.gz
    ls -lh ~/vibe-backups/{{ app }} | tail -3

# Delete the container (keeps /data; `just deploy` makes a new one)
[group('vibe')]
[confirm("Delete the container? /data is kept. (y/N)")]
destroy: _check-name
    {{ incus }} delete --force {{ remote }}:{{ app }} < /dev/null

# Delete /data and all its snapshots. Cannot be undone.
[group('vibe')]
[confirm("Delete /data and ALL its snapshots for good? This cannot be undone. (y/N)")]
destroy-data: _check-name
    {{ incus }} storage volume delete {{ remote }}:local {{ app }}-data < /dev/null

# Replace .vibe/ with the latest platform files from the template, and say what changed
[group('vibe')]
vibe-update:
    #!/usr/bin/env bash
    set -euo pipefail
    if git remote get-url origin 2>/dev/null | grep -q '[:/]{{ vibe_template }}\(\.git\)\?$'; then
      echo "This is the template itself: nothing to update." >&2; exit 1
    fi
    old="$(cat .vibe/REVISION 2>/dev/null || true)"
    # The template's latest commit that changed .vibe/, and its files then.
    latest="$(gh api "repos/{{ vibe_template }}/commits?path=.vibe&per_page=1" --jq '.[0].sha')"
    tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
    gh api "repos/{{ vibe_template }}/tarball/$latest" > "$tmp/template.tar.gz"
    mkdir "$tmp/t"
    tar -xzf "$tmp/template.tar.gz" -C "$tmp/t" --strip-components=1
    [[ -d "$tmp/t/.vibe" ]] || { echo "The template has no .vibe/; not updating." >&2; exit 1; }
    rm -rf .vibe
    cp -R "$tmp/t/.vibe" .vibe
    echo "$latest" > .vibe/REVISION
    if [[ "$old" == "$latest" ]]; then echo "Platform files already up to date (${latest:0:10})."; exit 0; fi
    if [[ -z "$old" ]]; then
      # A new repo, copied from the template: it already has everything.
      echo "Platform files recorded at ${latest:0:10}. Commit .vibe/REVISION."
      exit 0
    fi
    echo "Platform files updated: ${old:0:10} → ${latest:0:10}"
    git status --short .vibe
    # The commit messages are the changelog: they say if the app needs changes too.
    echo
    echo "What changed in the platform (newest first):"
    gh api "repos/{{ vibe_template }}/commits?path=.vibe&sha=$latest&per_page=30" \
      --jq '.[] | [.sha, .commit.message] | @tsv' |
    while IFS=$'\t' read -r sha msg; do
      [[ -n "$old" && "$sha" == "$old" ]] && break
      printf -- '- %s %s\n' "${sha:0:10}" "$(printf '%b' "$msg" | grep -v '^Co-Authored-By:' | sed '2,$s/^/    /')"
    done
    echo
    echo "Make any app changes these ask for, then commit everything (with .vibe/REVISION)."

[private]
_check-name:
    if [[ "{{ app }}" == change-me ]]; then echo "Set app := \"…\" at the top of the justfile first." >&2; exit 1; fi
