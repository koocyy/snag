//! Settings, changed on the settings page (`s` in the notes app) and kept in a
//! small text file: `~/.config/snag/settings.conf` on Linux,
//! `%APPDATA%\snag\settings.conf` on Windows.

use anyhow::{Context, Result};
use ratatui::style::Color;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// One value a setting can take: `key` is what the file holds, `label` what the
/// settings page shows.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];
    fn key(self) -> &'static str;
    fn label(self) -> &'static str {
        self.key()
    }
    /// What this value does, when that isn't obvious from the label.
    fn about(self) -> &'static str {
        ""
    }
}

impl Choice for bool {
    const ALL: &'static [Self] = &[true, false];
    fn key(self) -> &'static str {
        if self { "on" } else { "off" }
    }
}

/// How lists mark the selected row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListStyle {
    Reverse,
    Bar,
    Table,
    TwoLine,
    Tint,
    Arrow,
}

impl Choice for ListStyle {
    const ALL: &'static [Self] = &[Self::Reverse, Self::Bar, Self::Table, Self::TwoLine, Self::Tint, Self::Arrow];
    fn key(self) -> &'static str {
        match self {
            Self::Reverse => "reverse",
            Self::Bar => "bar",
            Self::Table => "table",
            Self::TwoLine => "two-line",
            Self::Tint => "tint",
            Self::Arrow => "arrow",
        }
    }
    fn about(self) -> &'static str {
        match self {
            Self::Reverse => "The whole row is inverted, like in mutt or less.",
            Self::Bar => "A coloured bar in the margin.",
            Self::Table => "Columns like a file listing: note, lines, date.",
            Self::TwoLine => "A second line says what the note holds.",
            Self::Tint => "Only the selected title changes colour.",
            Self::Arrow => "A › on a grey bar, snag's first look.",
        }
    }
}

/// A terminal colour, for the accent and the boxes. These follow the
/// terminal's own palette, so they suit its theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Cyan,
    Green,
    Yellow,
    Blue,
    Magenta,
    Red,
    White,
    Grey,
}

impl Colour {
    pub fn color(self) -> Color {
        match self {
            Self::Cyan => Color::Cyan,
            Self::Green => Color::Green,
            Self::Yellow => Color::Yellow,
            Self::Blue => Color::Blue,
            Self::Magenta => Color::Magenta,
            Self::Red => Color::Red,
            Self::White => Color::White,
            Self::Grey => Color::DarkGray,
        }
    }

    /// The same colour for the pipe-mode prompt, which isn't drawn by ratatui.
    pub fn term_color(self) -> ratatui::crossterm::style::Color {
        use ratatui::crossterm::style::Color as C;
        match self {
            Self::Cyan => C::Cyan,
            Self::Green => C::Green,
            Self::Yellow => C::Yellow,
            Self::Blue => C::Blue,
            Self::Magenta => C::Magenta,
            Self::Red => C::Red,
            Self::White => C::White,
            Self::Grey => C::DarkGrey,
        }
    }
}

impl Choice for Colour {
    const ALL: &'static [Self] =
        &[Self::Cyan, Self::Green, Self::Yellow, Self::Blue, Self::Magenta, Self::Red, Self::White, Self::Grey];
    fn key(self) -> &'static str {
        match self {
            Self::Cyan => "cyan",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Blue => "blue",
            Self::Magenta => "magenta",
            Self::Red => "red",
            Self::White => "white",
            Self::Grey => "grey",
        }
    }
}

/// The lines of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxStyle {
    Plain,
    Rounded,
    Double,
    Thick,
    DoubleTop,
    DoubleSides,
    Dashed,
    Dotted,
    HeavyDashed,
    Ascii,
    HalfBlock,
    Inset,
    Thin,
    Solid,
    Blocky,
    Corners,
    TopLine,
    LeftBar,
    Shadow,
}

