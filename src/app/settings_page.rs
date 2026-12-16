//! The settings page, opened with `s`: a visuals tab, with a live preview of
//! the notes list, and a tweaks tab. Every change is saved right away.

use super::{App, Mode};
use crate::keys;
use crate::look::{self, help_line};
use crate::settings::{Field, ListStyle, Settings};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, Wrap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Page {
    tab: Tab,
    /// The selected setting on that tab.
    at: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Visuals,
    Tweaks,
}

impl Tab {
    fn fields(self) -> &'static [Field] {
        match self {
            Tab::Visuals => Field::VISUALS,
            Tab::Tweaks => Field::TWEAKS,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Tab::Visuals => "visuals",
            Tab::Tweaks => "tweaks",
        }
    }

    fn other(self) -> Self {
        match self {
            Tab::Visuals => Tab::Tweaks,
            Tab::Tweaks => Tab::Visuals,
        }
    }
}

impl App<'_> {
    pub(super) fn settings_key(&mut self, mut page: Page, key: KeyEvent) {
        let fields = page.tab.fields();
        match key.code {
            KeyCode::Char('c') if keys::ctrl(&key) => self.quit = true,
            KeyCode::Esc | KeyCode::Char('q' | 's') => {
                self.mode = Mode::Browse;
                return;
            }
            KeyCode::Tab | KeyCode::BackTab => page = Page { tab: page.tab.other(), at: 0 },
            KeyCode::Down | KeyCode::Char('j') => page.at = (page.at + 1).min(fields.len() - 1),
            KeyCode::Up | KeyCode::Char('k') => page.at = page.at.saturating_sub(1),
            KeyCode::Right | KeyCode::Enter | KeyCode::Char('l' | ' ') => self.change(fields[page.at], 1),
            KeyCode::Left | KeyCode::Char('h') => self.change(fields[page.at], -1),
            _ => {}
        }
        self.mode = Mode::Settings(page);
    }

    fn change(&mut self, field: Field, delta: isize) {
        field.step(&mut self.settings, delta);
        let saved = self.settings_file.as_ref().map(|path| self.settings.save_to(path));
        if let Some(Err(e)) = saved {
            self.warn(format!("{e:#}"));
        }
    }

    pub(super) fn render_settings(&mut self, f: &mut Frame, area: Rect, page: Page) {
        let s = self.settings;
        let accent = s.accent.color();
        let dim = Style::new().fg(Color::DarkGray);
        let visuals = page.tab == Tab::Visuals;
        let width = if visuals { 40 } else { 64 };
        let [column, rest] =
            Layout::horizontal([Constraint::Length(width.min(area.width)), Constraint::Min(0)]).areas(area);

        let tabs = tabs_line(page.tab, accent);
        let inner = if s.boxes {
            let column = look::shadow(f.buffer_mut(), column, s.list_box_style);
            let block = look::frame(s.list_box_style, s.list_box.color()).title(tabs);
            let inner = block.inner(column);
            f.render_widget(block, column);
            inner
        } else {
            let [head, _, inner] =
                Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(column);
            f.render_widget(tabs, head);
            inner
        };

        let fields = page.tab.fields();
        // Where settings are saved, when there's room for it under the help.
        let path_rows = if self.settings_file.is_some() && inner.height >= fields.len() as u16 + 7 { 2 } else { 0 };
        let [rows, _, help, path] = Layout::vertical([
            Constraint::Length(fields.len() as u16),
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(path_rows),
        ])
        .areas(inner);
        f.render_widget(Paragraph::new(setting_rows(&s, page, rows.width as usize)), rows);

        let [_, help, _] =
            Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).areas(help);
        let field = fields[page.at];
        let mut text = Text::from(field.help());
        if !field.about(&s).is_empty() {
            text.push_line("");
            text.push_line(field.about(&s));
        }
        f.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), help);

        if let Some(file) = &self.settings_file
            && path_rows > 0
        {
            let [_, path, _] =
                Layout::horizontal([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)]).areas(path);
            let shown = vec![Line::from("saved in"), Line::from(tail(&home_to_tilde(file), path.width as usize))];
            f.render_widget(Paragraph::new(shown).style(dim), path);
        }

        // The visuals tab shows the notes list as it will look.
        if visuals && rest.width >= 30 {
            let preview = if s.boxes {
                rest
            } else {
                let [rule, _, preview] =
                    Layout::horizontal([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)]).areas(rest);
                f.render_widget(Paragraph::new(vec![Line::from("│"); rule.height as usize]).style(dim), rule);
                preview
            };
            self.render_notes(f, preview);
        }
    }

    pub(super) fn settings_footer(&self, width: u16) -> Line<'static> {
        self.status_line().unwrap_or_else(|| {
            help_line(
                &[("Tab", "visuals/tweaks"), ("↑/↓", "move"), ("←/→", "change"), ("Esc", "back")],
                self.accent(),
                width,
            )
        })
    }
}

fn tabs_line(tab: Tab, accent: Color) -> Line<'static> {
    let name = |t: Tab| {
        let label = format!(" {} ", t.name());
        if t == tab { label.fg(accent).bold() } else { label.dark_gray() }
    };
    Line::from(vec![" settings ".into(), "  ".into(), name(Tab::Visuals), name(Tab::Tweaks)])
}

/// The settings on one tab, each a row in the chosen list style.
fn setting_rows(s: &Settings, page: Page, width: usize) -> Vec<Line<'static>> {
    // Settings take one line each, so the two-line style marks them like bar.
    let style = if s.style == ListStyle::TwoLine { ListStyle::Bar } else { s.style };
    page.tab
        .fields()
        .iter()
        .enumerate()
        .map(|(i, field)| {
            let selected = i == page.at;
            let mut mark = look::mark(style, selected, s.accent.color());
            if !selected {
                mark.meta = Style::new();
            }
            // Colour settings show their value in that colour.
            let colour = match field {
                Field::ListBox => Some(s.list_box),
                Field::NoteBox => Some(s.note_box),
                Field::Accent => Some(s.accent),
                _ => None,
            };
            if let Some(colour) = colour {
                mark.meta = mark.meta.fg(colour.color());
            }
            // The timer does nothing while hiding is off.
            if *field == Field::HideAfter && !s.hide_messages && !selected {
                mark.meta = mark.meta.fg(Color::DarkGray);
            }
            look::row(&mark, field.label(), field.shown(s), width)
        })
        .collect()
}

/// The end of `s`, at most `room` wide, so a long path keeps its file name.
fn tail(s: &str, room: usize) -> String {
    use unicode_width::UnicodeWidthStr;
    if s.width() <= room {
        return s.to_string();
    }
    let mut keep: Vec<char> = Vec::new();
    let mut used = 1; // the …
    for c in s.chars().rev() {
        used += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        if used > room {
            break;
        }
        keep.push(c);
    }
    std::iter::once('…').chain(keep.into_iter().rev()).collect()
}

/// `/home/me/.config/...` as `~/.config/...`.
fn home_to_tilde(path: &std::path::Path) -> String {
    if let Some(home) = dirs::home_dir()
        && let Ok(rest) = path.strip_prefix(&home)
        && !cfg!(windows)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::tail;

    #[test]
    fn long_paths_keep_their_end() {
        assert_eq!(tail("~/.config/snag/settings.conf", 40), "~/.config/snag/settings.conf");
        assert_eq!(tail(r"C:\Users\me\AppData\Roaming\snag\settings.conf", 20), r"…\snag\settings.conf");
    }
}
