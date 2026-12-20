//! vibe-at-home: deploy vibe-coded apps to the homelab.

mod app;
mod deploy;
mod doctor;
mod incus;
mod skill;
mod source;
mod template;
mod util;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::app::App;

/// Deploy vibe-coded apps to the homelab: one container per app, live at
/// https://<app>.vibe.iiad.cc. Run the app commands in the app's repo.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check this Mac's setup, the connection to the homelab and the app repo
    Doctor,
    /// Start a new app repo from the template
    New {
        /// The app's name: the container and https://<name>.vibe.iiad.cc
        name: String,
        /// The folder to create it in (default: ./<name>); empty, or an empty clone
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Bring the platform files (.vibe-at-home/) up to date, and say what changed
    Update,
    /// Install (or update) the vibe-at-home skill in your home folder, for Codex and Claude
    InstallSkill,
    /// Create the app if needed, copy the code and secrets, set up and build in the container, check the URL
    Deploy,
    /// Is the container running, and does the URL answer?
    Status,
    /// The app's recent log lines
    Logs {
        /// How many lines
        #[arg(short = 'n', long, default_value_t = 100)]
        lines: u32,
        /// Keep showing new lines (for a person; never ends on its own)
        #[arg(short, long)]
        follow: bool,
    },
    /// Restart the app (without redeploying)
    Restart,
    /// Run one command in the container, e.g. `vibe-at-home exec -- ls -la /data`
    Exec {
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<String>,
    },
    /// Open a shell in the container (for a person, not an agent)
    Shell,
    /// Snapshot /data now (it's also snapshotted daily; snapshots are kept two weeks)
    Snapshot {
        /// The snapshot's name (default: manual-<date>-<time>)
        name: Option<String>,
    },
    /// Copy /data to this Mac as a .tar.gz (in ~/vibe-backups/<app>/)
    PullData,
    /// The app's secrets (secrets.enc.yaml)
    #[command(subcommand)]
    Secrets(Secrets),
    /// Delete the container (keeps /data; deploy makes a new one)
    Destroy {
        /// Don't ask (only once the person has agreed)
        #[arg(long)]
        yes: bool,
    },
    /// Delete /data and all its snapshots. Cannot be undone.
    DestroyData {
        /// Don't ask (only once the person has agreed)
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum Secrets {
    /// Edit them: opens them decrypted in an editor, encrypts on save
    Edit,
    /// List their names (never the values)
    List,
}

fn main() -> ExitCode {
    // Die quietly when the reader goes away (`vibe-at-home logs | head`),
    // like other command-line tools, instead of panicking.
    // SAFETY: setting a signal to its default action, before any threads.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let cli = Cli::parse();
    let result = match cli.command {
        Cmd::Doctor => doctor::doctor().map(|ok| if ok { 0 } else { 1 }),
        Cmd::New { name, dir } => template::new(&name, dir).map(|_| 0),
        Cmd::Update => template::update().map(|_| 0),
        Cmd::InstallSkill => skill::install().map(|_| 0),
        cmd => App::find().and_then(|app| run(&app, cmd)),
    };
    match result {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("vibe-at-home: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(app: &App, cmd: Cmd) -> anyhow::Result<i32> {
    match cmd {
        Cmd::Deploy => deploy::deploy(app)?,
        Cmd::Status => deploy::status(app)?,
        Cmd::Logs { lines, follow } => deploy::logs(app, lines, follow)?,
        Cmd::Restart => deploy::restart(app)?,
        Cmd::Exec { command } => return deploy::exec(app, &command),
        Cmd::Shell => deploy::shell(app)?,
        Cmd::Snapshot { name } => deploy::snapshot(app, name)?,
        Cmd::PullData => deploy::pull_data(app)?,
        Cmd::Secrets(Secrets::Edit) => deploy::secrets_edit(app)?,
        Cmd::Secrets(Secrets::List) => deploy::secrets_list(app)?,
        Cmd::Destroy { yes } => deploy::destroy(app, yes)?,
        Cmd::DestroyData { yes } => deploy::destroy_data(app, yes)?,
        Cmd::Doctor | Cmd::New { .. } | Cmd::Update | Cmd::InstallSkill => unreachable!(),
    }
    Ok(0)
}
