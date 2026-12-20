//! Where the template and the platform's changelog come from: the platform
//! repo on GitHub (public, so no login), or a local checkout of it
//! (`VIBE_AT_HOME_SOURCE=<path>`, for trying platform changes before pushing).
//!
//! A platform revision is the latest commit that changed
//! `template/.vibe-at-home/`; app repos record it in `.vibe-at-home/REVISION`.

use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::app::PLATFORM_REPO;
use crate::util::{git, web};

pub const PLATFORM_PATH: &str = "template/.vibe-at-home";

pub enum Source {
    GitHub,
    Local(PathBuf),
}

pub struct Entry {
    pub sha: String,
    pub message: String,
}

/// A file from the template, its path relative to `template/`.
pub struct File {
    pub path: PathBuf,
    pub mode: u32,
    pub data: Vec<u8>,
    /// A symlink's target (then `data` is empty).
    pub link: Option<PathBuf>,
}

#[derive(Deserialize)]
struct GhCommit {
    sha: String,
    commit: GhCommitInner,
}

#[derive(Deserialize)]
struct GhCommitInner {
    message: String,
}

impl Source {
    pub fn from_env() -> Source {
        match std::env::var_os("VIBE_AT_HOME_SOURCE") {
            Some(p) if !p.is_empty() => Source::Local(p.into()),
            _ => Source::GitHub,
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Source::GitHub => PLATFORM_REPO.to_string(),
            Source::Local(p) => format!("{} (VIBE_AT_HOME_SOURCE)", p.display()),
        }
    }

    /// The commit to take the template from: the tip of main.
    pub fn head(&self) -> Result<String> {
        match self {
            Source::GitHub => Ok(gh_commits("sha=main&per_page=1")?.remove(0).sha),
            Source::Local(p) => git(p, &["rev-parse", "HEAD"]),
        }
    }

    /// The latest platform revision at or before `at`.
    pub fn revision(&self, at: &str) -> Result<String> {
        let rev = match self {
            Source::GitHub => gh_commits(&format!("sha={at}&path={PLATFORM_PATH}&per_page=1"))?
                .into_iter()
                .next()
                .map(|c| c.sha)
                .unwrap_or_default(),
            Source::Local(p) => git(p, &["log", "-1", "--format=%H", at, "--", PLATFORM_PATH])?,
        };
        if rev.is_empty() {
            bail!("{} has no {PLATFORM_PATH}/", self.describe());
        }
        Ok(rev)
    }

    /// Platform commits from `latest` back to (not including) `since`,
    /// newest first. Without `since`, all of them.
    pub fn changelog(&self, latest: &str, since: Option<&str>) -> Result<Vec<Entry>> {
        let all: Vec<Entry> = match self {
            Source::GitHub => gh_commits(&format!("sha={latest}&path={PLATFORM_PATH}&per_page=100"))?
                .into_iter()
                .map(|c| Entry { sha: c.sha, message: c.commit.message })
                .collect(),
            Source::Local(p) => git(p, &["log", "--format=%H%x00%B%x01", latest, "--", PLATFORM_PATH])?
                .split('\x01')
                .filter_map(|e| e.trim_start().split_once('\0'))
                .map(|(sha, msg)| Entry { sha: sha.to_string(), message: msg.trim().to_string() })
                .collect(),
        };
        Ok(all.into_iter().take_while(|e| Some(e.sha.as_str()) != since).collect())
    }

    /// The files under `template/` at a commit.
    pub fn template(&self, at: &str) -> Result<Vec<File>> {
        let archive: Vec<u8> = match self {
            Source::GitHub => {
                let resp = web()
                    .get(format!("https://api.github.com/repos/{PLATFORM_REPO}/tarball/{at}"))
                    .timeout(std::time::Duration::from_secs(120))
                    .send()?
                    .error_for_status()?;
                let mut out = Vec::new();
                flate2::read::GzDecoder::new(resp).read_to_end(&mut out)?;
                out
            }
            Source::Local(p) => {
                let out = std::process::Command::new("git")
                    .arg("-C")
                    .arg(p)
                    .args(["archive", "--format=tar", at, "template"])
                    .output()?;
                if !out.status.success() {
                    bail!("git archive: {}", String::from_utf8_lossy(&out.stderr).trim());
                }
                out.stdout
            }
        };
        // GitHub's tarball has a top folder (<owner>-<repo>-<sha>/); git
        // archive doesn't.
        let skip = matches!(self, Source::GitHub) as usize;
        let mut files = Vec::new();
        let mut tar = tar::Archive::new(archive.as_slice());
        for entry in tar.entries()? {
            let mut entry = entry?;
            let kind = entry.header().entry_type();
            if !kind.is_file() && !kind.is_symlink() {
                continue;
            }
            let link = if kind.is_symlink() { entry.link_name()?.map(|l| l.into_owned()) } else { None };
            let path = entry.path()?.into_owned();
            let mut parts = path.components().skip(skip);
            if parts.next().map(|c| c.as_os_str()) != Some("template".as_ref()) {
                continue;
            }
            let rel: PathBuf = parts.collect();
            let mode = entry.header().mode()?;
            let mut data = Vec::new();
            entry.read_to_end(&mut data)?;
            files.push(File { path: rel, mode, data, link });
        }
        if files.is_empty() {
            bail!("no template/ in {} at {at}", self.describe());
        }
        Ok(files)
    }
}

fn gh_commits(query: &str) -> Result<Vec<GhCommit>> {
    let commits: Vec<GhCommit> = web()
        .get(format!("https://api.github.com/repos/{PLATFORM_REPO}/commits?{query}"))
        .header("Accept", "application/vnd.github+json")
        .send()?
        .error_for_status()
        .with_context(|| format!("can't read {PLATFORM_REPO}'s history on GitHub"))?
        .json()?;
    if commits.is_empty() {
        bail!("{PLATFORM_REPO} has no matching commits");
    }
    Ok(commits)
}

/// Write template files under `dest`, keeping the executable bit and symlinks.
pub fn write_files(files: &[File], dest: &Path, filter: impl Fn(&Path) -> bool) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    for f in files.iter().filter(|f| filter(&f.path)) {
        let path = dest.join(&f.path);
        std::fs::create_dir_all(path.parent().unwrap())?;
        if let Some(target) = &f.link {
            // Replace whatever is there (a link, a file, a copied folder).
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() => std::fs::remove_dir_all(&path)?,
                Ok(_) => std::fs::remove_file(&path)?,
                Err(_) => {}
            }
            std::os::unix::fs::symlink(target, &path).with_context(|| format!("can't link {}", path.display()))?;
            continue;
        }
        std::fs::write(&path, &f.data).with_context(|| format!("can't write {}", path.display()))?;
        let mode = if f.mode & 0o111 != 0 { 0o755 } else { 0o644 };
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode))?;
    }
    Ok(())
}

/// A commit message as a changelog entry: without trailers, indented.
pub fn format_entry(e: &Entry) -> String {
    let body: Vec<&str> = e
        .message
        .lines()
        .filter(|l| !l.starts_with("Co-Authored-By:") && !l.starts_with("Signed-off-by:"))
        .collect();
    let body: Vec<String> = body.join("\n").trim_end().lines().map(|l| if l.is_empty() { String::new() } else { format!("    {l}") }).collect();
    let body = body.join("\n");
    let body = body.trim_start();
    format!("- {} {}", &e.sha[..10.min(e.sha.len())], body)
}
