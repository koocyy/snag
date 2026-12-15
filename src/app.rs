//! The notes app: note list on the left, preview on the right, built-in editor.

use crate::keys;
use crate::picker::help_line;
use crate::screen::Screen;
use crate::store::{self, Note, Store};
use anyhow::{Result, bail};
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph, Wrap};
use ratatui_textarea::TextArea;
use std::io;
use std::path::Path;
use std::time::SystemTime;

const ACCENT: Color = Color::Cyan;

enum Mode {
    Browse,
    Search,
    NewNote(String),
    Rename(String),
    ConfirmDelete,
    Edit { title: String, editor: Box<TextArea<'static>> },
}

pub fn run(store: &Store, splash: bool) -> Result<()> {
    let mut app = App::new(store)?;
    let mut screen = Screen::new(io::stdout())?;
    if splash {
        crate::splash::play(&mut screen, |f| app.render(f))?;
    }
    while !app.quit {
        screen.draw(|f| app.render(f))?;
        let Event::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.handle(keys::normalize(key)) {
            Ok(None) => {}
            Ok(Some(title)) => {
                screen.suspend();
                let edited = open_in_editor(&store.path(&title));
                screen.resume()?;
                app.reload(Some(&title))?;
                match edited {
                    Ok(()) => app.info(format!("saved \"{title}\"")),
                    Err(e) => app.warn(format!("{e:#}")),
                }
            }
            Err(e) => app.warn(format!("{e:#}")),
        }
    }
    Ok(())
}

struct App<'a> {
    store: &'a Store,
    notes: Vec<Note>,
    /// Indexes into `notes` that match the search.
    shown: Vec<usize>,
    list: ListState,
    query: String,
    mode: Mode,
    scroll: u16,
    status: Option<(String, Color)>,
    quit: bool,
}

impl<'a> App<'a> {
    fn new(store: &'a Store) -> Result<Self> {
        let mut app = Self {
            store,
            notes: Vec::new(),
            shown: Vec::new(),
            list: ListState::default(),
            query: String::new(),
            mode: Mode::Browse,
            scroll: 0,
            status: None,
            quit: false,
        };
        app.reload(None)?;
        Ok(app)
    }

    fn info(&mut self, msg: String) {
        self.status = Some((msg, Color::Green));
    }

    fn warn(&mut self, msg: String) {
        self.status = Some((msg, Color::Red));
    }

    /// Re-read notes from disk, keeping `keep` (or the current note) selected.
    fn reload(&mut self, keep: Option<&str>) -> Result<()> {
        let keep = keep.map(str::to_string).or_else(|| self.current().map(|n| n.title.clone()));
        self.notes = self.store.list()?;
        self.refilter();
        if let Some(title) = keep
            && let Some(pos) = self.shown.iter().position(|&i| self.notes[i].title == title)
        {
            self.list.select(Some(pos));
        }
        Ok(())
    }

    /// Search matches titles and note contents.
    fn refilter(&mut self) {
        let q = self.query.to_lowercase();
        self.shown = (0..self.notes.len())
            .filter(|&i| {
                q.is_empty()
                    || self.notes[i].title.to_lowercase().contains(&q)
                    || self.notes[i].body.to_lowercase().contains(&q)
            })
            .collect();
        let at = self.list.selected().unwrap_or(0).min(self.shown.len().saturating_sub(1));
        self.list.select((!self.shown.is_empty()).then_some(at));
        self.scroll = 0;
    }

    fn current(&self) -> Option<&Note> {
        let i = *self.shown.get(self.list.selected()?)?;
        self.notes.get(i)
    }

    fn move_by(&mut self, delta: isize) {
        if self.shown.is_empty() {
            return;
        }
        let last = self.shown.len() as isize - 1;
        let at = (self.list.selected().unwrap_or(0) as isize + delta).clamp(0, last);
        self.list.select(Some(at as usize));
        self.scroll = 0;
    }

    fn open_editor(&mut self, title: String) {
        let body = self.notes.iter().find(|n| n.title == title).map(|n| n.body.as_str()).unwrap_or("");
        let mut editor = TextArea::new(body.lines().map(str::to_string).collect());
        editor.set_block(
            Block::bordered()
                .border_style(Style::new().fg(ACCENT))
                .title(format!(" {title} ").bold()),
        );
        editor.set_cursor_line_style(Style::new());
        self.mode = Mode::Edit { title, editor: Box::new(editor) };
    }

