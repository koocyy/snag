//! How list rows and boxes are drawn in each style, shared by the notes list,
//! the settings page, the editor and the line picker.

use crate::settings::{BoxStyle, ListStyle};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::symbols::border;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Padding};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Background of the selected row in the table style: a step above black.
const SOFT: Color = Color::Indexed(236);

/// How one row looks: what goes before it, and the styles of the whole row,
/// of its title and of its meta (dates, counts, values).
pub struct Mark {
    pub prefix: Span<'static>,
    pub row: Style,
    pub title: Style,
    pub meta: Style,
}

pub fn mark(style: ListStyle, selected: bool, accent: Color) -> Mark {
    let plain = Style::new();
    let dim = plain.fg(Color::DarkGray);
    let (prefix, row, title, meta) = match (style, selected) {
        (ListStyle::Reverse, true) => (" ".into(), plain.add_modifier(Modifier::REVERSED), plain, plain),
        (ListStyle::Bar | ListStyle::TwoLine, true) => ("▌ ".fg(accent), plain, plain.bold(), dim),
        (ListStyle::Bar | ListStyle::TwoLine, false) => ("  ".into(), plain, plain, dim),
        (ListStyle::Table, true) => (" ".into(), plain.bg(SOFT), plain, plain.fg(Color::Gray)),
        (ListStyle::Tint, true) => (" ".into(), plain, plain.fg(accent), dim),
        (ListStyle::Arrow, true) => ("› ".into(), plain.bg(Color::DarkGray).bold(), plain, plain.fg(Color::Gray)),
        (ListStyle::Arrow, false) => ("  ".into(), plain, plain, dim),
        (ListStyle::Reverse | ListStyle::Table | ListStyle::Tint, false) => (" ".into(), plain, plain, dim),
    };
    Mark { prefix, row, title, meta }
}

/// One row exactly `width` wide: the mark, then `title` cut to fit, then `meta`
/// flush right, then one space.
pub fn row(mark: &Mark, title: &str, meta: &str, width: usize) -> Line<'static> {
    let inner = width.saturating_sub(mark.prefix.width() + 1);
    let (title, meta) = fit(title, meta, inner);
    Line::from(vec![mark.prefix.clone(), Span::styled(title, mark.title), Span::styled(meta, mark.meta), " ".into()])
        .style(mark.row)
}

/// `left` cut to fit (ending in …) and padded, so that `left + right` is
/// exactly `width` wide, with at least two spaces between them. When that
/// would leave `left` almost no room, `right` is dropped instead.
pub fn fit(left: &str, right: &str, width: usize) -> (String, String) {
    let mut rw = right.width();
    if rw > 0 && width.saturating_sub(rw + 2) < left.width().min(8) {
        rw = 0;
    }
    let right = if rw > 0 { right } else { "" };
    let room = width.saturating_sub(if rw > 0 { rw + 2 } else { 0 });
    let mut out = String::new();
    if left.width() <= room {
        out.push_str(left);
    } else if room > 0 {
        let mut used = 0;
        for c in left.chars() {
            let w = c.width().unwrap_or(0);
            if used + w + 1 > room {
                break;
            }
            out.push(c);
            used += w;
        }
        out.push('…');
    }
    let pad = width.saturating_sub(out.width() + rw);
    out.extend(std::iter::repeat_n(' ', pad));
    (out, right.to_string())
}

/// Pad `s` with spaces to `width`, so a row's background reaches the edge.
pub fn pad(s: &str, width: usize) -> String {
    let mut out = s.to_string();
    out.extend(std::iter::repeat_n(' ', width.saturating_sub(s.width())));
    out
}

/// A box in `style`, its lines in `colour`. For the shadow style, draw the
/// shadow first with [`shadow`] and put the box in the area it returns.
pub fn frame(style: BoxStyle, colour: Color) -> Block<'static> {
    let block = Block::new().border_style(Style::new().fg(colour));
    match style {
        // With no side lines, a space keeps the text clear of its neighbour.
        BoxStyle::TopLine => block.borders(Borders::TOP).border_set(border::PLAIN).padding(Padding::horizontal(1)),
        BoxStyle::LeftBar => block.borders(Borders::LEFT).border_set(border::THICK).padding(Padding::left(1)),
        _ => block.borders(Borders::ALL).border_set(border_set(style)),
    }
}

