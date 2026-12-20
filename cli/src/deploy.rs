//! deploy and the commands that look at or change a running app.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use reqwest::Method;
use serde_json::json;

use crate::app::{App, IMAGE, IMAGE_SERVER, MEMBER, OWNER_KEY, POOL, PROJECT, REMOTE};
use crate::incus::{Client, is_not_found};
use crate::util::{confirm, step, web};

/// The platform's part of the container setup, run before the app's
/// deploy/setup.sh on every deploy.
const CONTAINER_SETUP: &[u8] = include_bytes!("container-setup.sh");
/// deploy/setup.sh and deploy/app.service for an app described by [deploy].
const DEPLOY_SETUP: &[u8] = include_bytes!("deploy-setup.sh");
const DEPLOY_SERVICE: &[u8] = include_bytes!("deploy-app.service");
/// What deploy copies into the container. Apps' deploy/setup.sh files
/// refer to /opt/vibe/deploy/, so it keeps the old name.
const UPLOAD: &str = "/root/vibe-at-home-upload.tar";
/// Local build output, dependencies and dev data stay on the Mac (as does
/// anything .gitignore'd).
const EXCLUDE: &[&str] = &["node_modules", "dist", ".data", ".DS_Store", ".git"];

pub fn connect() -> Result<Client> {
    Client::connect(REMOTE, PROJECT)
}

pub fn deploy(app: &App) -> Result<()> {
    app.check_name()?;
    let incus = connect()?;
    let name = app.name();
    let owner = app.owner();
    match &app.config.deploy {
        None => {
            for dir in ["app", "deploy"] {
                if !app.root.join(dir).is_dir() {
                    bail!("no {dir}/ in {} (an app not shaped like the template needs [deploy] in vibe-at-home.toml)", app.root.display());
                }
            }
        }
        Some(d) => {
            if !app.root.join(&d.source).is_dir() {
                bail!("no folder {} in {} ([deploy] source)", d.source, app.root.display());
            }
        }
    }

    match incus.instance(name) {
        Ok(inst) => {
            // Refuse to deploy over a container that another repo created.
            let have = inst["config"][OWNER_KEY].as_str().unwrap_or("");
            if have != owner {
                bail!(
                    "The container {name} belongs to another repo ({}). Pick another name in vibe-at-home.toml.",
                    if have.is_empty() { "none" } else { have }
                );
            }
            if inst["status"].as_str() != Some("Running") {
                step(&format!("starting the container {name}"));
                incus.set_state(name, "start", false)?;
            }
        }
        Err(e) if is_not_found(&e) => create(&incus, app, &owner)?,
        Err(e) => return Err(e),
    }

    step("waiting for the container to finish booting");
    incus.exec(name, &["cloud-init", "status", "--wait"])?;

    step("copying the code");
    let tarball = pack(app)?;
    incus.push_file(name, UPLOAD, 0o600, tarball)?;
    // Replace /srv/app and /opt/vibe as a whole, so deleted files go too.
    sh(
        &incus,
        name,
        &format!(
            "set -e; rm -rf /srv/.upload && mkdir -p /srv/.upload && tar -C /srv/.upload -xf {UPLOAD} && rm {UPLOAD}
             rm -rf /srv/app && mv /srv/.upload/app /srv/app
             rm -rf /opt/vibe && mkdir -p /opt/vibe && mv /srv/.upload/deploy /srv/.upload/setup.sh /opt/vibe/
             rmdir /srv/.upload"
        ),
    )?;

    step("secrets");
    // Decrypted straight into the container: never printed, never on disk here.
    let secrets = if app.root.join("secrets.enc.yaml").exists() {
        let out = Command::new("sops")
            .args(["-d", "--output-type", "dotenv", "secrets.enc.yaml"])
            .current_dir(&app.root)
            .stdin(Stdio::null())
            .stderr(Stdio::inherit())
            .output()
            .context("can't run sops")?;
        if !out.status.success() {
            bail!("sops couldn't decrypt secrets.enc.yaml");
        }
        out.stdout
    } else {
        Vec::new()
    };
    incus.push_file(name, "/etc/app.env.new", 0o600, secrets)?;
    sh(&incus, name, "mv /etc/app.env.new /etc/app.env")?;

    step("platform setup (system updates, pnpm)");
    stream(&incus, name, &["bash", "/opt/vibe/setup.sh"])?;
    if app.is_template() {
        step("app setup (deploy/setup.sh: install, build, restart)");
    } else {
        step("app setup ([deploy] in vibe-at-home.toml: packages, build, restart)");
    }
    stream(&incus, name, &["bash", "/opt/vibe/deploy/setup.sh"])?;

    match &app.config.deploy {
        None => wait_for_health(&incus, app),
        Some(d) => wait_in_container(&incus, app, d.health.as_deref()),
    }
}

