//! The update notice. The logo's full stop heats up, shakes and blows up in
//! yellow, orange and grey smoke, sparks fly, and the news falls out of the
//! blast, straight down to just under the logo, right below where the full
//! stop was:
//!
//! ```text
//! snag 0.3.0 "your-way" is out
//! run: snag update
//! ```

use super::{HOLD, Logo, SWEEP, ease_in, ease_out};
use crate::update::Release;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::f32::consts::TAU;
use unicode_width::UnicodeWidthChar;

// Timeline, in seconds, going on from the logo's.
const CHARGE: f32 = 0.30; // the full stop heats up and shakes
const AT: f32 = SWEEP + HOLD + CHARGE; // it blows up
const SHOW: f32 = 2.3; // from the blast until everything fades
const FADE: f32 = 0.25;
pub const END: f32 = AT + SHOW + FADE;
/// Where a blast without the logo starts: its full stop is there, about to heat up.
pub const ALONE_FROM: f32 = SWEEP + HOLD - 0.1;
/// Rows the news takes under the logo: a gap and two lines.
pub const ROWS: u16 = 3;

/// Fireball radius in rows (a row is about two columns tall).
const R_MAX: f32 = 4.2;
const SPARKS: i32 = 34;
/// How fast the news falls, in rows per second squared.
const GRAVITY: f32 = 80.0;

type Rgb = (u8, u8, u8);

pub struct Blast {
    /// Whether the logo's letters show (false: only its full stop, on its own).
    letters: bool,
    /// The logo's top left. Without the letters it may be off screen.
    origin: (f32, f32),
    /// The news, line by line: each character's column and final colour.
    lines: Vec<Vec<(u16, char, Rgb)>>,
    /// The news's top left.
    news_at: (f32, f32),
}

impl Blast {
    /// The blast with the logo at `at`, which has room for the news under it.
    pub fn with_logo(logo: &Logo, release: &Release, area: Rect, at: (u16, u16)) -> Self {
        let lines = news(release);
        let origin = (at.0 as f32, at.1 as f32);
        let x = under_dot(logo, origin, width(&lines), area);
        Self { letters: true, origin, news_at: (x, origin.1 + logo.height as f32 + 1.0), lines }
    }

    /// Just the full stop blowing up in the middle of the screen, for when the
    /// logo is off or doesn't fit. None if even the news doesn't fit.
    pub fn alone(logo: &Logo, release: &Release, area: Rect) -> Option<Self> {
        let lines = news(release);
        let w = width(&lines);
        let top = logo.dot.iter().map(|&(r, _)| r).min()? as f32;
        let bottom = logo.dot.iter().map(|&(r, _)| r).max()? as f32;
        // The full stop, a gap of two rows, the news.
        let block = bottom - top + 3.0 + lines.len() as f32;
        if w + 2 > area.width || block + 2.0 > area.height as f32 {
            return None;
        }
        let (_, col) = centre(logo);
        let x0 = (area.x + area.width / 2) as f32 - col.round();
        let y0 = area.y as f32 + ((area.height as f32 - block) / 2.0).floor() - top;
        let origin = (x0, y0);
        let x = under_dot(logo, origin, w, area);
        Some(Self { letters: false, origin, news_at: (x, y0 + bottom + 3.0), lines })
    }

