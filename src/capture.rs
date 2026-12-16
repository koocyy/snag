//! Pipe mode: `some-command | snag`.
//!
//! The command's output goes straight through to the screen. When the command
//! ends, snag asks whether to keep it (all of it, or only the lines you pick)
//! and appends it to a note.

use crate::settings::Settings;
use crate::store::{self, Store};
use crate::{picker, prompt, upstream};
use anyhow::Result;
use std::io::{self, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Options {
    pub note: Option<String>,
    pub yes: bool,
}

pub fn run(store: &Store, settings: &Settings, opts: Options) -> Result<()> {
    // Ctrl+C in a pipeline hits every command in it. Let the command die but keep
    // snag alive, so a scan you stopped early can still be saved.
    let interrupted = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&interrupted);
    let _ = ctrlc::set_handler(move || flag.store(true, Ordering::SeqCst));

    let (raw, commands) = pass_through()?;
    let lines = to_lines(&raw);
    if lines.is_empty() {
        return Ok(());
    }

    let source = if commands.is_empty() { "piped output".to_string() } else { commands.join(" | ") };
    let default_title = opts
        .note
        .clone()
        .or_else(|| commands.first().cloned())
        .unwrap_or_else(|| format!("capture {}", chrono::Local::now().format("%Y-%m-%d %H.%M")));

    if opts.yes {
        return save(store, &store::clean_title(&default_title), &source, &lines);
    }
    if !prompt::available() {
        eprintln!("snag: no terminal to ask on, so nothing was saved (add -y to save without asking)");
        return Ok(());
    }

    let mut summary = format!("{} lines from {source}", lines.len());
    if interrupted.load(Ordering::SeqCst) {
        summary.push_str(" (stopped early)");
    }

    let chosen = loop {
        match prompt::choose(&summary, settings.accent.term_color())? {
            prompt::Choice::All => break lines,
            prompt::Choice::Pick => {
                if let Some(picked) = picker::pick(&lines, &source, settings)? {
                    break picked;
                }
            }
            prompt::Choice::Skip => {
                eprintln!("snag: not saved");
                return Ok(());
            }
        }
    };

    let title = match opts.note {
        Some(title) => store::clean_title(&title),
        None => match prompt::ask_title(store, &default_title)? {
            Some(title) => title,
            None => {
                eprintln!("snag: not saved");
                return Ok(());
            }
        },
    };
    save(store, &title, &source, &chosen)
}

fn save(store: &Store, title: &str, source: &str, lines: &[String]) -> Result<()> {
    let verb = if store.exists(title) { "added" } else { "saved" };
    store.append(title, &store::capture_block(source, lines))?;
    let s = if lines.len() == 1 { "" } else { "s" };
    eprintln!("snag: {verb} {} line{s} to \"{title}\"", lines.len());
    Ok(())
}

/// Copy stdin to stdout as it arrives and keep a copy. Also look up which command
/// is feeding us: at startup (in case it's quick and gone by the time it writes)
/// and again once its output arrives (in case it hadn't started yet).
fn pass_through() -> Result<(Vec<u8>, Vec<String>)> {
    let mut commands = upstream::commands();
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let mut echo = true;
    let mut raw = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        let n = match input.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if raw.is_empty() {
            let now_running = upstream::commands();
            if !now_running.is_empty() {
                commands = now_running;
            }
        }
        if echo {
            echo = write_through(&mut out, &buf[..n]);
        }
        raw.extend_from_slice(&buf[..n]);
    }
    Ok((raw, commands))
}

/// Returns false once stdout is gone (e.g. `| snag | head`), so we stop echoing
/// but keep capturing.
fn write_through(out: &mut impl Write, bytes: &[u8]) -> bool {
    let written = out.write_all(bytes).or_else(|e| {
        // Windows consoles refuse bytes that aren't UTF-8; show them best-effort.
        if e.kind() == io::ErrorKind::InvalidData {
            out.write_all(String::from_utf8_lossy(bytes).as_bytes())
        } else {
            Err(e)
        }
    });
    written.and_then(|_| out.flush()).is_ok()
}

/// Raw terminal output to plain lines: colour codes removed, lines redrawn with
/// '\r' (progress bars) reduced to what was last on screen, blank edges trimmed.
pub fn to_lines(raw: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(raw);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let shown = line.rsplit('\r').next().unwrap_or(line);
            strip_ansi(shown).trim_end().to_string()
        })
        .collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
    lines.drain(..first);
    lines
}

/// Remove ANSI escape sequences (colours, cursor moves, window titles) and other
/// control characters, keeping tabs.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                // CSI: parameters, then one final byte in '@'..='~'
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                // OSC: ends with BEL or ESC \
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {} // two-character escape: drop both
            },
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_colours_and_keeps_tabs() {
        let lines = to_lines(b"\x1b[1;32m22/tcp\x1b[0m\topen\n\x1b]0;title\x07ssh\n");
        assert_eq!(lines, ["22/tcp\topen", "ssh"]);
    }

    #[test]
    fn progress_lines_keep_their_final_state() {
        let lines = to_lines(b"Scanning 10%\rScanning 55%\rScanning done\r\nnext\r\n");
        assert_eq!(lines, ["Scanning done", "next"]);
    }

    #[test]
    fn trims_blank_lines_at_the_edges_only() {
        let lines = to_lines(b"\n\nhost a\n\nhost b\n\n\n");
        assert_eq!(lines, ["host a", "", "host b"]);
    }
}
