mod app;
mod capture;
mod keys;
mod look;
mod picker;
mod prompt;
mod redact;
mod screen;
mod settings;
mod splash;
mod store;
mod update;
mod upstream;

use clap::{Parser, Subcommand};
use std::io::IsTerminal;

/// Terminal notes. Pipe any command into snag to save its output to a note.
#[derive(Parser)]
#[command(
    version,
    after_help = "Examples:
  snag                               open your notes
  nmap -sV 10.0.0.5 | snag           show the scan, then offer to save it
  nmap -sV 10.0.0.5 | snag -n box1   save into the note \"box1\" (appends)
  nmap -sV 10.0.0.5 | snag -yn box1  same, without asking
  snag update                        install the newest version

Notes are plain Markdown files. Set SNAG_DIR to keep them somewhere else.
Press s in the notes app for settings."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Note to save piped output to (appends if it already exists)
    #[arg(short, long, value_name = "TITLE")]
    note: Option<String>,

    /// Save piped output without asking
    #[arg(short, long)]
    yes: bool,

    /// Print the folder where notes are stored
    #[arg(long)]
    dir: bool,

    /// Open the notes app without the logo animation
    #[arg(long, env = "SNAG_NO_SPLASH")]
    no_splash: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Install the newest version of snag over this one
    Update,
}

fn main() -> anyhow::Result<()> {
    update::tidy(); // first: --version and --help end inside parse()
    let cli = Cli::parse();
    if let Some(Command::Update) = cli.command {
        if let Err(e) = update::run() {
            eprintln!("snag: {e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let store = store::Store::open()?;
    let settings = settings::Settings::load();

    if cli.dir {
        println!("{}", store.dir().display());
        return Ok(());
    }

    if std::io::stdin().is_terminal() {
        // Ask about new releases in the background, at most once a day.
        let check = settings.update_notice.then(update::Check::start);
        app::run(&store, settings, !cli.no_splash && settings.splash, check)
    } else {
        capture::run(
            &store,
            &settings,
            capture::Options {
                note: cli.note,
                yes: cli.yes || settings.piped == settings::Piped::SaveAll,
            },
        )
    }
}