    /// Returns a note's title when the user wants to open it in their own $EDITOR.
    fn handle(&mut self, key: KeyEvent) -> Result<Option<String>> {
        self.status = None;
        let ctrl = keys::ctrl(&key);

        if let Mode::Edit { title, editor } = &mut self.mode {
            let save = key.code == KeyCode::Esc || (ctrl && key.code == KeyCode::Char('s'));
            if !save {
                editor.input(key);
                return Ok(None);
            }
            let title = title.clone();
            let mut body = editor.lines().join("\n");
            if !body.is_empty() {
                body.push('\n');
            }
            self.store.write(&title, &body)?;
            if key.code == KeyCode::Esc {
                self.mode = Mode::Browse;
            }
            self.reload(Some(&title))?;
            self.info(format!("saved \"{title}\""));
            return Ok(None);
        }

        if let Mode::NewNote(text) | Mode::Rename(text) = &mut self.mode {
            match key.code {
                KeyCode::Char(c) if !ctrl => text.push(c),
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Esc => self.mode = Mode::Browse,
                KeyCode::Enter if text.trim().is_empty() => self.mode = Mode::Browse,
                KeyCode::Enter => {
                    let title = store::clean_title(text);
                    let renaming = matches!(self.mode, Mode::Rename(_));
                    self.mode = Mode::Browse;
                    if renaming {
                        self.rename(&title)?;
                    } else {
                        self.create(title)?;
                    }
                }
                _ => {}
            }
            return Ok(None);
        }

        match self.mode {
            Mode::Search => match key.code {
                KeyCode::Enter => self.mode = Mode::Browse,
                KeyCode::Esc => {
                    self.query.clear();
                    self.refilter();
                    self.mode = Mode::Browse;
                }
                KeyCode::Backspace => {
                    self.query.pop();
                    self.refilter();
                }
                KeyCode::Down => self.move_by(1),
                KeyCode::Up => self.move_by(-1),
                KeyCode::Char(c) if !ctrl => {
                    self.query.push(c);
                    self.refilter();
                }
                _ => {}
            },
            Mode::ConfirmDelete => {
                self.mode = Mode::Browse;
                if key.code == KeyCode::Char('y')
                    && let Some(title) = self.current().map(|n| n.title.clone())
                {
                    self.store.delete(&title)?;
                    self.reload(None)?;
                    self.info(format!("deleted \"{title}\""));
                }
            }
            _ => return Ok(self.browse(key)),
        }
        Ok(None)
    }

    fn browse(&mut self, key: KeyEvent) -> Option<String> {
        let title = self.current().map(|n| n.title.clone());
        match key.code {
            KeyCode::Char('c') if keys::ctrl(&key) => self.quit = true,
            KeyCode::Esc if !self.query.is_empty() => {
                self.query.clear();
                self.refilter();
            }
            KeyCode::Char('q') | KeyCode::Esc => self.quit = true,
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::PageDown => self.move_by(10),
            KeyCode::PageUp => self.move_by(-10),
            KeyCode::Home | KeyCode::Char('g') => self.move_by(isize::MIN / 2),
            KeyCode::End | KeyCode::Char('G') => self.move_by(isize::MAX / 2),
            KeyCode::Char('J') => self.scroll = self.scroll.saturating_add(3),
            KeyCode::Char('K') => self.scroll = self.scroll.saturating_sub(3),
            KeyCode::Char('n') => self.mode = Mode::NewNote(String::new()),
            KeyCode::Char('/') => self.mode = Mode::Search,
            KeyCode::Enter | KeyCode::Char('e') if title.is_some() => self.open_editor(title?),
            KeyCode::Char('E') => return title,
            KeyCode::Char('r') if title.is_some() => self.mode = Mode::Rename(title?),
            KeyCode::Char('d') if title.is_some() => self.mode = Mode::ConfirmDelete,
            _ => {}
        }
        None
    }

    fn create(&mut self, title: String) -> Result<()> {
        if !self.store.exists(&title) {
            self.store.write(&title, "")?;
        }
        self.query.clear();
        self.reload(Some(&title))?;
        self.open_editor(title);
        Ok(())
    }

    fn rename(&mut self, new: &str) -> Result<()> {
        let Some(old) = self.current().map(|n| n.title.clone()) else { return Ok(()) };
        if old != new {
            self.store.rename(&old, new)?;
            self.reload(Some(new))?;
            self.info(format!("renamed to \"{new}\""));
        }
        Ok(())
    }

    fn render(&mut self, f: &mut Frame) {
        let [body, footer] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(f.area());

        if let Mode::Edit { editor, .. } = &self.mode {
            f.render_widget(&**editor, body);
            f.render_widget(help_line(&[("Esc", "save & close"), ("Ctrl+S", "save")]), footer);
            return;
        }

        let [left, right] = Layout::horizontal([Constraint::Percentage(32), Constraint::Min(20)]).areas(body);
        self.render_list(f, left);
        self.render_preview(f, right);
        f.render_widget(self.footer(), footer);
    }

