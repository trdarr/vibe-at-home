//! `vibe-at-home doctor`: is this Mac, the homelab connection and the app
//! repo set up right? Each failed check says how to fix it.

use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::Result;
use serde_json::Value;

use crate::app::{self, App, CONFIG_FILE, DOMAIN, OLD_PLATFORM_DIR, PLATFORM_DIR, PLATFORM_REPO, PROJECT, REMOTE};
use crate::source::Source;
use crate::util::{git, have, web};

#[derive(Default)]
struct Report {
    failed: bool,
}

/// A mark, in color on a terminal (agents read plain text).
fn mark(color: u8, symbol: &str) -> String {
    use std::io::IsTerminal;
    if std::io::stdout().is_terminal() { format!("\x1b[{color}m{symbol}\x1b[0m") } else { symbol.to_string() }
}

impl Report {
    fn ok(&self, msg: &str) {
        println!("  {} {msg}", mark(32, "✓"));
    }
    fn bad(&mut self, msg: &str, fix: &str) {
        println!("  {} {msg}\n      → {fix}", mark(31, "✗"));
        self.failed = true;
    }
    fn warn(&self, msg: &str, fix: &str) {
        println!("  {} {msg}\n      → {fix}", mark(33, "!"));
    }
}

pub fn doctor() -> Result<bool> {
    let mut r = Report::default();
    let app = App::find().ok();
    let node_app = app.as_ref().is_some_and(|a| a.root.join("app/package.json").exists());

    println!("Tools");
    let mut tools = vec![("git", "git"), ("gh", "gh"), ("incus", "incus"), ("sops", "sops"), ("age-keygen", "age")];
    if node_app {
        tools.push(("pnpm", "pnpm"));
    }
    for (tool, package) in tools {
        if have(tool) {
            r.ok(tool);
        } else {
            r.bad(&format!("{tool} is missing"), &format!("brew install {package}"));
        }
    }
    let ours = env!("CARGO_PKG_VERSION");
    match latest_release() {
        Ok(Some(latest)) if latest != ours => {
            r.warn(&format!("vibe-at-home {ours} isn't the latest ({latest})"), "brew upgrade vibe-at-home")
        }
        Ok(_) => r.ok(&format!("vibe-at-home {ours}")),
        Err(_) => r.warn(&format!("vibe-at-home {ours}: couldn't check for a newer release"), "try again later"),
    }

    println!("GitHub");
    if have("gh") {
        if gh_logged_in() {
            r.ok("gh is logged in");
        } else {
            r.bad("gh isn't logged in", "gh auth login (pick GitHub.com, HTTPS, log in with a browser)");
        }
    }

    println!("Homelab");
    match crate::deploy::connect().and_then(|c| c.get("/1.0/instances")) {
        Ok(_) => r.ok(&format!("connected to {REMOTE}, project {PROJECT}")),
        Err(e) => {
            let msg = format!("{e:#}");
            if msg.contains("no incus remote") {
                r.bad(&format!("no incus remote called {REMOTE}"), &format!("ask Thomas for a token, then: incus remote add {REMOTE} <token>"));
            } else {
                r.bad(&format!("can't use the {PROJECT} project: {msg}"), "check the network (home network or Tailscale), then ask Thomas");
            }
        }
    }
    match web().get(format!("https://{DOMAIN}/")).send() {
        Ok(_) => r.ok(&format!("https://{DOMAIN} answers")),
        Err(_) => r.bad(&format!("can't reach https://{DOMAIN}"), "be on the home network, or turn on Tailscale"),
    }

    println!("Skill");
    home_skill(&r);

    let Some(app) = app else {
        println!("\nNot in an app's repo (no {CONFIG_FILE}): skipped the app's checks.");
        return finish(r);
    };

    if app.is_template() {
        println!("Platform files");
        platform_revision(&mut r, &app.root);
    }

    // An app outside the template has no .sops.yaml until it needs a secret.
    if app.is_template() || app.root.join(".sops.yaml").exists() || app.root.join("secrets.enc.yaml").exists() {
        println!("Age key (decrypts secrets.enc.yaml)");
        age_key(&mut r, &app.root);
    }

    println!("This app");
    match app::name_problem(app.name()) {
        Some(p) => r.bad(&p, &format!("set name = \"…\" in {CONFIG_FILE} (see the platform's instructions, \"The app's name\")")),
        None => r.ok(&format!("app name: {} → {}", app.name(), app.url())),
    }
    fence(&mut r, &app);
    match git(&app.root, &["remote", "get-url", "origin"]) {
        Ok(origin) => r.ok(&format!("git origin: {origin}")),
        Err(_) => r.bad("this repo has no GitHub remote (origin)", "create the GitHub repo (see the platform's instructions, \"Starting a new app\")"),
    }
    if git(&app.root, &["config", "user.name"]).is_err() {
        r.bad("git doesn't know your name", "git config --global user.name \"Your Name\"");
    }
    if node_app {
        node(&mut r, &app.root);
        package_rules(&mut r, &app.root);
    }
    finish(r)
}

