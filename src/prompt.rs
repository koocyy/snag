//! Small prompts shown right under the command's output (not full screen).
//! They read keys from the terminal itself, since stdin is the pipe, and
//! write to stderr, so `cmd | snag > out.txt` still gives a clean file.

use crate::keys;
use crate::store::{self, Store};
use anyhow::Result;
use ratatui::crossterm::cursor::{MoveToColumn, RestorePosition, SavePosition};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::crossterm::queue;
use ratatui::crossterm::style::{Color, Print, PrintStyledContent, Stylize};
use ratatui::crossterm::terminal::{self, Clear, ClearType};
use std::io::{self, Write};

pub enum Choice {
    All,
    Pick,
    Skip,
}

struct RawMode;

impl RawMode {
    fn on() -> Result<Self> {
        terminal::enable_raw_mode()?;
        Ok(RawMode)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

/// Is there a terminal to ask questions on?
pub fn available() -> bool {
    RawMode::on().is_ok()
}

fn next_key() -> Result<KeyEvent> {
    loop {
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            return Ok(keys::normalize(key));
        }
    }
}

fn is_cancel(key: &KeyEvent) -> bool {
    key.code == KeyCode::Esc || (keys::ctrl(key) && key.code == KeyCode::Char('c'))
}

pub fn choose(summary: &str, accent: Color) -> Result<Choice> {
    let _raw = RawMode::on()?;
    let mut err = io::stderr();
    queue!(
        err,
        Print("\r\n"),
        PrintStyledContent(format!("snag ▸ {summary}").with(accent).bold()),
        Print("\r\nSave to a note?  "),
        PrintStyledContent("y".bold()),
        Print(" all   "),
        PrintStyledContent("p".bold()),
        Print(" pick lines   "),
        PrintStyledContent("n".bold()),
        Print(" no  "),
    )?;
    err.flush()?;
    let choice = loop {
        let key = next_key()?;
        if is_cancel(&key) {
            break Choice::Skip;
        }
        match key.code {
            KeyCode::Char('y' | 'Y') | KeyCode::Enter => break Choice::All,
            KeyCode::Char('p' | 'P') => break Choice::Pick,
            KeyCode::Char('n' | 'N' | 'q') => break Choice::Skip,
            _ => {}
        }
    };
    queue!(err, Print("\r\n"))?;
    err.flush()?;
    Ok(choice)
}

/// Ask which note to save into, starting from `default`. Tab cycles through
/// existing notes whose title contains what's typed. None if cancelled.
pub fn ask_title(store: &Store, default: &str) -> Result<Option<String>> {
    let titles: Vec<String> = store.list()?.into_iter().map(|n| n.title).collect();
    let _raw = RawMode::on()?;
    let mut err = io::stderr();
    let mut text = default.to_string();
    let mut completing: Option<(String, usize)> = None; // (what was typed, next match)
    let label = "Note title: ";

    loop {
        let title = store::clean_title(&text);
        let hint = match () {
            _ if text.trim().is_empty() => "",
            _ if store.exists(&title) => "  ↳ adds to this note",
            _ => "  ↳ new note",
        };
        let width = terminal::size().map_or(80, |(w, _)| w as usize);
        let room = width.saturating_sub(label.len() + hint.chars().count() + 1).max(10);
        queue!(
            err,
            MoveToColumn(0),
            Clear(ClearType::CurrentLine),
            PrintStyledContent(label.bold()),
            Print(tail(&text, room)),
            SavePosition,
            PrintStyledContent(hint.dark_grey()),
            RestorePosition,
        )?;
        err.flush()?;

        let key = next_key()?;
        if is_cancel(&key) {
            queue!(err, Print("\r\n"))?;
            err.flush()?;
            return Ok(None);
        }
        match key.code {
            KeyCode::Enter if !text.trim().is_empty() => {
                queue!(err, Print("\r\n"))?;
                err.flush()?;
                return Ok(Some(title));
            }
            KeyCode::Tab => {
                let (typed, next) = completing.get_or_insert_with(|| (text.to_lowercase(), 0));
                let hits: Vec<&String> =
                    titles.iter().filter(|t| t.to_lowercase().contains(typed.as_str())).collect();
                if !hits.is_empty() {
                    text = hits[*next % hits.len()].clone();
                    *next += 1;
                }
                continue;
            }
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char('u') if keys::ctrl(&key) => text.clear(),
            KeyCode::Char(c) if !keys::ctrl(&key) => text.push(c),
            _ => {}
        }
        completing = None;
    }
}

/// The end of `s`, at most `room` characters, so long titles stay on one line.
fn tail(s: &str, room: usize) -> String {
    let len = s.chars().count();
    if len <= room {
        return s.to_string();
    }
    let keep: String = s.chars().skip(len + 1 - room).collect();
    format!("…{keep}")
}