impl Choice for BoxStyle {
    const ALL: &'static [Self] = &[
        Self::Plain,
        Self::Rounded,
        Self::Double,
        Self::Thick,
        Self::DoubleTop,
        Self::DoubleSides,
        Self::Dashed,
        Self::Dotted,
        Self::HeavyDashed,
        Self::Ascii,
        Self::HalfBlock,
        Self::Inset,
        Self::Thin,
        Self::Solid,
        Self::Blocky,
        Self::Corners,
        Self::TopLine,
        Self::LeftBar,
        Self::Shadow,
    ];
    fn key(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Rounded => "rounded",
            Self::Double => "double",
            Self::Thick => "thick",
            Self::DoubleTop => "double-top",
            Self::DoubleSides => "double-sides",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
            Self::HeavyDashed => "heavy-dashed",
            Self::Ascii => "ascii",
            Self::HalfBlock => "half-block",
            Self::Inset => "inset",
            Self::Thin => "thin",
            Self::Solid => "solid",
            Self::Blocky => "blocky",
            Self::Corners => "corners",
            Self::TopLine => "top-line",
            Self::LeftBar => "left-bar",
            Self::Shadow => "shadow",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Plain => "plain  ┌─┐",
            Self::Rounded => "rounded  ╭─╮",
            Self::Double => "double  ╔═╗",
            Self::Thick => "thick  ┏━┓",
            Self::DoubleTop => "double top  ╒═╕",
            Self::DoubleSides => "double sides  ╓─╖",
            Self::Dashed => "dashed  ┌╌┐",
            Self::Dotted => "dotted  ┌┈┐",
            Self::HeavyDashed => "heavy dashed  ┏┅┓",
            Self::Ascii => "ascii  +-+",
            Self::HalfBlock => "half block  ▛▀▜",
            Self::Inset => "inset  ▗▄▖",
            Self::Thin => "thin  ▁▁▁",
            Self::Solid => "solid  ███",
            Self::Blocky => "blocky  ▄▄▄",
            Self::Corners => "corners  ┌ ┐",
            Self::TopLine => "top line  ───",
            Self::LeftBar => "left bar  ┃",
            Self::Shadow => "shadow  ┌┐░",
        }
    }
    fn about(self) -> &'static str {
        match self {
            Self::Corners => "Only the corners are drawn.",
            Self::TopLine => "Only a line along the top, with the title on it.",
            Self::LeftBar => "Only a bar down the left side.",
            Self::Shadow => "Plain lines with a shadow below and to the right.",
            _ => "",
        }
    }
}

/// How the list shows when a note last changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dates {
    Month,
    Numeric,
    Age,
    Off,
}

impl Dates {
    /// `t` as this setting shows it, or None when dates are off.
    pub fn show(self, t: SystemTime, now: SystemTime) -> Option<String> {
        let local = chrono::DateTime::<chrono::Local>::from(t);
        match self {
            Self::Month => Some(local.format("%b %d %H:%M").to_string()),
            Self::Numeric => Some(local.format("%m-%d %H:%M").to_string()),
            Self::Age => {
                let mins = now.duration_since(t).map_or(0, |d| d.as_secs() / 60);
                Some(match mins {
                    0 => "now".to_string(),
                    1..60 => format!("{mins}m"),
                    60..1440 => format!("{}h", mins / 60),
                    1440..43200 => format!("{}d", mins / 1440),
                    _ => local.format("%b %d").to_string(),
                })
            }
            Self::Off => None,
        }
    }

    /// Widest a date can be, for lining dates up in a column.
    pub fn width(self) -> usize {
        match self {
            Self::Month => 12,
            Self::Numeric => 11,
            Self::Age => 6,
            Self::Off => 0,
        }
    }
}

impl Choice for Dates {
    const ALL: &'static [Self] = &[Self::Month, Self::Numeric, Self::Age, Self::Off];
    fn key(self) -> &'static str {
        match self {
            Self::Month => "month",
            Self::Numeric => "numeric",
            Self::Age => "age",
            Self::Off => "off",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Month => "Dec 16 10:57",
            Self::Numeric => "12-16 10:57",
            Self::Age => "age (2h)",
            Self::Off => "off",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Narrow,
    Normal,
    Wide,
    Half,
}

impl Width {
    pub fn percent(self) -> u16 {
        match self {
            Self::Narrow => 25,
            Self::Normal => 32,
            Self::Wide => 40,
            Self::Half => 50,
        }
    }
}

impl Choice for Width {
    const ALL: &'static [Self] = &[Self::Narrow, Self::Normal, Self::Wide, Self::Half];
    fn key(self) -> &'static str {
        match self {
            Self::Narrow => "narrow",
            Self::Normal => "normal",
            Self::Wide => "wide",
            Self::Half => "half",
        }
    }
}

/// Where Enter opens a note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opener {
    Builtin,
    Editor,
}

impl Choice for Opener {
    const ALL: &'static [Self] = &[Self::Builtin, Self::Editor];
    fn key(self) -> &'static str {
        match self {
            Self::Builtin => "builtin",
            Self::Editor => "editor",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Builtin => "built-in editor",
            Self::Editor => "$EDITOR",
        }
    }
}

/// What happens when a command piped into snag ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piped {
    Ask,
    SaveAll,
}

