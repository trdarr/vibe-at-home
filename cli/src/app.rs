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
/// Where it was before the rename.
pub const OLD_PLATFORM_DIR: &str = ".vibe";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The container's name and https://<name>.vibe.iiad.cc.
    pub name: String,
    /// Size of the /data volume.
    #[serde(default = "default_data_size")]
    pub data_size: String,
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
    toml::from_str(&std::fs::read_to_string(&path)?).with_context(|| format!("can't read {}", path.display()))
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
