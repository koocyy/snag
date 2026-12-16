//! Full-screen line picker for pipe mode: choose which lines of the output to keep.

use crate::keys;
use crate::look::{self, help_line};
use crate::screen::Screen;
use crate::settings::{ListStyle, Settings};
use anyhow::Result;
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use std::io;

/// The lines the user picked, in order, or None if they backed out.
pub fn pick(lines: &[String], source: &str, settings: &Settings) -> Result<Option<Vec<String>>> {
    let mut screen = Screen::new(io::stderr())?;
    let mut picker = Picker::new(lines);
    picker.settings = *settings;
    loop {
        screen.draw(|f| picker.render(f, source))?;
        let Event::Key(key) = event::read()? else { continue };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match picker.handle(keys::normalize(key)) {
            Step::Stay => {}
            Step::Done => return Ok(Some(picker.chosen())),
            Step::Back => return Ok(None),
        }
    }
}

#[derive(Debug, PartialEq)]
enum Step {
    Stay,
    Done,
    Back,
}

struct Picker<'a> {
    lines: &'a [String],
    picked: Vec<bool>,
    cursor: usize,
    top: usize,
    /// Where a range started, while picking a range with `v`.
    anchor: Option<usize>,
    page: usize,
    message: &'static str,
    /// For the list style and the accent colour.
    settings: Settings,
}

impl<'a> Picker<'a> {
    fn new(lines: &'a [String]) -> Self {
        Self {
            lines,
            picked: vec![false; lines.len()],
            cursor: 0,
            top: 0,
            anchor: None,
            page: 20,
            message: "",
            settings: Settings::default(),
        }
    }

    fn chosen(&self) -> Vec<String> {
        self.lines.iter().zip(&self.picked).filter(|(_, p)| **p).map(|(l, _)| l.clone()).collect()
    }

    fn count(&self) -> usize {
        self.picked.iter().filter(|p| **p).count()
    }

    /// Pick every line from a to b, or unpick them if they're all picked already.
    fn toggle(&mut self, a: usize, b: usize) {
        let (a, b) = (a.min(b), a.max(b));
        let all = self.picked[a..=b].iter().all(|p| *p);
        self.picked[a..=b].fill(!all);
    }

    fn handle(&mut self, key: KeyEvent) -> Step {
        self.message = "";
        let last = self.lines.len().saturating_sub(1);
        let half = (self.page / 2).max(1);
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.cursor = (self.cursor + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Char('d') if keys::ctrl(&key) => self.cursor = (self.cursor + half).min(last),
            KeyCode::Char('u') if keys::ctrl(&key) => self.cursor = self.cursor.saturating_sub(half),
            KeyCode::PageDown => self.cursor = (self.cursor + self.page).min(last),
            KeyCode::PageUp => self.cursor = self.cursor.saturating_sub(self.page),
            KeyCode::Home | KeyCode::Char('g') => self.cursor = 0,
            KeyCode::End | KeyCode::Char('G') => self.cursor = last,
            KeyCode::Char(' ') => match self.anchor.take() {
                Some(start) => self.toggle(start, self.cursor),
                None => {
                    self.toggle(self.cursor, self.cursor);
                    self.cursor = (self.cursor + 1).min(last);
                }
            },
            KeyCode::Char('v') => match self.anchor.take() {
                Some(start) => self.toggle(start, self.cursor),
                None => self.anchor = Some(self.cursor),
            },
            KeyCode::Char('b') => {
                let (a, b) = block_around(self.lines, self.cursor);
                self.toggle(a, b);
            }
            KeyCode::Char('a') => {
                let all = self.count() == self.lines.len();
                self.picked.fill(!all);
            }
            KeyCode::Enter if self.count() > 0 => return Step::Done,
            KeyCode::Enter => self.message = "Nothing picked yet. Space picks a line, b a whole block.",
            KeyCode::Esc if self.anchor.is_some() => self.anchor = None,
            KeyCode::Esc | KeyCode::Char('q') => return Step::Back,
            KeyCode::Char('c') if keys::ctrl(&key) => return Step::Back,
            _ => {}
        }
        Step::Stay
    }

    fn render(&mut self, f: &mut Frame, source: &str) {
        let [body, footer] = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).areas(f.area());
        let accent = self.settings.accent.color();
        let body = look::shadow(f.buffer_mut(), body, self.settings.list_box_style);
        let counter = format!(" {} of {} lines picked ", self.count(), self.lines.len());
        let block = look::frame(self.settings.list_box_style, accent)
            .title(format!(" snag · pick what to keep · {source} ").bold())
            .title_top(Line::from(counter).right_aligned());
        let inner = block.inner(body);
        let height = inner.height as usize;
        self.page = height.max(1);
        if self.cursor < self.top {
            self.top = self.cursor;
        }
        if self.cursor >= self.top + self.page {
            self.top = self.cursor + 1 - self.page;
        }