impl Choice for Piped {
    const ALL: &'static [Self] = &[Self::Ask, Self::SaveAll];
    fn key(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::SaveAll => "save-all",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::SaveAll => "save all",
        }
    }
    fn about(self) -> &'static str {
        match self {
            Self::Ask => "",
            Self::SaveAll => "Everything is saved without asking, like snag -y.",
        }
    }
}

/// How long a message like "saved" stays at the bottom of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HideAfter {
    One,
    Two,
    Three,
    Five,
    Ten,
}

impl HideAfter {
    pub fn duration(self) -> Duration {
        let secs = match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
            Self::Five => 5,
            Self::Ten => 10,
        };
        Duration::from_secs(secs)
    }
}

impl Choice for HideAfter {
    const ALL: &'static [Self] = &[Self::One, Self::Two, Self::Three, Self::Five, Self::Ten];
    fn key(self) -> &'static str {
        match self {
            Self::One => "1",
            Self::Two => "2",
            Self::Three => "3",
            Self::Five => "5",
            Self::Ten => "10",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::One => "1 second",
            Self::Two => "2 seconds",
            Self::Three => "3 seconds",
            Self::Five => "5 seconds",
            Self::Ten => "10 seconds",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub style: ListStyle,
    pub boxes: bool,
    pub list_box_style: BoxStyle,
    pub list_box: Colour,
    pub note_box_style: BoxStyle,
    pub note_box: Colour,
    pub accent: Colour,
    pub dates: Dates,
    pub width: Width,
    pub hints: bool,
    pub splash: bool,
    pub update_notice: bool,
    pub enter: Opener,
    pub line_numbers: bool,
    pub piped: Piped,
    pub hide_messages: bool,
    pub hide_after: HideAfter,
}

impl Default for Settings {
    fn default() -> Self {
        // snag's original look: a › on a grey bar, a cyan box around the list.
        Self {
            style: ListStyle::Arrow,
            boxes: true,
            list_box_style: BoxStyle::Plain,
            list_box: Colour::Cyan,
            note_box_style: BoxStyle::Plain,
            note_box: Colour::Grey,
            accent: Colour::Cyan,
            dates: Dates::Month,
            width: Width::Normal,
            hints: true,
            splash: true,
            update_notice: true,
            enter: Opener::Builtin,
            line_numbers: false,
            piped: Piped::Ask,
            hide_messages: true,
            hide_after: HideAfter::Three,
        }
    }
}

impl Settings {
    /// Where settings are kept.
    pub fn path() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("snag").join("settings.conf"))
    }

    /// The saved settings, or the defaults when there are none yet.
    pub fn load() -> Self {
        Self::path().and_then(|p| fs::read_to_string(p).ok()).map_or_else(Self::default, |t| Self::parse(&t))
    }

    /// Reads `key = value` lines. Anything unknown is skipped, so an old or
    /// hand-edited file never stops snag from starting.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines().map(str::trim) {
            if line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else { continue };
            if let Some(field) = Field::ALL.iter().find(|f| f.key() == key.trim()) {
                field.value_mut(&mut settings).set(value.trim());
            }
        }
        settings
    }

    pub fn to_text(self) -> String {
        let mut text = String::from("# snag settings. Change them in snag: press s in the notes list.\n");
        for field in Field::ALL {
            text.push_str(&format!("{} = {}\n", field.key(), field.value(&self).key()));
        }
        text
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        fs::write(path, self.to_text()).with_context(|| format!("saving {}", path.display()))
    }
}

/// One setting, as the settings page lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Style,
    Boxes,
    ListBoxStyle,
    ListBox,
    NoteBoxStyle,
    NoteBox,
    Accent,
    Dates,
    Width,
    Hints,
    Splash,
    UpdateNotice,
    Enter,
    LineNumbers,
    Piped,
    HideMessages,
    HideAfter,
}

impl Field {
    pub const VISUALS: &[Field] = &[
        Field::Style,
        Field::Boxes,
        Field::ListBoxStyle,
        Field::ListBox,
        Field::NoteBoxStyle,
        Field::NoteBox,
        Field::Accent,
        Field::Dates,
        Field::Width,
        Field::Hints,
    ];
    pub const TWEAKS: &[Field] = &[
        Field::Splash,
        Field::UpdateNotice,
        Field::Enter,
        Field::LineNumbers,
        Field::Piped,
        Field::HideMessages,
        Field::HideAfter,
    ];
    const ALL: [Field; 17] = [
        Field::Style,
        Field::Boxes,
        Field::ListBoxStyle,
        Field::ListBox,
        Field::NoteBoxStyle,
        Field::NoteBox,
        Field::Accent,
        Field::Dates,
        Field::Width,
        Field::Hints,
        Field::Splash,
        Field::UpdateNotice,
        Field::Enter,
        Field::LineNumbers,
        Field::Piped,
        Field::HideMessages,
        Field::HideAfter,
    ];

