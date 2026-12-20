//! The platform's constants and an app repo's settings (`vibe-at-home.toml`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const REMOTE: &str = "homelab";
pub const PROJECT: &str = "vibe";
/// The project only allows homelab1; volumes still need it spelled out.
pub const MEMBER: &str = "homelab1";
pub const POOL: &str = "local";
pub const DOMAIN: &str = "vibe.iiad.cc";
pub const IMAGE_SERVER: &str = "https://images.linuxcontainers.org";
pub const IMAGE: &str = "debian/13/cloud";
/// The platform repo: the template, the changelog, releases and issues.
pub const PLATFORM_REPO: &str = "trdarr/vibe-at-home";
/// Names the platform uses: the login page and the default project's
/// instances on homelab1's bridge (names resolve across projects).
pub const RESERVED: &[&str] = &["auth", "vibe-auth", "vibe-router"];
/// Which repo created a container. Named before the rename to vibe at home;
/// existing containers carry it.
pub const OWNER_KEY: &str = "user.vibe.repo";

pub const CONFIG_FILE: &str = "vibe-at-home.toml";
/// The platform's folder in an app repo, replaced by `vibe-at-home update`.
pub const PLATFORM_DIR: &str = ".vibe-at-home";
/// The links that make .vibe-at-home/ the repo's vibe-at-home skill, for
/// Codex (.agents/skills) and Claude (.claude/skills). Platform files, like
/// .vibe-at-home/: `update` writes them.
pub const SKILL_LINKS: &[&str] = &[".agents/skills/vibe-at-home", ".claude/skills/vibe-at-home"];
/// Where it was before the rename.
pub const OLD_PLATFORM_DIR: &str = ".vibe";

/// The template's platform folder from before the rename, recognized by its
/// vibe.just: other tools use .vibe/ too (Mistral's vibe agent).
pub fn has_old_platform(root: &Path) -> bool {
    root.join(OLD_PLATFORM_DIR).join("vibe.just").is_file() && !root.join(PLATFORM_DIR).exists()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The container's name and https://<name>.vibe.iiad.cc.
    pub name: String,
    /// Size of the /data volume.
    #[serde(default = "default_data_size")]
    pub data_size: String,
    /// How to build and run an app that isn't shaped like the template
    /// (app/ + deploy/setup.sh). Without it, the template's shape.
    pub deploy: Option<Deploy>,
}

/// `[deploy]` in vibe-at-home.toml: any stack, described by a few commands.
/// The CLI turns it into the same deploy/setup.sh + app.service a template
/// app has, so the container side doesn't know the difference.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Deploy {
    /// The folder copied to /srv/app, relative to the repo root.
    #[serde(default = "default_source")]
    pub source: String,
    /// Debian packages to install before building.
    #[serde(default)]
    pub packages: Vec<String>,
    /// Shell commands run as root in /srv/app on every deploy, after the
    /// code is copied (install dependencies, build).
    #[serde(default)]
    pub build: Option<String>,
    /// The command that runs the app, as user `app` in /srv/app, with PORT
    /// (8080) and DATA_DIR (/data) set and the secrets in the environment.
    pub start: String,
    /// A path that answers 2xx once the app is up, checked inside the
    /// container. Without it, any HTTP answer on port 8080 will do.
    #[serde(default)]
    pub health: Option<String>,
}

fn default_source() -> String {
    ".".into()
}

fn default_data_size() -> String {
    "5GiB".into()
}

/// An app repo: its root and settings.
pub struct App {
    pub root: PathBuf,
    pub config: Config,
}

impl App {
    /// The app repo this folder is in (the nearest folder up with a
    /// vibe-at-home.toml).
    pub fn find() -> Result<App> {
        let cwd = std::env::current_dir()?;
        let root = cwd
            .ancestors()
            .find(|d| d.join(CONFIG_FILE).is_file())
            .with_context(|| format!("no {CONFIG_FILE} here or in any folder above: run this in an app's repo"))?
            .to_path_buf();
        let config = load(&root)?;
        Ok(App { root, config })
    }

    pub fn name(&self) -> &str {
        &self.config.name
    }

    pub fn url(&self) -> String {
        url(&self.config.name)
    }

    pub fn volume(&self) -> String {
        format!("{}-data", self.config.name)
    }

    /// Who owns the container: the repo's origin, else its folder.
    pub fn owner(&self) -> String {
        crate::util::git(&self.root, &["remote", "get-url", "origin"])
            .unwrap_or_else(|_| self.root.display().to_string())
    }

    /// Shaped like the template (app/, deploy/setup.sh, .vibe-at-home/),
    /// rather than described by [deploy].
    pub fn is_template(&self) -> bool {
        self.config.deploy.is_none()
    }

    /// Check the name before it reaches Incus.
    pub fn check_name(&self) -> Result<()> {
        if let Some(problem) = name_problem(&self.config.name) {
            bail!("{problem} (name in {CONFIG_FILE})");
        }
        Ok(())
    }
}

pub fn load(root: &Path) -> Result<Config> {
    let path = root.join(CONFIG_FILE);
    let config: Config =
        toml::from_str(&std::fs::read_to_string(&path)?).with_context(|| format!("can't read {}", path.display()))?;
    if let Some(d) = &config.deploy {
        if let Some(p) = d.packages.iter().find(|p| {
            p.is_empty() || !p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+-.".contains(c))
        }) {
            bail!("'{p}' isn't a Debian package name ([deploy] packages in {CONFIG_FILE})");
        }
        if d.start.trim().is_empty() {
            bail!("[deploy] start in {CONFIG_FILE} is empty");
        }
        if d.health.as_deref().is_some_and(|h| !h.starts_with('/')) {
            bail!("[deploy] health in {CONFIG_FILE} must be a path starting with /");
        }
        let source = Path::new(&d.source);
        if source.is_absolute() || source.components().any(|c| c == std::path::Component::ParentDir) {
            bail!("[deploy] source in {CONFIG_FILE} must be a folder inside the repo");
        }
    }
    Ok(config)
}

pub fn url(name: &str) -> String {
    format!("https://{name}.{DOMAIN}")
}

/// What's wrong with an app name, if anything.
pub fn name_problem(name: &str) -> Option<String> {
    let ok = !name.is_empty()
        && name.len() <= 30
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !name.ends_with('-')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if name == "change-me" {
        Some("the app has no name yet".into())
    } else if !ok {
        Some(format!("'{name}' isn't a valid app name: lowercase letters, digits and dashes, starting with a letter, at most 30"))
    } else if RESERVED.contains(&name) {
        Some(format!("'{name}' is taken by the platform"))
    } else {
        None
    }
}