/// A template app: /api/health through the router (it needs no login), so
/// the whole path from the browser is checked.
fn wait_for_health(incus: &Client, app: &App) -> Result<()> {
    let name = app.name();
    // /api/health, not /: it shows the server itself started, and every app has it.
    let health = format!("{}/api/health", app.url());
    step(&format!("checking {health}"));
    let mut last = String::new();
    for _ in 0..60 {
        match web().get(&health).timeout(Duration::from_secs(5)).send() {
            Ok(r) if r.status() == 200 => {
                println!("Live: {}", app.url());
                return Ok(());
            }
            Ok(r) => last = format!("HTTP {}", r.status().as_u16()),
            Err(e) => last = e.without_url().to_string(),
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    eprintln!("{health} doesn't answer 200 (last: {last}). Recent logs:");
    recent_logs(incus, name)
}

/// An app described by [deploy]: its own paths need a login through the
/// router, so ask it from inside the container, on the container's address
/// (not localhost), which also shows it listens where the router looks.
fn wait_in_container(incus: &Client, app: &App, health: Option<&str>) -> Result<()> {
    let name = app.name();
    let path = health.unwrap_or("/");
    step(&format!("checking port 8080{path} in the container"));
    let script = format!(
        "addr=$(hostname -I | awk '{{print $1}}'); curl -s -o /dev/null -w '%{{http_code}}' --max-time 5 \"http://$addr:8080{path}\""
    );
    let mut last = String::new();
    for _ in 0..60 {
        let out = incus.exec(name, &["sh", "-c", &script])?;
        let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let ok = match health {
            Some(_) => code.starts_with('2'),
            // Any answer at all: the app may want a login, or redirect.
            None => !code.is_empty() && code != "000",
        };
        if ok {
            println!("Live: {} (port 8080{path} answers HTTP {code})", app.url());
            return Ok(());
        }
        last = if code.is_empty() || code == "000" { "nothing answers".into() } else { format!("HTTP {code}") };
        std::thread::sleep(Duration::from_secs(1));
    }
    eprintln!("Port 8080{path} in the container doesn't answer{} (last: {last}). Recent logs:", if health.is_some() { " 2xx" } else { "" });
    recent_logs(incus, name)
}

fn recent_logs(incus: &Client, name: &str) -> Result<()> {
    let out = incus.exec(name, &["journalctl", "-u", "app", "-n", "30", "--no-pager"])?;
    std::io::stderr().write_all(&out.stdout)?;
    bail!("the app didn't come up")
}

fn create(incus: &Client, app: &App, owner: &str) -> Result<()> {
    let name = app.name();
    let volume = app.volume();
    step(&format!("creating the container {name}"));
    let vol_path = format!("/1.0/storage-pools/{POOL}/volumes/custom/{volume}");
    match incus.get(&vol_path) {
        Ok(_) => {}
        Err(e) if is_not_found(&e) => {
            incus.call(
                Method::POST,
                &format!("/1.0/storage-pools/{POOL}/volumes/custom?target={MEMBER}"),
                Some(json!({
                    "name": volume,
                    "content_type": "filesystem",
                    "config": {
                        "size": app.config.data_size,
                        "snapshots.schedule": "@daily",
                        "snapshots.expiry": "2w",
                        OWNER_KEY: owner,
                    },
                })),
            )?;
        }
        Err(e) => return Err(e),
    }
    incus.call(
        Method::POST,
        "/1.0/instances",
        Some(json!({
            "name": name,
            "type": "container",
            "source": { "type": "image", "server": IMAGE_SERVER, "protocol": "simplestreams", "alias": IMAGE },
            "config": { OWNER_KEY: owner },
            "devices": { "data": { "type": "disk", "pool": POOL, "source": volume, "path": "/data" } },
        })),
    )?;
    incus.set_state(name, "start", false)
}

/// A tarball of app/, deploy/ and the platform's setup script, owned by root.
/// For an app described by [deploy], app/ is its source folder and deploy/
/// is made from the settings.
fn pack(app: &App) -> Result<Vec<u8>> {
    let root = &app.root;
    let mut tar = tar::Builder::new(Vec::new());
    let dirs: Vec<(&str, &str)> = match &app.config.deploy {
        None => vec![("app", "app"), ("deploy", "deploy")],
        Some(d) => vec![(d.source.as_str(), "app")],
    };
    for (dir, to) in dirs {
        let base = root.join(dir);
        let walk = ignore::WalkBuilder::new(&base)
            .hidden(false)
            .git_global(false)
            .require_git(false)
            .filter_entry(|e| !EXCLUDE.contains(&e.file_name().to_str().unwrap_or("")))
            .build();
        for entry in walk {
            let entry = entry?;
            let ft = entry.file_type().context("unknown file type")?;
            if !ft.is_file() {
                continue;
            }
            let rel = Path::new(to).join(entry.path().strip_prefix(&base)?);
            let meta = entry.metadata()?;
            let mut header = tar::Header::new_gnu();
            header.set_size(meta.len());
            use std::os::unix::fs::PermissionsExt;
            header.set_mode(if meta.permissions().mode() & 0o111 != 0 { 0o755 } else { 0o644 });
            header.set_mtime(meta.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_secs());
            tar.append_data(&mut header, rel, std::fs::File::open(entry.path())?)?;
        }
    }
    let mut add = |path: &str, data: &[u8]| -> Result<()> {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        tar.append_data(&mut header, path, data)?;
        Ok(())
    };
    add("setup.sh", CONTAINER_SETUP)?;
    if let Some(d) = &app.config.deploy {
        add("deploy/setup.sh", DEPLOY_SETUP)?;
        add("deploy/app.service", DEPLOY_SERVICE)?;
        add("deploy/packages", (d.packages.join("\n") + "\n").as_bytes())?;
        if let Some(build) = &d.build {
            add("deploy/build.sh", format!("set -euxo pipefail\ncd /srv/app\n{build}\n").as_bytes())?;
        }
        add("deploy/start.sh", format!("set -euo pipefail\ncd /srv/app\n{}\n", d.start).as_bytes())?;
    }
    Ok(tar.into_inner()?)
}

/// Run a shell snippet as root; fails with its output if it does.
fn sh(incus: &Client, name: &str, script: &str) -> Result<()> {
    let out = incus.exec(name, &["sh", "-c", script])?;
    if out.code != 0 {
        bail!("in the container: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// Run a command, showing its output as it comes. Its stderr goes into
/// stdout, so the lines stay in order.
fn stream(incus: &Client, name: &str, command: &[&str]) -> Result<()> {
    let mut args = vec!["sh", "-c", "exec \"$@\" 2>&1", "sh"];
    args.extend_from_slice(command);
    let out = incus.exec_with(name, &args, |_, data| {
        let mut stdout = std::io::stdout();
        let _ = stdout.write_all(data).and_then(|_| stdout.flush());
    })?;
    if out.code != 0 {
        bail!("{} failed (exit code {})", command.join(" "), out.code);
    }
    Ok(())
}

pub fn status(app: &App) -> Result<()> {
    let incus = connect()?;
    let name = app.name();
    let state = match incus.get(&format!("/1.0/instances/{name}/state")) {
        Ok(s) => s,
        Err(e) if is_not_found(&e) => {
            println!("{name}: no container (vibe-at-home deploy creates it)");
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let addr = state["network"]["eth0"]["addresses"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["family"] == "inet"))
        .and_then(|a| a["address"].as_str())
        .unwrap_or("-");
    println!("container: {} ({addr})", state["status"].as_str().unwrap_or("?"));
    if state["status"] == "Running" {
        let out = incus.exec(name, &["systemctl", "is-active", "app"])?;
        println!("app service: {}", String::from_utf8_lossy(&out.stdout).trim());
    }
    match web().get(app.url()).send() {
        Ok(r) => println!("{} → HTTP {}", app.url(), r.status().as_u16()),
        Err(e) => println!("{} → {}", app.url(), e.without_url()),
    }
    Ok(())
}

pub fn logs(app: &App, lines: u32, follow: bool) -> Result<()> {
    let n = lines.to_string();
    if follow {
        // Live output needs a websocket: the incus CLI does that.
        return incus_cli(app, &["journalctl", "-u", "app", "-n", &n, "-f", "--no-pager"], false);
    }
    let out = connect()?.exec(app.name(), &["journalctl", "-u", "app", "-n", &n, "--no-pager"])?;
    std::io::stdout().write_all(&out.stdout)?;
    std::io::stderr().write_all(&out.stderr)?;
    Ok(())
}

pub fn restart(app: &App) -> Result<()> {
    sh(&connect()?, app.name(), "systemctl restart app")
}

/// One command in the container; exits with its exit code.
pub fn exec(app: &App, command: &[String]) -> Result<i32> {
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    let out = connect()?.exec(app.name(), &args)?;
    std::io::stdout().write_all(&out.stdout)?;
    std::io::stderr().write_all(&out.stderr)?;
    Ok(out.code as i32)
}

pub fn shell(app: &App) -> Result<()> {
    incus_cli(app, &["bash"], true)
}

/// Hand off to `incus exec` (for a terminal or live output): this process
/// becomes incus, so Ctrl-C and signals reach it directly.
fn incus_cli(app: &App, command: &[&str], interactive: bool) -> Result<()> {
    use std::os::unix::process::CommandExt;
    let target = format!("{REMOTE}:{}", app.name());
    let mut cmd = Command::new("incus");
    cmd.args(["exec", "--project", PROJECT, &target, "--"]).args(command);
    if !interactive {
        // Without a terminal, incus can wait for input forever.
        cmd.stdin(Stdio::null());
    }
    let err = cmd.exec();
    Err(err).context("can't run incus (brew install incus)")
}

pub fn snapshot(app: &App, name: Option<String>) -> Result<()> {
    let incus = connect()?;
    let snap = name.unwrap_or_else(|| format!("manual-{}", timestamp()));
    let path = format!("/1.0/storage-pools/{POOL}/volumes/custom/{}/snapshots", app.volume());
    incus.call(Method::POST, &path, Some(json!({ "name": snap })))?;
    println!("Snapshots of /data ({}):", app.volume());
    let snaps = incus.get(&format!("{path}?recursion=1"))?;
    for s in snaps.as_array().into_iter().flatten() {
        let name = s["name"].as_str().unwrap_or("?");
        let name = name.rsplit('/').next().unwrap_or(name);
        println!("  {name}  {}", s["created_at"].as_str().unwrap_or(""));
    }
    Ok(())
}

/// /data as a .tar.gz in ~/vibe-backups/<app>/.
pub fn pull_data(app: &App) -> Result<()> {
    let incus = connect()?;
    let tmp = format!("/root/{}-data.tar.gz", app.name());
    sh(&incus, app.name(), &format!("tar -C /data -czf {tmp} ."))?;
    let resp = incus.get_file(app.name(), &tmp);
    let _ = sh(&incus, app.name(), &format!("rm -f {tmp}"));
    let dir = dirs::home_dir().context("no home folder")?.join("vibe-backups").join(app.name());
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}-data-{}.tar.gz", app.name(), timestamp()));
    std::fs::write(&file, resp?)?;
    println!("{} ({} bytes)", file.display(), std::fs::metadata(&file)?.len());
    Ok(())
}

pub fn destroy(app: &App, yes: bool) -> Result<()> {
    if !confirm(&format!("Delete the container {}? /data is kept.", app.name()), yes)? {
        bail!("not deleted");
    }
    let incus = connect()?;
    if !incus.instance_exists(app.name())? {
        println!("There's no container {}.", app.name());
        return Ok(());
    }
    check_owner(&incus, app)?;
    let _ = incus.set_state(app.name(), "stop", true);
    incus.call(Method::DELETE, &format!("/1.0/instances/{}", app.name()), None)?;
    println!("Deleted the container {}. /data ({}) is still there.", app.name(), app.volume());
    Ok(())
}

pub fn destroy_data(app: &App, yes: bool) -> Result<()> {
    let incus = connect()?;
    if incus.instance_exists(app.name())? {
        bail!("The container {} still uses /data: vibe-at-home destroy first.", app.name());
    }
    if !confirm(
        &format!("Delete /data ({}) and ALL its snapshots for good? This cannot be undone.", app.volume()),
        yes,
    )? {
        bail!("not deleted");
    }
    let vol = format!("/1.0/storage-pools/{POOL}/volumes/custom/{}", app.volume());
    // Volumes made by vibe-at-home record their repo; older ones don't.
    let have = incus.get(&vol)?["config"][OWNER_KEY].as_str().unwrap_or("").to_string();
    if !have.is_empty() && have != app.owner() {
        bail!("{} belongs to another repo ({have}); not touching it.", app.volume());
    }
    // Snapshots go first: Incus won't delete a volume that has them.
    let snaps = incus.get(&format!("{vol}/snapshots"))?;
    for s in snaps.as_array().into_iter().flatten().filter_map(|s| s.as_str()) {
        let path = s.split('?').next().unwrap_or(s);
        incus.call(Method::DELETE, path, None)?;
    }
    incus.call(Method::DELETE, &vol, None)?;
    println!("Deleted {} and its snapshots.", app.volume());
    Ok(())
}

fn check_owner(incus: &Client, app: &App) -> Result<()> {
    let inst = incus.instance(app.name())?;
    let have = inst["config"][OWNER_KEY].as_str().unwrap_or("");
    if have != app.owner() {
        bail!("The container {} belongs to another repo ({have}); not touching it.", app.name());
    }
    Ok(())
}

fn timestamp() -> String {
    let out = Command::new("date").arg("+%Y%m%d-%H%M%S").output().ok();
    out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

pub fn secrets_edit(app: &App) -> Result<()> {
    crate::util::run("sops", &[app.root.join("secrets.enc.yaml").to_str().unwrap()])
}

/// The names of the secrets, never the values.
pub fn secrets_list(app: &App) -> Result<()> {
    let path = app.root.join("secrets.enc.yaml");
    if !path.exists() {
        println!("No secrets yet.");
        return Ok(());
    }
    let out = Command::new("sops")
        .args(["-d", "--output-type", "dotenv"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .context("can't run sops")?;
    if !out.status.success() {
        bail!("sops couldn't decrypt secrets.enc.yaml");
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some((key, _)) = line.split_once('=') {
            println!("{key}");
        }
    }
    Ok(())
}
