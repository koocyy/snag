//! Full-screen terminal setup and teardown.

use anyhow::Result;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use std::io::Write;
use std::ops::{Deref, DerefMut};

/// A full-screen TUI drawn on `W`: stdout for the notes app, stderr for the line
/// picker (so a pipe on stdout stays clean). Puts the terminal back when dropped.
pub struct Screen<W: Write> {
    term: Terminal<CrosstermBackend<W>>,
}

impl<W: Write> Screen<W> {
    pub fn new(out: W) -> Result<Self> {
        let mut term = Terminal::new(CrosstermBackend::new(out))?;
        enter(term.backend_mut())?;
        redraw_all(&mut term)?;
        Ok(Self { term })
    }

    /// Hand the terminal back to the shell for a while, e.g. to run $EDITOR.
    pub fn suspend(&mut self) {
        leave(self.term.backend_mut());
    }

    pub fn resume(&mut self) -> Result<()> {
        enter(self.term.backend_mut())?;
        redraw_all(&mut self.term)?;
        Ok(())
    }
}

/// Wipe the screen and make the next draw repaint everything. (Not
/// `Terminal::clear`: that asks the terminal for its cursor position, and some
/// terminals never answer.)
fn redraw_all<W: Write>(term: &mut Terminal<CrosstermBackend<W>>) -> Result<()> {
    let area = term.size()?.into();
    term.resize(area)?;
    Ok(())
}

fn enter(out: &mut impl Write) -> Result<()> {
    terminal::enable_raw_mode()?;
    if let Err(e) = execute!(out, EnterAlternateScreen) {
        let _ = terminal::disable_raw_mode();
        return Err(e.into());
    }
    Ok(())
}

fn leave(out: &mut impl Write) {
    let _ = terminal::disable_raw_mode();
    let _ = execute!(out, LeaveAlternateScreen, Show);
}

impl<W: Write> Drop for Screen<W> {
    fn drop(&mut self) {
        leave(self.term.backend_mut());
    }
}

impl<W: Write> Deref for Screen<W> {
    type Target = Terminal<CrosstermBackend<W>>;
    fn deref(&self) -> &Self::Target {
        &self.term
    }
}

impl<W: Write> DerefMut for Screen<W> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.term
    }
}