    fn render_list(&mut self, f: &mut Frame, area: Rect) {
        let items: Vec<ListItem> = self
            .shown
            .iter()
            .map(|&i| {
                let note = &self.notes[i];
                ListItem::new(Line::from(vec![
                    Span::raw(note.title.as_str()),
                    Span::raw("  "),
                    short_date(note.modified).dark_gray(),
                ]))
            })
            .collect();
        let title = if self.query.is_empty() {
            format!(" snag · {} notes ", self.notes.len())
        } else {
            format!(" snag · {} of {} match \"{}\" ", self.shown.len(), self.notes.len(), self.query)
        };
        let list = List::new(items)
            .block(Block::bordered().border_style(Style::new().fg(ACCENT)).title(title.bold()))
            .highlight_style(Style::new().bg(Color::DarkGray).add_modifier(Modifier::BOLD))
            .highlight_symbol("› ");
        f.render_stateful_widget(list, area, &mut self.list);
    }

    fn render_preview(&self, f: &mut Frame, area: Rect) {
        let block = Block::bordered().border_style(Style::new().fg(Color::DarkGray));
        let preview = match self.current() {
            Some(note) => {
                let block = block.title(format!(" {} ", note.title));
                if note.body.trim().is_empty() {
                    Paragraph::new("(empty: press Enter to write)".dark_gray()).block(block)
                } else {
                    Paragraph::new(note.body.replace('\t', "    "))
                        .block(block)
                        .wrap(Wrap { trim: false })
                        .scroll((self.scroll, 0))
                }
            }
            None if self.notes.is_empty() => Paragraph::new(welcome()).block(block),
            None => Paragraph::new("No notes match.".dark_gray()).block(block),
        };
        f.render_widget(preview, area);
    }

    fn footer(&self) -> Line<'_> {
        let input = |label: &'static str, text: &str| {
            Line::from(vec![format!(" {label}").cyan().bold(), Span::raw(text.to_string()), "█".into()])
        };
        match &self.mode {
            Mode::Search => input("search: ", &self.query),
            Mode::NewNote(text) => input("new note title: ", text),
            Mode::Rename(text) => input("rename to: ", text),
            Mode::ConfirmDelete => Line::from(vec![
                format!(" delete \"{}\"? ", self.current().map_or("", |n| &n.title)).red().bold(),
                "y".bold(),
                " yes, any other key keeps it".into(),
            ]),
            _ => match &self.status {
                Some((msg, color)) => Line::from(format!(" {msg}").fg(*color)),
                None => help_line(&[
                    ("n", "new"),
                    ("Enter", "edit"),
                    ("E", "$EDITOR"),
                    ("r", "rename"),
                    ("d", "delete"),
                    ("/", "search"),
                    ("J/K", "scroll"),
                    ("q", "quit"),
                ]),
            },
        }
    }
}

fn welcome() -> Text<'static> {
    Text::from(vec![
        Line::from("No notes yet.".bold()),
        Line::from(""),
        Line::from(vec!["  n".cyan().bold(), "            write a note".into()]),
        Line::from(vec!["  cmd | snag".cyan().bold(), "   save a command's output, e.g.".into()]),
        Line::from("               nmap -sV 10.0.0.5 | snag".dark_gray()),
    ])
}

fn short_date(t: SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(t).format("%b %d %H:%M").to_string()
}

/// Open a note in $VISUAL / $EDITOR (falls back to nano, or notepad on Windows).
fn open_in_editor(path: &Path) -> Result<()> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| if cfg!(windows) { "notepad" } else { "nano" }.to_string());
    // $EDITOR may carry flags, e.g. "code --wait".
    let mut parts = editor.split_whitespace();
    let Some(program) = parts.next() else { bail!("$EDITOR is empty") };
    let status = std::process::Command::new(program).args(parts).arg(path).status()?;
    if !status.success() {
        bail!("{program} exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn renders_list_preview_and_help() {
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let store = Store::at(std::env::temp_dir().join(format!("snag-ui-{nanos}"))).unwrap();
        store.write("todo", "- try snag on the next box\n").unwrap();
        // Make "todo" clearly older: Linux file times can tie for files written back to back.
        let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(store.path("todo")).unwrap().set_modified(hour_ago).unwrap();
        store
            .append("box1", &store::capture_block("nmap -sV 10.10.11.5", &["22/tcp open ssh".to_string()]))
            .unwrap();
        let mut app = App::new(&store).unwrap();
        let mut term = Terminal::new(TestBackend::new(90, 12)).unwrap();
        term.draw(|f| app.render(f)).unwrap();
        let screen = format!("{}", term.backend());
        println!("{screen}");
        assert!(screen.contains("snag · 2 notes"));
        assert!(screen.contains("22/tcp open ssh"));
        assert!(screen.contains("search"));
        std::fs::remove_dir_all(store.dir()).unwrap();
    }
}