fn border_set(style: BoxStyle) -> border::Set<'static> {
    let custom = |corners: [&'static str; 4], vertical: &'static str, horizontal: &'static str| border::Set {
        top_left: corners[0],
        top_right: corners[1],
        bottom_left: corners[2],
        bottom_right: corners[3],
        vertical_left: vertical,
        vertical_right: vertical,
        horizontal_top: horizontal,
        horizontal_bottom: horizontal,
    };
    match style {
        BoxStyle::Plain | BoxStyle::TopLine | BoxStyle::Shadow => border::PLAIN,
        BoxStyle::Rounded => border::ROUNDED,
        BoxStyle::Double => border::DOUBLE,
        BoxStyle::Thick | BoxStyle::LeftBar => border::THICK,
        BoxStyle::DoubleTop => custom(["╒", "╕", "╘", "╛"], "│", "═"),
        BoxStyle::DoubleSides => custom(["╓", "╖", "╙", "╜"], "║", "─"),
        BoxStyle::Dashed => border::LIGHT_DOUBLE_DASHED,
        BoxStyle::Dotted => border::LIGHT_QUADRUPLE_DASHED,
        BoxStyle::HeavyDashed => border::HEAVY_TRIPLE_DASHED,
        BoxStyle::Ascii => custom(["+", "+", "+", "+"], "|", "-"),
        BoxStyle::HalfBlock => border::QUADRANT_OUTSIDE,
        BoxStyle::Inset => border::QUADRANT_INSIDE,
        BoxStyle::Thin => border::ONE_EIGHTH_WIDE,
        BoxStyle::Solid => border::FULL,
        BoxStyle::Blocky => border::PROPORTIONAL_WIDE,
        BoxStyle::Corners => custom(["┌", "┐", "└", "┘"], " ", " "),
    }
}

/// For the shadow style: shade the column right of `area` and the row below
/// it, one cell in, and return the rest for the box. Other styles get `area` back.
pub fn shadow(buf: &mut Buffer, area: Rect, style: BoxStyle) -> Rect {
    if style != BoxStyle::Shadow || area.width < 4 || area.height < 3 {
        return area;
    }
    let (right, bottom) = (area.right() - 1, area.bottom() - 1);
    let cells = (area.y + 1..=bottom).map(|y| (right, y)).chain((area.x + 1..right).map(|x| (x, bottom)));
    for pos in cells {
        if let Some(cell) = buf.cell_mut(pos) {
            cell.set_symbol("░").set_fg(Color::DarkGray);
        }
    }
    Rect { width: area.width - 1, height: area.height - 1, ..area }
}

/// A line of key hints: each key in the accent colour, then what it does.
/// Hints that don't fit in `width` are left out rather than cut in half.
pub fn help_line(pairs: &[(&'static str, &'static str)], accent: Color, width: u16) -> Line<'static> {
    let mut spans = Vec::new();
    let mut room = width as usize;
    for (key, what) in pairs {
        let (key, what) = (format!(" {key}"), format!(" {what} "));
        let needs = key.width() + what.width();
        if needs <= room {
            room -= needs;
            spans.push(key.fg(accent).bold());
            spans.push(what.dark_gray());
        }
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_cuts_long_titles_and_keeps_the_width() {
        assert_eq!(fit("todo", "Dec 16", 14), ("todo    ".to_string(), "Dec 16".to_string()));
        assert_eq!(fit("privesc ideas", "Dec 16", 18), ("privesc i…  ".to_string(), "Dec 16".to_string()));
        assert_eq!(fit("privesc ideas", "", 8).0, "privesc…");
        assert_eq!(fit("片仮名カタカナ", "", 6).0, "片仮… ");
        assert_eq!(fit("anything", "too wide for it", 4), ("any…".to_string(), String::new()));
        // A narrow list keeps its titles and drops the dates.
        assert_eq!(fit("privesc ideas", "Dec 16 10:57", 16), ("privesc ideas   ".to_string(), String::new()));
        assert_eq!(fit("todo", "Dec 16 10:57", 18).1, "Dec 16 10:57");
    }

    #[test]
    fn every_box_style_draws_in_any_size() {
        use crate::settings::Choice;
        use ratatui::widgets::Widget;
        for style in BoxStyle::ALL {
            for (w, h) in [(20, 6), (4, 3), (1, 1), (0, 0)] {
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(Rect::new(0, 0, 20, 6));
                let inside = shadow(&mut buf, area, *style);
                frame(*style, Color::Cyan).title(" notes ").render(inside, &mut buf);
            }
        }
    }

    #[test]
    fn shadow_sits_below_and_right() {
        use ratatui::widgets::Widget;
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 4));
        let area = buf.area;
        let inside = shadow(&mut buf, area, BoxStyle::Shadow);
        frame(BoxStyle::Shadow, Color::Cyan).render(inside, &mut buf);
        let rows: Vec<String> =
            (0..4).map(|y| (0..6).map(|x| buf[(x, y)].symbol().to_string()).collect()).collect();
        assert_eq!(rows, ["┌───┐ ", "│   │░", "└───┘░", " ░░░░░"]);
    }

    #[test]
    fn hints_that_dont_fit_are_left_out() {
        let pairs = [("n", "new"), ("J/K", "scroll"), ("q", "quit")];
        let line = help_line(&pairs, Color::Cyan, 18);
        assert_eq!(line.to_string(), " n new  q quit ");
    }

    #[test]
    fn rows_fill_the_width_in_every_style() {
        for style in <ListStyle as crate::settings::Choice>::ALL {
            for selected in [true, false] {
                let line = row(&mark(*style, selected, Color::Cyan), "box1", "Dec 16 10:57", 30);
                assert_eq!(line.width(), 30, "{style:?}");
            }
        }
    }
}