    pub fn draw(&self, buf: &mut Buffer, logo: &Logo, t: f32) {
        let u = t - AT; // time since the blast; negative before it
        let fade = 1.0 - ease_in((u - SHOW) / FADE);
        let (ox, oy) = self.origin;
        let (row, col) = centre(logo);
        let (cx, cy) = (ox + col, oy + row);

        // The logo, lit up orange for a moment by the blast.
        if self.letters {
            for (r, line) in logo.rows.iter().enumerate() {
                for (c, &ch) in line.iter().enumerate() {
                    if ch == ' ' || logo.dot.contains(&(r, c)) {
                        continue;
                    }
                    let Some((glyph, level)) = logo.cell(t, r, c, ch) else { continue };
                    let (x, y) = (ox + c as f32 + 0.5, oy + r as f32 + 0.5);
                    let mut rgb = grey(level);
                    if u > 0.0 {
                        let glow = (-u * 6.0).exp() * (1.0 - dist(x - cx, y - cy) / (R_MAX * 2.4)).clamp(0.0, 1.0);
                        rgb = mix(rgb, shade((255, 165, 60), level), glow);
                    }
                    put(buf, x, y, glyph, rgb, fade);
                }
            }
        }

        // The full stop builds up and blinks like the rest of the logo, then
        // heats up and shakes, and it's gone once it blows.
        if u < 0.0 {
            let charge = ((t - SWEEP - HOLD) / CHARGE).clamp(0.0, 1.0);
            let shake = match charge > 0.5 {
                true if (t * 30.0) as i32 % 2 == 0 => 1.0,
                true => -1.0,
                false => 0.0,
            };
            let appear = if self.letters { 1.0 } else { ((t - ALONE_FROM) / 0.12).clamp(0.0, 1.0) };
            for &(r, c) in &logo.dot {
                let Some((glyph, level)) = logo.cell(t, r, c, '█') else { continue };
                let rgb = if charge < 0.6 {
                    mix(grey(level), fire(0.8), charge / 0.6)
                } else {
                    mix(fire(0.8), fire(1.0), (charge - 0.6) / 0.4)
                };
                put(buf, ox + c as f32 + 0.5 + shake, oy + r as f32 + 0.5, glyph, shade(rgb, appear), fade);
            }
        }

        // The fireball, cooling into grey smoke that drifts up.
        if (0.0..1.2).contains(&u) {
            let (rx, ry) = ((R_MAX * 2.0 * 1.25) as i32 + 1, (R_MAX * 1.25) as i32 + 3);
            let (ix, iy) = (cx as i32, cy as i32);
            for y in iy - ry..=iy + ry {
                for x in ix - rx..=ix + rx {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    if let Some((glyph, rgb)) = fireball(u, px - cx, py - cy, x, y) {
                        put(buf, px, py, glyph, rgb, fade);
                    }
                }
            }
        }

        // Sparks flying out, slowing down and falling.
        if u >= 0.0 {
            for i in 0..SPARKS {
                let life = 0.5 + 0.6 * hash(i, 0, 9);
                let age = u / life;
                if age >= 1.0 {
                    continue;
                }
                let angle = hash(i, 1, 9) * TAU;
                let speed = 6.0 + 10.0 * hash(i, 2, 9);
                let travel = speed / 2.8 * (1.0 - (-2.8 * u).exp());
                let x = cx + angle.cos() * travel * 2.0;
                let y = cy + angle.sin() * travel + 3.0 * u * u;
                let glyph = if age < 0.3 { '*' } else if age < 0.65 { '·' } else { '.' };
                put(buf, x, y, glyph, shade(fire(1.0 - age * 0.85), 1.0 - age * 0.4), fade);
            }
        }

        // The news drops out of the blast and falls straight down into place,
        // the letters nearest the middle first. They land hot and cool down.
        // The bottom line falls first, so no letter falls through one that landed.
        let (nx, ny) = self.news_at;
        let last = self.lines.len().saturating_sub(1);
        let mut k = 0;
        for (li, line) in self.lines.iter().enumerate().rev() {
            for &(col, ch, final_rgb) in line {
                if ch == ' ' {
                    continue;
                }
                k += 1;
                let (tx, ty) = (nx + col as f32 + 0.5, ny + li as f32 + 0.5);
                let from_middle = ((tx - cx) * 0.5).abs();
                let falling = u - (0.12 + from_middle * 0.025 + (last - li) as f32 * 0.07 + hash(k, 1, 4) * 0.05);
                if falling < 0.0 {
                    continue;
                }
                let sy = cy + (hash(k, 2, 4) - 0.6) * 1.5;
                let lands = (2.0 * (ty - sy).max(0.0) / GRAVITY).sqrt();
                let y = (sy + 0.5 * GRAVITY * falling * falling).min(ty);
                let rgb = if falling < lands {
                    fire(0.95 - 0.4 * falling / lands)
                } else {
                    mix(fire(0.55), final_rgb, (falling - lands) / 0.35)
                };
                put(buf, tx, y, ch, rgb, fade);
            }
        }
    }
}

