//! `new` (a new app repo from the template) and `update` (bring an app's
//! platform files up to date, and say what changed).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::app::{self, CONFIG_FILE, OLD_PLATFORM_DIR, PLATFORM_DIR, SKILL_LINKS};
use crate::source::{Source, format_entry, write_files};
use crate::util::{git, step};

pub fn new(name: &str, dir: Option<PathBuf>) -> Result<()> {
    if let Some(problem) = app::name_problem(name) {
        bail!("{problem}");
    }
    let dest = dir.unwrap_or_else(|| PathBuf::from(name));
    if dest.exists() {
        let stray: Vec<_> = std::fs::read_dir(&dest)?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .filter(|n| n != ".git")
            .collect();
        if !stray.is_empty() {
            bail!("{} isn't empty: start a new app in a new (or freshly cloned, empty) folder", dest.display());
        }
    } else {
        std::fs::create_dir_all(&dest)?;
    }
    if !dest.join(".git").exists() {
        // SHA-256, like every app repo (gh repo create --hash-algorithm sha256).
        git(&dest, &["init", "-q", "--object-format=sha256", "-b", "main"])?;
    }

    let source = Source::from_env();
    step(&format!("copying the template from {}", source.describe()));
    let head = source.head()?;
    let revision = source.revision(&head)?;
    let files = source.template(&head)?;
    write_files(&files, &dest, |_| true)?;
    std::fs::write(dest.join(PLATFORM_DIR).join("REVISION"), format!("{revision}\n"))?;
    set_name(&dest, name)?;

    println!("New app {name} in {} ({} → {}).", dest.display(), short(&revision), app::url(name));
    println!("Next: put the age public key in .sops.yaml, commit, and push to a new GitHub repo.");
    Ok(())
}