    fn key(self) -> &'static str {
        match self {
            Field::Style => "selector",
            Field::Boxes => "boxes",
            Field::ListBoxStyle => "list-box-style",
            Field::NoteBoxStyle => "note-box-style",
            Field::ListBox => "list-box",
            Field::NoteBox => "note-box",
            Field::Accent => "accent",
            Field::Dates => "dates",
            Field::Width => "width",
            Field::Hints => "hints",
            Field::Splash => "splash",
            Field::UpdateNotice => "update-notice",
            Field::Enter => "enter",
            Field::LineNumbers => "line-numbers",
            Field::Piped => "piped",
            Field::HideMessages => "hide-messages",
            Field::HideAfter => "hide-after",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Field::Style => "Selector",
            Field::Boxes => "Boxes",
            Field::ListBoxStyle => "List box style",
            Field::NoteBoxStyle => "Note box style",
            Field::ListBox => "List box colour",
            Field::NoteBox => "Note box colour",
            Field::Accent => "Accent colour",
            Field::Dates => "Dates",
            Field::Width => "List width",
            Field::Hints => "Key hints",
            Field::Splash => "Launch animation",
            Field::UpdateNotice => "Update notice",
            Field::Enter => "Enter opens",
            Field::LineNumbers => "Line numbers",
            Field::Piped => "Piped output",
            Field::HideMessages => "Hide messages",
            Field::HideAfter => "Hide after",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Field::Style => "How the selected note is marked in the list.",
            Field::Boxes => "Boxes around the list and the note, or a line between them.",
            Field::ListBoxStyle => {
                "The lines of the box around the list, when boxes are on. The settings and the line picker use it too."
            }
            Field::NoteBoxStyle => "The lines of the box around the note, when boxes are on. The editor uses it too.",
            Field::ListBox => "Colour of the box around the list, when boxes are on.",
            Field::NoteBox => "Colour of the box around the note, when boxes are on.",
            Field::Accent => "Colour of the selection, the keys and the editor frame.",
            Field::Dates => "When each note last changed, in the list.",
            Field::Width => "How much of the screen the list takes.",
            Field::Hints => "The keys at the bottom of the notes list.",
            Field::Splash => "The logo when snag opens. --no-splash also turns it off.",
            Field::UpdateNotice => {
                "When a newer snag is out, say so when snag opens. To know, snag asks GitHub each time it opens, in the background. Off: snag never goes online."
            }
            Field::Enter => "Where Enter opens a note. e always opens the built-in editor, E always $EDITOR.",
            Field::LineNumbers => "Line numbers in the built-in editor.",
            Field::Piped => "What happens when a command piped into snag ends.",
            Field::HideMessages => {
                "Hide messages like \"saved\" on their own. Off, they stay until the next key. Errors always stay."
            }
            Field::HideAfter => "How long a message stays before it's hidden.",
        }
    }

    /// The current value, as the settings page shows it.
    pub fn shown(self, s: &Settings) -> &'static str {
        self.value(s).label()
    }

    /// What the current value does, if it needs saying.
    pub fn about(self, s: &Settings) -> &'static str {
        self.value(s).about()
    }

    /// Move to the next (`delta` 1) or previous (-1) value, wrapping around.
    pub fn step(self, s: &mut Settings, delta: isize) {
        self.value_mut(s).step(delta);
    }

    fn value(self, s: &Settings) -> &dyn Value {
        match self {
            Field::Style => &s.style,
            Field::Boxes => &s.boxes,
            Field::ListBoxStyle => &s.list_box_style,
            Field::NoteBoxStyle => &s.note_box_style,
            Field::ListBox => &s.list_box,
            Field::NoteBox => &s.note_box,
            Field::Accent => &s.accent,
            Field::Dates => &s.dates,
            Field::Width => &s.width,
            Field::Hints => &s.hints,
            Field::Splash => &s.splash,
            Field::UpdateNotice => &s.update_notice,
            Field::Enter => &s.enter,
            Field::LineNumbers => &s.line_numbers,
            Field::Piped => &s.piped,
            Field::HideMessages => &s.hide_messages,
            Field::HideAfter => &s.hide_after,
        }
    }

    fn value_mut(self, s: &mut Settings) -> &mut dyn Value {
        match self {
            Field::Style => &mut s.style,
            Field::Boxes => &mut s.boxes,
            Field::ListBoxStyle => &mut s.list_box_style,
            Field::NoteBoxStyle => &mut s.note_box_style,
            Field::ListBox => &mut s.list_box,
            Field::NoteBox => &mut s.note_box,
            Field::Accent => &mut s.accent,
            Field::Dates => &mut s.dates,
            Field::Width => &mut s.width,
            Field::Hints => &mut s.hints,
            Field::Splash => &mut s.splash,
            Field::UpdateNotice => &mut s.update_notice,
            Field::Enter => &mut s.enter,
            Field::LineNumbers => &mut s.line_numbers,
            Field::Piped => &mut s.piped,
            Field::HideMessages => &mut s.hide_messages,
            Field::HideAfter => &mut s.hide_after,
        }
    }
}

