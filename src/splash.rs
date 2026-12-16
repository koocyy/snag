//! Launch animation. The snag. logo materialises in the middle of the screen
//! (each block builds up ░ ▒ ▓ █ as a slanted wave passes), its full stop
//! blinks once like a cursor, then the logo fades out and the notes app fades
//! in from black. Any key skips it; `--no-splash` turns it off.
//!
//! When a newer snag is out, the full stop heats up and blows up instead, and
//! the news falls out of the blast (`splash/blast.rs`). With the logo off, the
//! blast plays on its own.

mod blast;

use crate::screen::Screen;
use crate::update::Release;
use anyhow::Result;
use blast::Blast;
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::io::Write;
use std::time::{Duration, Instant};

const ART: &str = include_str!("../assets/logo.txt");

// Timeline, in seconds.
const SWEEP: f32 = 0.60; // the logo materialises
const HOLD: f32 = 0.35; // it rests while the full stop blinks
const BLINK: (f32, f32) = (0.10, 0.22); // full stop off, within HOLD
const FADE_OUT: f32 = 0.18; // the logo fades away
const APP_IN: f32 = 0.38; // the app fades in
const LOGO_END: f32 = SWEEP + HOLD + FADE_OUT;

/// How many columns the build-up wave spans.
const RAMP: f32 = 12.0;
/// Shading steps a block passes through before it's solid.
const BUILD: [char; 3] = ['░', '▒', '▓'];
/// Colour assumed for text in the terminal's default colour while fading.
const DEFAULT_FG: (u8, u8, u8) = (204, 204, 204);

/// Plays the launch animation, then fades in the app `draw_app` draws.
/// `logo_on` is false when the launch animation is turned off. `news` (None
/// when the update notice is off) says whether a newer snag is out. It's
/// asked once the logo has built up, since the check may still be running
/// when snag starts. Returns the release the animation announced, if any.
pub fn play<W: Write>(
    screen: &mut Screen<W>,
    logo_on: bool,
    mut news: Option<&mut dyn FnMut() -> Option<Release>>,
    mut draw_app: impl FnMut(&mut Frame),
) -> Result<Option<Release>> {
    let logo = Logo::parse(ART);
    let size = screen.size()?;
    let area = Rect::new(0, 0, size.width, size.height);
    // Leave room under the logo in case there's news.
    let room = if news.is_some() { blast::ROWS } else { 0 };

    let mut place = None; // the logo's top left, when it shows
    let mut blast: Option<Blast> = None;
    let mut announced = None;
    let mut ask_later = false;
    let mut from = 0.0; // where in the timeline to start
    if logo_on && logo.fits(area, room) {
        place = Some(logo.place(area, room));
        ask_later = news.is_some();
    } else {
        // The logo is off, or there's no room for it with news under it:
        // any news blows up on its own.
        if let Some(release) = news.as_mut().and_then(|ask| ask()) {
            blast = Blast::alone(&logo, &release, area);
            announced = blast.as_ref().map(|_| release);
        }
        if blast.is_some() {
            from = blast::ALONE_FROM;
        } else if logo_on && logo.fits(area, 0) {
            place = Some(logo.place(area, 0));
        } else if logo_on {
            from = LOGO_END; // too small for the logo: just fade the app in
        } else {
            return Ok(None);
        }
    }

    let start = Instant::now();
    loop {
        let t = start.elapsed().as_secs_f32() + from;
        if ask_later && t >= SWEEP + HOLD {
            ask_later = false;
            if let (Some(release), Some(at)) = (news.as_mut().and_then(|ask| ask()), place) {
                blast = Some(Blast::with_logo(&logo, &release, area, at));
                announced = Some(release);
            }
        }
        let end = if blast.is_some() { blast::END } else { LOGO_END };
        if t >= end + APP_IN {
            return Ok(announced);
        }
        screen.draw(|f| {
            if t >= end {
                draw_app(f);
                dim(f.buffer_mut(), ease_out((t - end) / APP_IN));
            } else if let Some(blast) = &blast {
                blast.draw(f.buffer_mut(), &logo, t);
            } else if let Some(at) = place {
                logo.draw(f.buffer_mut(), at, t);
            }
        })?;
        if event::poll(Duration::from_millis(12))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            return Ok(announced);
        }
    }
}

struct Logo {
    /// The art without blank edges: rows of characters, ' ' is empty.
    rows: Vec<Vec<char>>,
    width: u16,
    height: u16,
    /// Cells of the full stop (the logo's rightmost separate shape).
    dot: Vec<(usize, usize)>,
    /// Where the slanted wave ends.
    span: f32,
}