        let range = self.anchor.map(|a| (a.min(self.cursor), a.max(self.cursor)));
        let end = self.lines.len().min(self.top + height);
        // Output lines are one row each, so the two-line style marks them like bar.
        let style = match self.settings.style {
            ListStyle::TwoLine => ListStyle::Bar,
            style => style,
        };
        let inner = inner.width as usize;
        let rows: Vec<Line> = (self.top..end)
            .map(|i| {
                let mark = look::mark(style, i == self.cursor, accent);
                let picked = self.picked[i];
                let mut row = Style::new();
                if range.is_some_and(|(a, b)| (a..=b).contains(&i)) {
                    row = row.bg(Color::DarkGray);
                }
                let mut text = Style::new();
                if picked {
                    text = text.fg(Color::Green);
                }
                // Padded to the edge, so a highlighted row is highlighted all the way.
                let width = inner.saturating_sub(mark.prefix.width() + 1);
                let line = look::pad(&self.lines[i].replace('\t', "    "), width);
                Line::from(vec![
                    mark.prefix,
                    if picked { "▌".green() } else { " ".into() },
                    Span::styled(line, text.patch(mark.title)),
                ])
                .style(row.patch(mark.row))
            })
            .collect();

        f.render_widget(Paragraph::new(rows).block(block), body);

        let help = if !self.message.is_empty() {
            Line::from(self.message.yellow())
        } else if self.anchor.is_some() {
            Line::from(vec![
                "range: ".yellow().bold(),
                "move to the other end, then ".into(),
                "Space".bold(),
                " or ".into(),
                "v".bold(),
                "   Esc cancel range".dark_gray(),
            ])
        } else {
            help_line(
                &[("Space", "pick line"), ("v", "range"), ("b", "block"), ("a", "all"), ("Enter", "save"), ("Esc", "back")],
                accent,
                footer.width,
            )
        };
        f.render_widget(Paragraph::new(help), footer);
    }
}

/// The run of non-blank lines around `i`: in nmap output that is one host,
/// or one port table.
fn block_around(lines: &[String], i: usize) -> (usize, usize) {
    let blank = |j: usize| lines[j].trim().is_empty();
    if blank(i) {
        return (i, i);
    }
    let mut start = i;
    while start > 0 && !blank(start - 1) {
        start -= 1;
    }
    let mut end = i;
    while end + 1 < lines.len() && !blank(end + 1) {
        end += 1;
    }
    (start, end)
}


#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyModifiers;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(str::to_string).collect()
    }

    fn press(p: &mut Picker, keys: &str) {
        for c in keys.chars() {
            let code = if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) };
            p.handle(KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    #[test]
    fn space_picks_and_moves_down() {
        let l = lines("a\nb\nc");
        let mut p = Picker::new(&l);
        press(&mut p, "  ");
        assert_eq!(p.chosen(), ["a", "b"]);
    }

    #[test]
    fn range_picks_everything_between() {
        let l = lines("a\nb\nc\nd");
        let mut p = Picker::new(&l);
        press(&mut p, "jvjj ");
        assert_eq!(p.chosen(), ["b", "c", "d"]);
    }

    #[test]
    fn block_picks_one_nmap_host() {
        let l = lines("Nmap scan report for a\n22/tcp open\n\nNmap scan report for b\n80/tcp open");
        let mut p = Picker::new(&l);
        press(&mut p, "jjjb");
        assert_eq!(p.chosen(), ["Nmap scan report for b", "80/tcp open"]);
        press(&mut p, "b");
        assert!(p.chosen().is_empty());
    }

    #[test]
    fn enter_needs_something_picked() {
        let l = lines("a");
        let mut p = Picker::new(&l);
        assert_eq!(p.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)), Step::Stay);
        press(&mut p, "a");
        assert_eq!(p.handle(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)), Step::Done);
    }
}

#[cfg(test)]
mod render_tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn renders_picked_lines_and_counter() {
        let l: Vec<String> = ["PORT   STATE", "22/tcp open", "80/tcp open"].map(String::from).to_vec();
        let mut p = Picker::new(&l);
        p.picked[1] = true;
        p.cursor = 2;
        let mut term = Terminal::new(TestBackend::new(70, 7)).unwrap();
        term.draw(|f| p.render(f, "nmap -sV x")).unwrap();
        let screen = format!("{}", term.backend());
        println!("{screen}");
        assert!(screen.contains("1 of 3 lines picked"));
        assert!(screen.contains("▌22/tcp open"));
    }

    #[test]
    fn follows_the_list_style() {
        use crate::settings::Choice;
        let l: Vec<String> = ["PORT   STATE", "22/tcp open", "80/tcp open"].map(String::from).to_vec();
        for style in ListStyle::ALL {
            let mut p = Picker::new(&l);
            p.settings.style = *style;
            p.picked[1] = true;
            p.cursor = 1;
            let mut term = Terminal::new(TestBackend::new(40, 6)).unwrap();
            term.draw(|f| p.render(f, "nmap")).unwrap();
            let screen = format!("{}", term.backend());
            println!("{style:?}\n{screen}");
            let marker = match style {
                ListStyle::Arrow => "› ▌22/tcp open",
                ListStyle::Bar | ListStyle::TwoLine => "▌ ▌22/tcp open",
                _ => " ▌22/tcp open",
            };
            assert!(screen.contains(marker), "{style:?}");
        }
    }
}