/// Any setting's value, so every field can be listed, stepped and saved alike.
trait Value {
    fn key(&self) -> &'static str;
    fn label(&self) -> &'static str;
    fn about(&self) -> &'static str;
    fn step(&mut self, delta: isize);
    fn set(&mut self, key: &str);
}

impl<T: Choice> Value for T {
    fn key(&self) -> &'static str {
        Choice::key(*self)
    }
    fn label(&self) -> &'static str {
        Choice::label(*self)
    }
    fn about(&self) -> &'static str {
        Choice::about(*self)
    }
    fn step(&mut self, delta: isize) {
        let at = T::ALL.iter().position(|v| v == self).unwrap_or(0) as isize;
        *self = T::ALL[(at + delta).rem_euclid(T::ALL.len() as isize) as usize];
    }
    fn set(&mut self, key: &str) {
        if let Some(v) = T::ALL.iter().find(|v| v.key() == key) {
            *self = *v;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_read_back_the_same() {
        let mut s = Settings::default();
        Field::Style.step(&mut s, 2);
        Field::Boxes.step(&mut s, 1);
        Field::ListBoxStyle.step(&mut s, 1);
        Field::NoteBoxStyle.step(&mut s, -1);
        Field::ListBox.step(&mut s, 1);
        Field::NoteBox.step(&mut s, 1);
        Field::Accent.step(&mut s, -1);
        Field::Dates.step(&mut s, 2);
        Field::Enter.step(&mut s, 1);
        Field::Piped.step(&mut s, 1);
        Field::HideMessages.step(&mut s, 1);
        Field::HideAfter.step(&mut s, 2);
        Field::UpdateNotice.step(&mut s, 1);
        assert!(!s.update_notice);
        assert!(!s.hide_messages);
        assert_eq!(s.hide_after, HideAfter::Ten);
        assert_eq!(s.style, ListStyle::Bar, "steps wrap around past the last style");
        assert!(!s.boxes);
        assert_eq!(s.list_box_style, BoxStyle::Rounded);
        assert_eq!(s.note_box_style, BoxStyle::Shadow, "steps wrap around backwards too");
        assert_eq!(s.list_box, Colour::Green);
        assert_eq!(s.note_box, Colour::Cyan, "steps wrap around past grey");
        assert_eq!(s.accent, Colour::Grey);
        assert_eq!(s.dates, Dates::Age);
        assert_eq!(Settings::parse(&s.to_text()), s);
    }

    #[test]
    fn unknown_lines_and_values_are_skipped() {
        let s = Settings::parse("# hi\nselector = table\naccent = plaid\nfoo = bar\nnot a setting\n  boxes=off  \n");
        assert_eq!(s.style, ListStyle::Table);
        assert_eq!(s.accent, Colour::Cyan);
        assert!(!s.boxes);
        assert_eq!(Settings::parse(""), Settings::default());
    }

    #[test]
    fn every_setting_is_on_one_tab() {
        for field in Field::ALL {
            let tabs = Field::VISUALS.contains(&field) as u8 + Field::TWEAKS.contains(&field) as u8;
            assert_eq!(tabs, 1, "{field:?}");
        }
        assert_eq!(Field::VISUALS.len() + Field::TWEAKS.len(), Field::ALL.len());
    }

    #[test]
    fn ages_are_short() {
        let now = SystemTime::now();
        let ago = |mins: u64| Dates::Age.show(now - std::time::Duration::from_secs(mins * 60), now).unwrap();
        assert_eq!(ago(0), "now");
        assert_eq!(ago(12), "12m");
        assert_eq!(ago(130), "2h");
        assert_eq!(ago(3 * 1440), "3d");
        assert!(ago(60 * 1440).len() <= Dates::Age.width());
        assert_eq!(Dates::Off.show(now, now), None);
    }
}