impl Logo {
    fn parse(art: &str) -> Self {
        let mut lines: Vec<&str> = art.lines().map(str::trim_end).collect();
        while lines.first().is_some_and(|l| l.is_empty()) {
            lines.remove(0);
        }
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        let indent = lines
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| l.chars().take_while(|c| *c == ' ').count())
            .min()
            .unwrap_or(0);
        let rows: Vec<Vec<char>> = lines.iter().map(|l| l.chars().skip(indent).collect()).collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        let dot = rightmost_shape(&rows);
        Self {
            span: width as f32 + slant(rows.len()),
            width: width as u16,
            height: rows.len() as u16,
            rows,
            dot,
        }
    }

    /// Whether the logo fits, with `below` free rows under it.
    fn fits(&self, area: Rect, below: u16) -> bool {
        self.width + 2 <= area.width && self.height + below + 2 <= area.height
    }

    /// The logo's top left: in the middle, together with `below` rows under it.
    fn place(&self, area: Rect, below: u16) -> (u16, u16) {
        let x = area.x + area.width.saturating_sub(self.width) / 2;
        let y = area.y + area.height.saturating_sub(self.height + below) / 2;
        (x, y)
    }

    fn draw(&self, buf: &mut Buffer, (x0, y0): (u16, u16), t: f32) {
        let fade = if t > SWEEP + HOLD { 1.0 - ease_in((t - SWEEP - HOLD) / FADE_OUT) } else { 1.0 };
        for (r, row) in self.rows.iter().enumerate() {
            for (c, &ch) in row.iter().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let Some((glyph, level)) = self.cell(t, r, c, ch) else { continue };
                let v = ((level * fade).clamp(0.0, 1.0) * 255.0).round() as u8;
                if let Some(cell) = buf.cell_mut((x0 + c as u16, y0 + r as u16)) {
                    cell.set_char(glyph).set_fg(Color::Rgb(v, v, v));
                }
            }
        }
    }

    /// What one logo cell shows at time t, before any fading out: its
    /// character and brightness (0 to 1).
    fn cell(&self, t: f32, r: usize, c: usize, ch: char) -> Option<(char, f32)> {
        // Build-up: how far the wave has passed this cell.
        let p = if t < SWEEP {
            let head = -RAMP + (self.span + 2.0 * RAMP) * ease_in_out(t / SWEEP);
            ((head - (c as f32 + slant(r))) / RAMP).clamp(0.0, 1.0)
        } else {
            1.0
        };
        if p <= 0.0 {
            return None;
        }
        let glyph = if p < 1.0 { BUILD[((p * BUILD.len() as f32) as usize).min(BUILD.len() - 1)] } else { ch };
        if (BLINK.0..BLINK.1).contains(&(t - SWEEP)) && self.dot.contains(&(r, c)) {
            return None;
        }
        Some((glyph, 0.25 + 0.75 * ease_out(p)))
    }
}

/// Lower rows start a little later, so the wave runs at a slant.
fn slant(row: usize) -> f32 {
    row as f32 * 0.6
}

/// The cells of the separate shape furthest to the right, if it's small
/// (the full stop of "snag."). Empty if there isn't one.
fn rightmost_shape(rows: &[Vec<char>]) -> Vec<(usize, usize)> {
    let filled = |r: usize, c: usize| rows.get(r).and_then(|row| row.get(c)).is_some_and(|ch| *ch != ' ');
    let total: usize = rows.iter().map(|row| row.iter().filter(|c| **c != ' ').count()).sum();
    let mut seen = vec![vec![false; rows.iter().map(Vec::len).max().unwrap_or(0)]; rows.len()];
    let mut best: Vec<(usize, usize)> = Vec::new();
    let mut best_left = 0;
    for r in 0..rows.len() {
        for c in 0..rows[r].len() {
            if !filled(r, c) || seen[r][c] {
                continue;
            }
            // Flood-fill one shape.
            let mut shape = Vec::new();
            let mut stack = vec![(r, c)];
            seen[r][c] = true;
            while let Some((y, x)) = stack.pop() {
                shape.push((y, x));
                let neighbours = [(y.wrapping_sub(1), x), (y + 1, x), (y, x.wrapping_sub(1)), (y, x + 1)];
                for (ny, nx) in neighbours {
                    if filled(ny, nx) && !seen[ny][nx] {
                        seen[ny][nx] = true;
                        stack.push((ny, nx));
                    }
                }
            }
            let left = shape.iter().map(|&(_, x)| x).min().unwrap_or(0);
            if best.is_empty() || left > best_left {
                best_left = left;
                best = shape;
            }
        }
    }
    if best.len() * 10 > total { Vec::new() } else { best }
}

/// Scale every colour on screen towards black: k = 0 is black, 1 is unchanged.
fn dim(buf: &mut Buffer, k: f32) {
    if k >= 1.0 {
        return;
    }
    for cell in &mut buf.content {
        cell.fg = scale(rgb(cell.fg).unwrap_or(DEFAULT_FG), k);
        if let Some(bg) = rgb(cell.bg) {
            cell.bg = scale(bg, k);
        }
    }
}