fn finish(r: Report) -> Result<bool> {
    println!();
    if r.failed {
        println!("Some checks failed: fix them and run vibe-at-home doctor again.");
    } else {
        println!("All good.");
    }
    Ok(!r.failed)
}

fn gh_logged_in() -> bool {
    Command::new("gh")
        .args(["auth", "status"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// The latest release's version, if there is one.
fn latest_release() -> Result<Option<String>> {
    let resp = web().get(format!("https://api.github.com/repos/{PLATFORM_REPO}/releases/latest")).send()?;
    if resp.status() == 404 {
        return Ok(None);
    }
    let release: Value = resp.error_for_status()?.json()?;
    Ok(release["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string()))
}

/// The skill in the home folder (~/.agents/skills, linked from
/// ~/.claude/skills), which starts new apps. App repos carry their own copy.
fn home_skill(r: &Report) {
    let Some(dir) = crate::skill::home_dir() else { return };
    let have = std::fs::read_to_string(dir.join("REVISION")).unwrap_or_default().trim().to_string();
    if have.is_empty() {
        r.warn("the vibe-at-home skill isn't installed in your home folder (it lets a new session start an app)", "vibe-at-home install-skill");
        return;
    }
    let source = Source::from_env();
    match source.head().and_then(|h| source.revision(&h)) {
        Ok(latest) if latest != have => r.warn(
            &format!("the vibe-at-home skill in your home folder is out of date ({}, latest {})", short(&have), short(&latest)),
            "vibe-at-home install-skill",
        ),
        Ok(_) => r.ok(&format!("vibe-at-home skill installed ({})", dir.display())),
        Err(_) => r.ok(&format!("vibe-at-home skill installed ({}); couldn't check for a newer one", dir.display())),
    }
}

fn platform_revision(r: &mut Report, root: &Path) {
    if root.join(OLD_PLATFORM_DIR).is_dir() && !root.join(PLATFORM_DIR).is_dir() {
        r.bad(
            &format!("the platform files are still in {OLD_PLATFORM_DIR}/ (from before vibe at home)"),
            "run vibe-at-home update, read what it says changed, then commit",
        );
        return;
    }
    let have = std::fs::read_to_string(root.join(PLATFORM_DIR).join("REVISION")).unwrap_or_default().trim().to_string();
    let source = Source::from_env();
    match source.head().and_then(|h| source.revision(&h)) {
        Err(_) => r.warn("couldn't read the latest platform revision", "try again later"),
        Ok(_) if have.is_empty() => r.bad(
            &format!("the platform files ({PLATFORM_DIR}/) have no revision yet"),
            "run vibe-at-home update, then commit",
        ),
        Ok(latest) if latest != have => r.bad(
            &format!("the platform files are out of date ({}, latest {})", short(&have), short(&latest)),
            "run vibe-at-home update, read what it says changed, then commit",
        ),
        Ok(latest) => r.ok(&format!("up to date ({})", short(&latest))),
    }
}

fn short(sha: &str) -> &str {
    &sha[..10.min(sha.len())]
}

fn age_key(r: &mut Report, root: &Path) {
    let keyfile = std::env::var_os("SOPS_AGE_KEY_FILE").map(std::path::PathBuf::from).unwrap_or_else(|| {
        dirs::home_dir().unwrap_or_default().join("Library/Application Support/sops/age/keys.txt")
    });
    let sops_yaml = std::fs::read_to_string(root.join(".sops.yaml")).unwrap_or_default();
    if !keyfile.is_file() {
        r.bad(
            &format!("no age key at {}", keyfile.display()),
            &format!("follow 'Set up your Mac' on https://{DOMAIN} (make the key, save it in your password manager)"),
        );
    } else {
        // The public half only: age-keygen -y never prints the private key.
        let public = Command::new("age-keygen").arg("-y").arg(&keyfile).stdin(Stdio::null()).output();
        match public {
            Ok(o) if o.status.success() => {
                let public = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if sops_yaml.contains(&public) {
                    r.ok("age key found, and it's the one in .sops.yaml");
                } else if sops_yaml.contains("AGE_PUBLIC_KEY") {
                    r.bad(".sops.yaml still has the placeholder", &format!("put your public key in .sops.yaml (age-keygen -y \"{}\" shows it), then commit", keyfile.display()));
                } else {
                    r.bad("your age key isn't the one in .sops.yaml", "use the age key from your password manager, or put this Mac's public key in .sops.yaml");
                }
            }
            _ => r.bad("the age key file can't be read", &format!("check {}", keyfile.display())),
        }
    }
    if root.join("secrets.enc.yaml").exists() {
        let ok = Command::new("sops")
            .args(["-d", "secrets.enc.yaml"])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            r.ok("secrets.enc.yaml decrypts");
        } else {
            r.bad("secrets.enc.yaml doesn't decrypt", "the age key on this Mac isn't one it was encrypted for");
        }
    }
}

/// The network rules keep the app to the internet: no LAN (the ACL), no
/// other apps (port isolation), no sending as someone else (filtering).
/// They come from the project's default profile; nothing should turn them off.
fn fence(r: &mut Report, app: &App) {
    let Ok(incus) = crate::deploy::connect() else { return };
    let Ok(inst) = incus.instance(app.name()) else { return };
    let nic = &inst["expanded_devices"]["eth0"];
    let mut missing = Vec::new();
    for (key, want, label) in [
        ("security.port_isolation", "true", "port_isolation"),
        ("security.acls", "vibe-apps", "acls (vibe-apps)"),
        ("security.ipv4_filtering", "true", "ipv4_filtering"),
        ("security.ipv6_filtering", "true", "ipv6_filtering"),
    ] {
        if nic[key].as_str() != Some(want) {
            missing.push(label);
        }
    }
    if missing.is_empty() {
        r.ok(&format!("container {} is fenced in (internet only, no LAN, no other apps)", app.name()));
    } else {
        r.bad(
            &format!("container {} is missing network rules: {}", app.name(), missing.join(", ")),
            "ask Thomas (or file an issue): its network rules (security.*) aren't all on",
        );
    }
}

/// Node is pinned in app/package.json (devEngines.runtime). Keep it on a
/// supported LTS line; endoflife.date says which ones those are.
fn node(r: &mut Report, root: &Path) {
    let pkg: Value = std::fs::read_to_string(root.join("app/package.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let Some(pin) = pkg["devEngines"]["runtime"]["version"].as_str() else {
        r.bad("no Node version pinned in app/package.json", "add devEngines.runtime (see the platform's instructions, \"Stack\")");
        return;
    };
    let major: String = pin.trim_start_matches(['^', '~']).chars().take_while(|c| c.is_ascii_digit()).collect();
    let Ok(releases) = web()
        .get("https://endoflife.date/api/v1/products/nodejs")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json::<Value>())
    else {
        r.warn("couldn't check the Node version against endoflife.date", "try again later");
        return;
    };
    let releases = releases["result"]["releases"].as_array().cloned().unwrap_or_default();
    let newest = releases
        .iter()
        .find(|x| x["isLts"] == true && x["isEol"] == false)
        .and_then(|x| x["name"].as_str())
        .unwrap_or("?");
    let Some(rel) = releases.iter().find(|x| x["name"].as_str() == Some(major.as_str())) else {
        r.bad(&format!("Node {pin} isn't a known release line"), &format!("pin the current LTS: \"{newest}.x\" in app/package.json, then pnpm install"));
        return;
    };
    let eol_from = rel["eolFrom"].as_str().unwrap_or("");
    let soon = Command::new("date").arg("-v+90d").arg("+%F").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if rel["isLts"] != true {
        r.bad(&format!("Node {pin} isn't an LTS release"), &format!("pin the current LTS: \"{newest}.x\" in app/package.json, then pnpm install"));
    } else if rel["isEol"] == true {
        r.bad(&format!("Node {pin} is no longer supported (since {eol_from})"), &format!("move to \"{newest}.x\" in app/package.json, then pnpm install"));
    } else if !eol_from.is_empty() && eol_from < soon.as_str() {
        r.warn(&format!("Node {pin} stops being supported on {eol_from}"), &format!("move to \"{newest}.x\" soon"));
    } else {
        r.ok(&format!("Node {pin} (LTS, supported until {eol_from})"));
    }
}

/// The supply-chain rules in app/pnpm-workspace.yaml must stay on.
fn package_rules(r: &mut Report, root: &Path) {
    let ws = "app/pnpm-workspace.yaml";
    let text = std::fs::read_to_string(root.join(ws)).unwrap_or_default();
    let value = |key: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(key).and_then(|v| v.strip_prefix(':')))
            .map(|v| v.split('#').next().unwrap_or("").trim().to_string())
    };
    let age: u64 = value("minimumReleaseAge").and_then(|v| v.parse().ok()).unwrap_or(0);
    let fix = "see the platform's instructions, \"Packages\"";
    if age < 10080 {
        r.bad(&format!("minimumReleaseAge in {ws} is missing or below 10080 (7 days)"), &format!("set it back to 10080 ({fix})"));
    } else if value("strictDepBuilds").as_deref() != Some("true") || value("blockExoticSubdeps").as_deref() != Some("true") {
        r.bad(&format!("strictDepBuilds or blockExoticSubdeps is off in {ws}"), &format!("set both back to true ({fix})"));
    } else if value("dangerouslyAllowAllBuilds").as_deref() == Some("true") {
        r.bad(&format!("dangerouslyAllowAllBuilds is on in {ws}"), &format!("remove it ({fix})"));
    } else {
        r.ok(&format!("package rules in {ws} are on"));
    }
}
