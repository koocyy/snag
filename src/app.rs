//! The notes app: note list on the left, preview on the right, built-in editor,
//! and the settings page (in `app/settings_page.rs`).

mod settings_page;

use crate::keys;
use crate::look::{self, help_line};
use crate::screen::Screen;
use crate::settings::{Dates, ListStyle, Opener, Settings};
use crate::store::{self, Note, Store};
use crate::update;
use anyhow::{Result, bail};
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{ListState, Paragraph, Wrap};
use ratatui_textarea::TextArea;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

/// How often the notes app looks for the update check's answer.
const CHECK_TICK: std::time::Duration = std::time::Duration::from_millis(150);

enum Mode {
    Browse,
    Search,
    NewNote(String),
    Rename(String),
    ConfirmDelete,
    Edit { title: String, editor: Box<TextArea<'static>> },
    Settings(settings_page::Page),
}

/// Runs the notes app. `splash`: play the launch animation. `check`: the update
/// check, when the update notice is on.
pub fn run(store: &Store, settings: Settings, splash: bool, check: Option<update::Check>) -> Result<()> {
    let mut app = App::new(store, settings, Settings::path())?;
    let mut screen = Screen::new(io::stdout())?;
    let mut check = check;
    let asks = check.is_some();
    let mut ask = || check.as_mut().and_then(update::Check::news);
    let news = asks.then_some(&mut ask as &mut dyn FnMut() -> Option<update::Release>);
    let announced = crate::splash::play(&mut screen, splash, news, |f| app.render(f))?;
    if let (Some(release), Some(check)) = (&announced, check.as_mut()) {
        check.told(release);
    }
    while !app.quit {
        // News the launch animation didn't announce (the check answered too
        // late, or a key skipped it): a short message on the notes list.
        if !app.settings.update_notice {
            check = None;
        }
        if let Some(c) = check.as_mut()
            && matches!(app.mode, Mode::Browse)
            && let Some(release) = c.untold()
        {
            app.new_version(&release);
            c.told(&release);
        }
        screen.draw(|f| app.render(f))?;
        // Wake up in time to hide a message, and now and then while the
        // update check is still out.
        let checking = check.as_ref().is_some_and(|c| !c.done()).then(|| Instant::now() + CHECK_TICK);
        let wake = [app.status_deadline(), checking].into_iter().flatten().min();
        if let Some(wake) = wake
            && !event::poll(wake.saturating_duration_since(Instant::now()))?
        {
            if app.status_deadline().is_some_and(|d| d <= Instant::now()) {
                app.status = None;
            }
            continue;
        }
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
    settings: Settings,
    /// Where changed settings are saved (None in tests, so they save nothing).
    settings_file: Option<PathBuf>,
    notes: Vec<Note>,
    /// Indexes into `notes` that match the search.
    shown: Vec<usize>,
    list: ListState,
    query: String,
    mode: Mode,
    scroll: u16,
    status: Option<Status>,
    quit: bool,
}

/// A message at the bottom of the screen, like "saved" or an error.
struct Status {
    text: String,
    color: Color,
    /// Whether it may hide on its own (errors don't).
    fades: bool,
    shown: Instant,
}

impl<'a> App<'a> {
    fn new(store: &'a Store, settings: Settings, settings_file: Option<PathBuf>) -> Result<Self> {
        let mut app = Self {
            store,
            settings,
            settings_file,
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

    fn accent(&self) -> Color {
        self.settings.accent.color()
    }

    fn info(&mut self, text: String) {
        self.status = Some(Status { text, color: Color::Green, fades: true, shown: Instant::now() });
    }

    /// A newer snag is out. The full notice plays on the next start.
    fn new_version(&mut self, release: &update::Release) {
        self.info(format!("snag {} is out, restart snag for more", release.show()));
    }

    fn warn(&mut self, text: String) {
        self.status = Some(Status { text, color: Color::Red, fades: false, shown: Instant::now() });
    }

    /// When the message showing now should hide on its own, if it should.
    fn status_deadline(&self) -> Option<Instant> {
        let status = self.status.as_ref()?;
        (status.fades && self.settings.hide_messages).then(|| status.shown + self.settings.hide_after.duration())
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
        editor.set_block(look::frame(self.settings.note_box_style, self.accent()).title(format!(" {title} ").bold()));
        editor.set_cursor_line_style(Style::new());
        if self.settings.line_numbers {
            editor.set_line_number_style(Style::new().fg(Color::DarkGray));
        }
        self.mode = Mode::Edit { title, editor: Box::new(editor) };
    }

    /// Returns a note's title when the user wants to open it in their own $EDITOR.
    fn handle(&mut self, key: KeyEvent) -> Result<Option<String>> {
        self.status = None;
        let ctrl = keys::ctrl(&key);

        if let Mode::Settings(page) = self.mode {
            self.settings_key(page, key);
            return Ok(None);
        }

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
            KeyCode::Char('s') => self.mode = Mode::Settings(settings_page::Page::default()),
            KeyCode::Enter if title.is_some() => match self.settings.enter {
                Opener::Builtin => self.open_editor(title?),
                Opener::Editor => return title,
            },
            KeyCode::Char('e') if title.is_some() => self.open_editor(title?),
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
        match &self.mode {
            Mode::Edit { editor, .. } => {
                let body = look::shadow(f.buffer_mut(), body, self.settings.note_box_style);
                f.render_widget(&**editor, body);
                let help = help_line(&[("Esc", "save & close"), ("Ctrl+S", "save")], self.accent(), footer.width);
                f.render_widget(help, footer);
            }
            Mode::Settings(page) => {
                let page = *page;
                self.render_settings(f, body, page);
                f.render_widget(self.settings_footer(footer.width), footer);
            }
            _ => {
                self.render_notes(f, body);
                f.render_widget(self.footer(footer.width), footer);
            }
        }
    }

    /// The note list and the selected note side by side, drawn as the settings say.
    fn render_notes(&mut self, f: &mut Frame, area: Rect) {
        let s = self.settings;
        let dim = Style::new().fg(Color::DarkGray);
        let date = self.current().and_then(|n| s.dates.show(n.modified, SystemTime::now()));
        let title = self.current().map(|n| n.title.clone());
        let (header, count) = self.header();

        let (list, preview) = if s.boxes {
            let [left, right] =
                Layout::horizontal([Constraint::Percentage(s.width.percent()), Constraint::Min(20)]).areas(area);
            let left = look::shadow(f.buffer_mut(), left, s.list_box_style);
            let right = look::shadow(f.buffer_mut(), right, s.note_box_style);
            let list_box = look::frame(s.list_box_style, s.list_box.color())
                .title(format!(" {header} "))
                .title_top(Line::from(format!(" {count} ").dark_gray()).right_aligned());
            let mut note_box = look::frame(s.note_box_style, s.note_box.color());
            if let Some(title) = &title {
                note_box = note_box.title(format!(" {title} "));
            }
            if let Some(date) = &date {
                note_box = note_box.title_top(Line::from(format!(" {date} ").dark_gray()).right_aligned());
            }
            let (list, preview) = (list_box.inner(left), note_box.inner(right));
            f.render_widget(list_box, left);
            f.render_widget(note_box, right);
            let list = if s.style == ListStyle::Table {
                let [head, rest] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(list);
                f.render_widget(self.table_head(head.width), head);
                rest
            } else {
                list
            };
            (list, preview)
        } else {
            let [left, rule, right] = Layout::horizontal([
                Constraint::Percentage(s.width.percent()),
                Constraint::Length(1),
                Constraint::Min(20),
            ])
            .areas(area);
            f.render_widget(Paragraph::new(vec![Line::from("│"); rule.height as usize]).style(dim), rule);

            let [head, sub, list] =
                Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(left);
            let (h, c) = look::fit(&header, &count, (head.width as usize).saturating_sub(2));
            f.render_widget(Line::from(vec![" ".into(), h.into(), c.dark_gray(), " ".into()]), head);
            if s.style == ListStyle::Table {
                f.render_widget(self.table_head(sub.width), sub);
            }

            let [_, right, _] =
                Layout::horizontal([Constraint::Length(2), Constraint::Min(0), Constraint::Length(1)]).areas(right);
            let [top, _, preview] =
                Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(right);
            if let Some(title) = &title {
                let (t, d) = look::fit(title, date.as_deref().unwrap_or(""), top.width as usize);
                f.render_widget(Line::from(vec![t.bold(), d.dark_gray()]), top);
            }
            (list, preview)
        };
        self.render_list(f, list);
        f.render_widget(self.preview(), preview);
    }

    /// The list's heading and count: "notes" and "12", or the search and "3 of 12".
    fn header(&self) -> (String, String) {
        if self.query.is_empty() {
            ("notes".to_string(), self.notes.len().to_string())
        } else {
            (format!("matching \"{}\"", self.query), format!("{} of {}", self.shown.len(), self.notes.len()))
        }
    }

    fn table_head(&self, width: u16) -> Line<'static> {
        let dates = self.settings.dates;
        let label = if dates.width() >= 8 { "modified" } else { "age" };
        let (t, m) = look::fit("", &table_meta(dates, "lines", label), (width as usize).saturating_sub(2));
        Line::from(format!(" {t}{m} ")).dark_gray()
    }

    fn render_list(&mut self, f: &mut Frame, area: Rect) {
        let Some(selected) = self.list.selected() else { return };
        let s = self.settings;
        let two_line = s.style == ListStyle::TwoLine;
        let fits = (area.height as usize / if two_line { 2 } else { 1 }).max(1);
        let top = self.list.offset().min(selected).max((selected + 1).saturating_sub(fits));
        *self.list.offset_mut() = top;

        let now = SystemTime::now();
        let width = area.width as usize;
        let mut lines = Vec::new();
        for (row, &i) in self.shown.iter().enumerate().skip(top).take(fits) {
            let note = &self.notes[i];
            let mark = look::mark(s.style, row == selected, s.accent.color());
            let date = s.dates.show(note.modified, now).unwrap_or_default();
            let meta = if s.style == ListStyle::Table {
                table_meta(s.dates, &note.body.lines().count().to_string(), &date)
            } else {
                date
            };
            lines.push(look::row(&mark, &note.title, &meta, width));
            if two_line {
                let under = look::Mark { title: Style::new().fg(Color::DarkGray), ..mark };
                lines.push(look::row(&under, &summary(&note.body), "", width));
            }
        }
        f.render_widget(Paragraph::new(lines), area);
    }

    fn preview(&self) -> Paragraph<'_> {
        match self.current() {
            Some(note) if note.body.trim().is_empty() => Paragraph::new("(empty: press Enter to write)".dark_gray()),
            Some(note) => {
                Paragraph::new(note.body.replace('\t', "    ")).wrap(Wrap { trim: false }).scroll((self.scroll, 0))
            }
            None if self.notes.is_empty() => Paragraph::new(welcome(self.accent())),
            None => Paragraph::new("No notes match.".dark_gray()),
        }
    }

    fn status_line(&self) -> Option<Line<'static>> {
        self.status.as_ref().map(|s| Line::from(format!(" {}", s.text).fg(s.color)))
    }

    fn footer(&self, width: u16) -> Line<'_> {
        let accent = self.accent();
        let input = |label: &'static str, text: &str| {
            Line::from(vec![format!(" {label}").fg(accent).bold(), text.to_string().into(), "█".into()])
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
            _ => match self.status_line() {
                Some(line) => line,
                None if !self.settings.hints => Line::default(),
                None => help_line(
                    &[
                        ("n", "new"),
                        ("Enter", "edit"),
                        ("E", "$EDITOR"),
                        ("r", "rename"),
                        ("d", "delete"),
                        ("/", "search"),
                        ("s", "settings"),
                        ("J/K", "scroll"),
                        ("q", "quit"),
                    ],
                    accent,
                    width,
                ),
            },
        }
    }
}