/// Put the name into the template's vibe-at-home.toml, keeping its comments.
fn set_name(root: &Path, name: &str) -> Result<()> {
    let path = root.join(CONFIG_FILE);
    let text = std::fs::read_to_string(&path)?;
    let mut done = false;
    let out: Vec<String> = text
        .lines()
        .map(|l| {
            if !done && l.trim_start().starts_with("name") && l.contains('=') {
                done = true;
                format!("name = \"{name}\"")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !done {
        bail!("the template's {CONFIG_FILE} has no name line");
    }
    std::fs::write(&path, out.join("\n") + "\n")?;
    Ok(())
}

pub fn update() -> Result<()> {
    let root = PathBuf::from(git(&std::env::current_dir()?, &["rev-parse", "--show-toplevel"]).context("not in a git repo")?);
    if root.join("template").join(PLATFORM_DIR).is_dir() {
        bail!("This is the platform repo itself: nothing to update.");
    }
    let migrating = root.join(OLD_PLATFORM_DIR).is_dir() && !root.join(PLATFORM_DIR).exists();
    if !migrating && !root.join(CONFIG_FILE).is_file() {
        bail!("{} isn't an app repo (no {CONFIG_FILE})", root.display());
    }
    if !migrating && app::load(&root)?.deploy.is_some() {
        bail!("This app is described by [deploy] in {CONFIG_FILE}, not made from the template: it has no platform files to update. The CLI itself updates with brew upgrade vibe-at-home.");
    }
    let old = std::fs::read_to_string(root.join(PLATFORM_DIR).join("REVISION")).unwrap_or_default().trim().to_string();

    let source = Source::from_env();
    let head = source.head()?;
    let latest = source.revision(&head)?;
    let files = source.template(&latest)?;
    if !files.iter().any(|f| f.path.starts_with(PLATFORM_DIR)) {
        bail!("the template has no {PLATFORM_DIR}/; not updating");
    }

    if migrating {
        migrate(&root, &files)?;
    }
    let dir = root.join(PLATFORM_DIR);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    write_files(&files, &root, |p| p.starts_with(PLATFORM_DIR) || SKILL_LINKS.iter().any(|l| p == Path::new(l)))?;
    std::fs::write(dir.join("REVISION"), format!("{latest}\n"))?;

    if old == latest {
        println!("Platform files already up to date ({}).", short(&latest));
        return Ok(());
    }
    if old.is_empty() && !migrating {
        // A repo copied from the template without its REVISION: it already
        // has everything.
        println!("Platform files recorded at {}. Commit {PLATFORM_DIR}/REVISION.", short(&latest));
        return Ok(());
    }
    println!("Platform files updated: {} → {}", if old.is_empty() { "vibe-template" } else { short(&old) }, short(&latest));
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["status", "--short", "--", PLATFORM_DIR, OLD_PLATFORM_DIR, CONFIG_FILE, "justfile", ".agents", ".claude"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim_end().to_string())
        .unwrap_or_default();
    if !status.is_empty() {
        println!("{status}");
    }
    // The commit messages are the changelog: they say if the app needs changes too.
    println!("\nWhat changed in the platform (newest first):");
    for entry in source.changelog(&latest, (!old.is_empty()).then_some(old.as_str()))? {
        println!("{}", format_entry(&entry));
    }
    println!("\nMake any app changes these ask for, then commit everything (with {PLATFORM_DIR}/REVISION).");
    Ok(())
}

/// From the template's .vibe/ and justfile settings to .vibe-at-home/ and
/// vibe-at-home.toml.
fn migrate(root: &Path, files: &[crate::source::File]) -> Result<()> {
    step(&format!("moving the platform from {OLD_PLATFORM_DIR}/ to {PLATFORM_DIR}/"));
    let justfile_path = root.join("justfile");
    let justfile = std::fs::read_to_string(&justfile_path).unwrap_or_default();
    let setting = |key: &str| {
        justfile.lines().find_map(|l| {
            let rest = l.trim().strip_prefix(key)?.trim_start().strip_prefix(":=")?;
            Some(rest.trim().trim_matches('"').to_string())
        })
    };
    let name = setting("app").context("no `app := \"…\"` in the justfile")?;
    let data_size = setting("data_size").unwrap_or_else(|| "5GiB".into());

    // The template's vibe-at-home.toml, with this app's settings.
    let template_toml = files
        .iter()
        .find(|f| f.path == Path::new(CONFIG_FILE))
        .context("the template has no vibe-at-home.toml")?;
    let toml_text: String = String::from_utf8(template_toml.data.clone())?
        .lines()
        .map(|l| {
            if l.starts_with("name =") {
                format!("name = \"{name}\"")
            } else if l.starts_with("data_size =") {
                format!("data_size = \"{data_size}\"")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(root.join(CONFIG_FILE), toml_text + "\n")?;

    // The justfile keeps the app's own recipes. The import, the settings and
    // the comment lines right above them go.
    let lines: Vec<&str> = justfile.lines().collect();
    let mut keep = vec![true; lines.len()];
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.starts_with("import '.vibe/") || t.starts_with("app :=") || t.starts_with("data_size :=") {
            keep[i] = false;
            let mut j = i;
            while j > 0 && lines[j - 1].trim_start().starts_with('#') {
                j -= 1;
                keep[j] = false;
            }
        }
    }
    let mut out = String::new();
    let mut blank = true;
    for (l, k) in lines.iter().zip(keep) {
        // Don't leave runs of blank lines where the settings were.
        if !k || (l.trim().is_empty() && blank) {
            continue;
        }
        blank = l.trim().is_empty();
        out.push_str(l);
        out.push('\n');
    }
    std::fs::write(&justfile_path, out)?;
    std::fs::remove_dir_all(root.join(OLD_PLATFORM_DIR))?;
    println!("  {CONFIG_FILE}: name = \"{name}\", data_size = \"{data_size}\" (from the justfile)");
    Ok(())
}

fn short(sha: &str) -> &str {
    &sha[..10.min(sha.len())]
}