/// The news, with the version and name picked out.
fn news(release: &Release) -> Vec<Vec<(u16, char, Rgb)>> {
    const TEXT: Rgb = (235, 235, 235);
    const AMBER: Rgb = (255, 190, 70);
    const DIM: Rgb = (125, 125, 125);
    const KEYS: Rgb = (200, 200, 200);
    let line = |parts: &[(&str, Rgb)]| {
        let mut col = 0;
        let mut out = Vec::new();
        for &(text, rgb) in parts {
            for ch in text.chars() {
                out.push((col, ch, rgb));
                col += ch.width().unwrap_or(0) as u16;
            }
        }
        out
    };
    let shown = release.show();
    vec![line(&[("snag ", TEXT), (&shown, AMBER), (" is out", TEXT)]), line(&[("run: ", DIM), ("snag update", KEYS)])]
}

fn width(lines: &[Vec<(u16, char, Rgb)>]) -> u16 {
    lines.iter().filter_map(|l| l.last().map(|&(col, ch, _)| col + ch.width().unwrap_or(0) as u16)).max().unwrap_or(0)
}

/// The middle of the full stop, in (row, column) from the logo's top left.
fn centre(logo: &Logo) -> (f32, f32) {
    let n = logo.dot.len().max(1) as f32;
    let row = logo.dot.iter().map(|&(r, _)| r as f32 + 0.5).sum::<f32>() / n;
    let col = logo.dot.iter().map(|&(_, c)| c as f32 + 0.5).sum::<f32>() / n;
    (row, col)
}

/// Left edge for news `w` wide, centred under the full stop, kept on screen.
fn under_dot(logo: &Logo, origin: (f32, f32), w: u16, area: Rect) -> f32 {
    let cx = origin.0 + centre(logo).1;
    let right_most = area.right().saturating_sub(w).max(area.x) as f32;
    (cx - w as f32 / 2.0).round().clamp(area.x as f32, right_most)
}

/// One cell of the fireball `u` seconds after the blast, `dx`, `dy` cells from
/// its middle.
fn fireball(u: f32, dx: f32, dy: f32, x: i32, y: i32) -> Option<(char, Rgb)> {
    let d = dist(dx, dy + 1.8 * u * u); // the cloud drifts up as it cools
    let r = R_MAX * ease_out(u / 0.3);
    let edge = r * (0.7 + 0.5 * hash(x, y, 1));
    if edge <= 0.0 || d > edge {
        return None;
    }
    let s = d / edge;
    let mut dens = 1.0 - 0.5 * s * s;
    // The middle burns out, so it turns into a ring that thins away.
    let hole = r * ease_in((u - 0.15) / 0.55);
    if hole > 0.0 {
        dens *= ((d - hole * 0.55) / (hole * 0.45)).clamp(0.0, 1.0);
    }
    dens *= 1.0 - ease_in((u - 0.3) / 0.75);
    let flicker = hash(x, y, 2 + (u * 20.0) as i32);
    dens -= flicker * 0.3 * (u / 0.6).min(1.0);
    if dens < 0.12 {
        return None;
    }
    let heat = (1.0 - 0.4 * s) - u * 0.9 + (flicker - 0.5) * 0.2;
    let glyph = match dens {
        d if d >= 0.8 => '█',
        d if d >= 0.58 => '▓',
        d if d >= 0.36 => '▒',
        _ => '░',
    };
    Some((glyph, shade(fire(heat), 0.45 + 0.55 * dens)))
}

/// Fire colours: 0 is grey smoke, then embers, orange, yellow, 1 is white-hot.
fn fire(heat: f32) -> Rgb {
    const STOPS: [(f32, Rgb); 5] = [
        (0.0, (90, 90, 90)),
        (0.28, (200, 82, 20)),
        (0.55, (255, 128, 24)),
        (0.8, (255, 208, 60)),
        (1.0, (255, 250, 228)),
    ];
    let h = heat.clamp(0.0, 1.0);
    for w in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if h <= b {
            return mix(ca, cb, (h - a) / (b - a));
        }
    }
    STOPS[4].1
}

fn put(buf: &mut Buffer, x: f32, y: f32, ch: char, rgb: Rgb, fade: f32) {
    if x < 0.0 || y < 0.0 || x >= u16::MAX as f32 || y >= u16::MAX as f32 {
        return;
    }
    let (r, g, b) = shade(rgb, fade);
    if let Some(cell) = buf.cell_mut((x as u16, y as u16)) {
        cell.set_char(ch).set_fg(Color::Rgb(r, g, b));
    }
}

/// Distance in rows; a cell is about twice as tall as it is wide.
fn dist(dx: f32, dy: f32) -> f32 {
    ((dx * 0.5).powi(2) + dy.powi(2)).sqrt()
}

