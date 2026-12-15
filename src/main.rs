mod app;
mod capture;
mod keys;
mod picker;
mod prompt;
mod redact;
mod screen;
mod splash;
mod store;
mod upstream;

use clap::Parser;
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

Notes are plain Markdown files. Set SNAG_DIR to keep them somewhere else."
)]
struct Cli {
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

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let store = store::Store::open()?;

    if cli.dir {
        println!("{}", store.dir().display());
        return Ok(());
    }

    if std::io::stdin().is_terminal() {
        app::run(&store, !cli.no_splash)
    } else {
        capture::run(
            &store,
            capture::Options {
                note: cli.note,
                yes: cli.yes,
            },
        )
    }
}