/// The right-hand columns of the table style: line count, then the date.
fn table_meta(dates: Dates, lines: &str, date: &str) -> String {
    if dates == Dates::Off {
        format!("{lines:>5}")
    } else {
        format!("{lines:>5}  {date:<w$}", w = dates.width())
    }
}

/// One line about a note for the two-line style: how many captures it holds,
/// or else its first line of text.
fn summary(body: &str) -> String {
    let captures = body.lines().filter(|l| l.starts_with("## ")).count();
    if captures > 0 {
        let s = if captures == 1 { "" } else { "s" };
        return format!("{captures} capture{s}, {} lines", body.lines().count());
    }
    body.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_start_matches("- [ ] ").trim_start_matches("- [x] ").trim_start_matches("- ").replace('\t', " "))
        .unwrap_or_else(|| "empty".to_string())
}

fn welcome(accent: Color) -> Text<'static> {
    Text::from(vec![
        Line::from("No notes yet.".bold()),
        Line::from(""),
        Line::from(vec!["  n".fg(accent).bold(), "            write a note".into()]),
        Line::from(vec!["  cmd | snag".fg(accent).bold(), "   save a command's output, e.g.".into()]),
        Line::from("               nmap -sV 10.0.0.5 | snag".dark_gray()),
    ])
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
    use crate::settings::{Choice, Field};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyModifiers;

    fn sample_store() -> Store {
        // Tests run in parallel, and two can start within the same clock tick.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
        let dir = format!("snag-ui-{}-{nanos}-{n}", std::process::id());
        let store = Store::at(std::env::temp_dir().join(dir)).unwrap();
        store.write("todo", "- try snag on the next box\n").unwrap();
        // Make "todo" clearly older: Linux file times can tie for files written back to back.
        let hour_ago = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(store.path("todo")).unwrap().set_modified(hour_ago).unwrap();
        store
            .append("box1", &store::capture_block("nmap -sV 10.10.11.5", &["22/tcp open ssh".to_string()]))
            .unwrap();
        store
    }

    fn screen(app: &mut App) -> String {
        let mut term = Terminal::new(TestBackend::new(90, 12)).unwrap();
        term.draw(|f| app.render(f)).unwrap();
        format!("{}", term.backend())
    }

    fn press(app: &mut App, keys: &str) {
        for c in keys.chars() {
            let code = match c {
                '\n' => KeyCode::Enter,
                '\x1b' => KeyCode::Esc,
                '\t' => KeyCode::Tab,
                c => KeyCode::Char(c),
            };
            app.handle(KeyEvent::new(code, KeyModifiers::NONE)).unwrap();
        }
    }

    #[test]
    fn renders_list_preview_and_help() {
        let store = sample_store();
        let mut app = App::new(&store, Settings::default(), None).unwrap();
        let screen = screen(&mut app);
        println!("{screen}");
        assert!(screen.contains("notes"));
        assert!(screen.contains("22/tcp open ssh"));
        assert!(screen.contains("settings"));
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn every_style_shows_both_notes_with_and_without_boxes() {
        let store = sample_store();
        for style in ListStyle::ALL {
            for boxes in [false, true] {
                let settings = Settings { style: *style, boxes, ..Settings::default() };
                let mut app = App::new(&store, settings, None).unwrap();
                let screen = screen(&mut app);
                println!("{style:?} boxes={boxes}\n{screen}");
                assert!(screen.contains("box1") && screen.contains("todo"), "{style:?} boxes={boxes}");
            }
        }
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn late_news_is_a_short_message() {
        let store = sample_store();
        let mut app = App::new(&store, Settings::default(), None).unwrap();
        app.new_version(&update::Release { version: "9.9.9".into(), name: Some("later".into()) });
        let page = screen(&mut app);
        assert!(page.contains("snag 9.9.9 \"later\" is out, restart snag for more"), "{page}");
        assert!(app.status_deadline().is_some(), "it hides on its own");
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn settings_page_changes_the_list_style() {
        let store = sample_store();
        let mut app = App::new(&store, Settings::default(), None).unwrap();
        press(&mut app, "s");
        let page = screen(&mut app);
        println!("{page}");
        assert!(page.contains("visuals") && page.contains("tweaks"));
        assert!(page.contains("Selector") && page.contains("arrow"));
        assert!(page.contains("List box style") && page.contains("plain  ┌─┐"));
        assert!(page.contains("List box colour") && page.contains("Note box colour"));

        press(&mut app, "l");
        assert_eq!(app.settings.style, ListStyle::Reverse, "arrow is last, so the next one wraps around");
        press(&mut app, "\t");
        let page = screen(&mut app);
        println!("{page}");
        assert!(page.contains("Launch animation") && page.contains("Update notice"));
        press(&mut app, "jl");
        assert!(!app.settings.update_notice);
        press(&mut app, "jl");
        assert_eq!(app.settings.enter, Opener::Editor);

        press(&mut app, "\x1b");
        assert!(matches!(app.mode, Mode::Browse));
        assert!(!app.quit);
        // Enter now hands the note to $EDITOR.
        let opened = app.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)).unwrap();
        assert_eq!(opened.as_deref(), Some("box1"));
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn settings_page_at_full_size_shows_help_preview_and_file() {
        let store = sample_store();
        let file = store.dir().join("settings.conf");
        for boxes in [false, true] {
            let settings = Settings { boxes, ..Settings::default() };
            let mut app = App::new(&store, settings, Some(file.clone())).unwrap();
            press(&mut app, "s");
            let mut term = Terminal::new(TestBackend::new(120, 24)).unwrap();
            term.draw(|f| app.render(f)).unwrap();
            let page = format!("{}", term.backend());
            println!("boxes={boxes}\n{page}");
            assert!(page.contains("How the selected note is marked"));
            assert!(page.contains("A › on a grey bar"));
            assert!(page.contains("saved in"));
            assert!(page.contains("22/tcp open ssh"), "the preview shows the selected note");
        }
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn every_box_style_shows_both_notes() {
        use crate::settings::BoxStyle;
        let store = sample_store();
        for style in BoxStyle::ALL {
            let settings = Settings { list_box_style: *style, note_box_style: *style, ..Settings::default() };
            let mut app = App::new(&store, settings, None).unwrap();
            let screen = screen(&mut app);
            println!("{style:?}\n{screen}");
            assert!(screen.contains("box1") && screen.contains("todo"), "{style:?}");
            assert!(screen.contains("22/tcp open ssh"), "{style:?}");
        }
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn boxes_take_their_own_colours() {
        use crate::settings::Colour;
        let store = sample_store();
        let corners = |settings: Settings| {
            let mut app = App::new(&store, settings, None).unwrap();
            let mut term = Terminal::new(TestBackend::new(90, 12)).unwrap();
            term.draw(|f| app.render(f)).unwrap();
            let buf = term.backend().buffer();
            // Top-left corner of the list box, and of the note box after it.
            let note_x = (0..90).rev().find(|&x| buf[(x, 0)].symbol() == "┌").unwrap();
            (buf[(0, 0)].fg, buf[(note_x, 0)].fg)
        };
        assert_eq!(corners(Settings::default()), (Color::Cyan, Color::DarkGray));
        let mine = Settings { list_box: Colour::Red, note_box: Colour::Yellow, ..Settings::default() };
        assert_eq!(corners(mine), (Color::Red, Color::Yellow));
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn saved_messages_hide_on_their_own_but_errors_stay() {
        use crate::settings::HideAfter;
        let store = sample_store();
        let settings = Settings { hide_after: HideAfter::Five, ..Settings::default() };
        let mut app = App::new(&store, settings, None).unwrap();

        app.info("saved \"box1\"".to_string());
        let shown = app.status.as_ref().unwrap().shown;
        assert_eq!(app.status_deadline(), Some(shown + std::time::Duration::from_secs(5)));
        assert!(screen(&mut app).contains("saved \"box1\""));

        app.settings.hide_messages = false;
        assert_eq!(app.status_deadline(), None, "turned off, it waits for a key");

        app.settings.hide_messages = true;
        app.warn("can't save".to_string());
        assert_eq!(app.status_deadline(), None, "errors stay until a key");
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn changed_settings_are_saved() {
        let store = sample_store();
        let file = store.dir().join("conf").join("settings.conf");
        let mut app = App::new(&store, Settings::default(), Some(file.clone())).unwrap();
        press(&mut app, "sjl");
        let saved = Settings::parse(&std::fs::read_to_string(&file).unwrap());
        assert!(!saved.boxes);
        assert_eq!(saved, app.settings);
        assert_eq!(Field::Boxes.shown(&saved), "off");
        std::fs::remove_dir_all(store.dir()).unwrap();
    }

    #[test]
    fn summaries_count_captures_or_quote_the_first_line() {
        assert_eq!(summary("## nmap\n*x*\n\n```text\n22/tcp\n```\n"), "1 capture, 6 lines");
        assert_eq!(summary("# creds\n\n- [ ] web: admin\n"), "web: admin");
        assert_eq!(summary(""), "empty");
    }
}