fn grey(level: f32) -> Rgb {
    let v = (level.clamp(0.0, 1.0) * 255.0).round() as u8;
    (v, v, v)
}

fn shade((r, g, b): Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let s = |v: u8| (v as f32 * k).round() as u8;
    (s(r), s(g), s(b))
}

fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// A steady pseudo-random number in 0..1 for the given inputs.
fn hash(a: i32, b: i32, c: i32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9E37_79B1)
        ^ (b as u32).wrapping_mul(0x85EB_CA77)
        ^ (c as u32).wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 16_777_216.0
}

#[cfg(test)]
mod tests {
    use super::super::ART;
    use super::*;

    fn release(name: Option<&str>) -> Release {
        Release { version: "9.9.9".into(), name: name.map(Into::into) }
    }

    /// The screen at time `t` as lines of text.
    fn render(blast: &Blast, logo: &Logo, area: Rect, t: f32) -> (Vec<String>, Buffer) {
        let mut buf = Buffer::empty(area);
        blast.draw(&mut buf, logo, t);
        let lines = (0..area.height)
            .map(|y| (0..area.width).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string())
            .collect();
        (lines, buf)
    }

    /// When everything has landed and cooled, before the fade.
    const SETTLED: f32 = END - FADE - 0.05;

    #[test]
    fn the_news_lands_right_under_the_full_stop() {
        let logo = Logo::parse(ART);
        let area = Rect::new(0, 0, 110, 24);
        let at = logo.place(area, ROWS);
        let blast = Blast::with_logo(&logo, &release(Some("test-run")), area, at);
        let (lines, buf) = render(&blast, &logo, area, SETTLED);
        let news_row = at.1 as usize + logo.height as usize + 1;
        let first = &lines[news_row];
        let x = first.find("snag 9.9.9 \"test-run\" is out").expect(first);
        assert_eq!(lines[news_row + 1][x..].trim_end(), "run: snag update");
        // Centred under the full stop, which is gone.
        let (dot_middle, half) = (at.0 as f32 + centre(&logo).1, "snag 9.9.9 \"test-run\" is out".len() as f32 / 2.0);
        assert!((x as f32 + half - dot_middle).abs() <= 1.0, "news at {x}, full stop at {dot_middle}");
        for &(r, c) in &logo.dot {
            assert_eq!(buf[(at.0 + c as u16, at.1 + r as u16)].symbol(), " ", "full stop still there");
        }
        // The letters stay, back to white.
        assert_eq!(buf[(at.0 + 1, at.1 + 1)].fg, Color::Rgb(255, 255, 255));
        println!("{}", lines.join("\n"));
    }

    #[test]
    fn the_full_stop_glows_before_it_blows() {
        let logo = Logo::parse(ART);
        let area = Rect::new(0, 0, 110, 24);
        let at = logo.place(area, ROWS);
        let blast = Blast::with_logo(&logo, &release(None), area, at);
        let (_, buf) = render(&blast, &logo, area, AT - 0.05);
        let hot = logo.dot.iter().any(|&(r, c)| {
            [-1, 0, 1].iter().any(|dx| {
                matches!(buf[((at.0 + c as u16).saturating_add_signed(*dx), at.1 + r as u16)].fg,
                    Color::Rgb(255, g, b) if b < g)
            })
        });
        assert!(hot, "full stop isn't glowing");
        let (lines, _) = render(&blast, &logo, area, AT + 0.1);
        assert!(lines.join("").contains('▓'), "no fireball");
    }

    #[test]
    fn on_its_own_it_blows_up_in_the_middle() {
        let logo = Logo::parse(ART);
        let area = Rect::new(0, 0, 60, 14);
        let blast = Blast::alone(&logo, &release(None), area).unwrap();
        let (lines, _) = render(&blast, &logo, area, SETTLED);
        let row = lines.iter().position(|l| l.contains("snag 9.9.9 is out")).expect("no news");
        assert!(lines[row + 1].contains("run: snag update"));
        assert!(!lines.join("").contains('█'), "no logo once it's blown");
        let (before, _) = render(&blast, &logo, area, AT - 0.2);
        assert!(before.join("").contains('█'), "the full stop shows first");
        assert!(Blast::alone(&logo, &release(None), Rect::new(0, 0, 20, 6)).is_none(), "too small");
    }
}