fn scale((r, g, b): (u8, u8, u8), k: f32) -> Color {
    let k = k.clamp(0.0, 1.0);
    let s = |v: u8| (v as f32 * k).round() as u8;
    Color::Rgb(s(r), s(g), s(b))
}

/// Approximate RGB for a terminal colour; None for the terminal's own default.
fn rgb(color: Color) -> Option<(u8, u8, u8)> {
    const ANSI: [(u8, u8, u8); 16] = [
        (12, 12, 12),
        (197, 15, 31),
        (19, 161, 14),
        (193, 156, 0),
        (0, 55, 218),
        (136, 23, 152),
        (58, 150, 221),
        (204, 204, 204),
        (118, 118, 118),
        (231, 72, 86),
        (22, 198, 12),
        (249, 241, 165),
        (59, 120, 255),
        (180, 0, 158),
        (97, 214, 214),
        (242, 242, 242),
    ];
    Some(match color {
        Color::Reset => return None,
        Color::Rgb(r, g, b) => (r, g, b),
        Color::Black => ANSI[0],
        Color::Red => ANSI[1],
        Color::Green => ANSI[2],
        Color::Yellow => ANSI[3],
        Color::Blue => ANSI[4],
        Color::Magenta => ANSI[5],
        Color::Cyan => ANSI[6],
        Color::Gray => ANSI[7],
        Color::DarkGray => ANSI[8],
        Color::LightRed => ANSI[9],
        Color::LightGreen => ANSI[10],
        Color::LightYellow => ANSI[11],
        Color::LightBlue => ANSI[12],
        Color::LightMagenta => ANSI[13],
        Color::LightCyan => ANSI[14],
        Color::White => ANSI[15],
        Color::Indexed(i @ 0..=15) => ANSI[i as usize],
        Color::Indexed(i @ 16..=231) => {
            let i = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            (level(i / 36), level(i / 6 % 6), level(i % 6))
        }
        Color::Indexed(i) => {
            let v = 8 + (i - 232) * 10;
            (v, v, v)
        }
    })
}

fn ease_in(x: f32) -> f32 {
    x.clamp(0.0, 1.0).powi(3)
}

fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

fn ease_in_out(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn logo_art_parses_with_its_full_stop() {
        let logo = Logo::parse(ART);
        assert_eq!((logo.width, logo.height), (78, 15));
        assert!(!logo.dot.is_empty(), "full stop not found");
        // The full stop is the small shape at the far right, nowhere near the g.
        assert!(logo.dot.iter().all(|&(_, c)| c >= 70), "{:?}", logo.dot);
    }

    #[test]
    fn timeline_builds_up_blinks_and_fades() {
        let logo = Logo::parse(ART);
        let (r, c) = (1, 1); // a block at the left edge of the s
        assert_eq!(logo.rows[r][c], '█');
        assert!(logo.cell(0.0, r, c, '█').is_none(), "nothing shows at the start");
        let (glyph, level) = logo.cell(SWEEP, r, c, '█').unwrap();
        assert_eq!((glyph, level), ('█', 1.0), "solid and full brightness once built");
        let dot = logo.dot[0];
        assert!(logo.cell(SWEEP + 0.15, dot.0, dot.1, '█').is_none(), "full stop off mid-blink");
        assert!(logo.cell(SWEEP + 0.15, r, c, '█').is_some(), "letters stay on during the blink");
        // Fading out: drawn dimmer, but not gone yet.
        let mut buf = Buffer::empty(Rect::new(0, 0, 80, 15));
        logo.draw(&mut buf, (0, 0), SWEEP + HOLD + FADE_OUT * 0.5);
        let Color::Rgb(v, _, _) = buf[(c as u16, r as u16)].fg else { panic!("not drawn") };
        assert!(v > 0 && v < 255, "{v}");
    }

    #[test]
    fn dim_scales_colours_but_keeps_the_terminal_background() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 1));
        buf.content[0].fg = Color::Rgb(200, 100, 50);
        buf.content[1].bg = Color::Reset;
        dim(&mut buf, 0.5);
        assert_eq!(buf.content[0].fg, Color::Rgb(100, 50, 25));
        assert_eq!(buf.content[1].bg, Color::Reset);
        assert_eq!(buf.content[1].fg, Color::Rgb(102, 102, 102));
    }

    #[test]
    fn renders_mid_build_up() {
        let logo = Logo::parse(ART);
        let mut term = Terminal::new(TestBackend::new(84, 17)).unwrap();
        for t in [SWEEP * 0.45, SWEEP + 0.15] {
            term.draw(|f| logo.draw(f.buffer_mut(), (3, 1), t)).unwrap();
            println!("t = {t:.2}s\n{}", term.backend());
        }
    }
}
