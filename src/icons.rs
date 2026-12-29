// SPDX-License-Identifier: GPL-3.0-or-later
//! Icons of the settings window: SVG files of the Lucide set (ISC licence, `assets/icons`),
//! embedded into the program and drawn as lines, so they are sharp at any scale and take the
//! colour of the theme. Only the part of SVG these files use is understood: strokes made of
//! `path`, `circle`, `rect`, `line`, `polyline` and `polygon`.

use std::sync::OnceLock;

use eframe::egui::{self, pos2, Color32, Pos2, Rect, Shape, Stroke};

macro_rules! icons {
    ($($name:ident = $file:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon { $($name,)* }

        const SOURCES: &[&str] = &[$(include_str!(concat!("../assets/icons/", $file, ".svg")),)*];
    };
}

icons! {
    Settings = "settings",
    Keyboard = "keyboard",
    Type = "type",
    SpellCheck = "spell-check",
    Command = "command",
    AppWindow = "app-window",
    Book = "book-open",
    Info = "info",
    Zap = "zap",
    Palette = "palette",
    Languages = "languages",
    Power = "power",
    Shield = "shield",
    Undo = "undo-2",
    Volume = "volume-2",
    Pencil = "pencil-line",
    Wand = "wand-sparkles",
    Gauge = "gauge",
    Swap = "arrow-left-right",
    ArrowRight = "arrow-right",
    Enter = "corner-down-left",
    Link = "link",
    Hand = "hand",
    Sliders = "sliders-horizontal",
    CaseSensitive = "case-sensitive",
    Space = "space",
    CapsLock = "arrow-big-up-dash",
    Learn = "graduation-cap",
    History = "history",
    Ban = "ban",
    Checks = "check-check",
    Lock = "lock",
    Rules = "list-checks",
    TextSelect = "text-select",
    Toggle = "toggle-right",
    Refresh = "refresh-cw",
    Folder = "folder-open",
    Package = "package",
    Reset = "rotate-ccw",
    Help = "circle-help",
    DoubleShift = "chevrons-up",
    Letter = "case-lower",
    Heart = "heart",
}

/// Side of the square the icons are drawn in.
const VIEW: f32 = 24.0;

/// A line of the icon: its points and whether it is closed.
struct Line {
    points: Vec<(f32, f32)>,
    closed: bool,
}

fn lines(icon: Icon) -> &'static [Line] {
    static PARSED: OnceLock<Vec<Vec<Line>>> = OnceLock::new();
    &PARSED.get_or_init(|| SOURCES.iter().map(|s| parse_svg(s)).collect())[icon as usize]
}

/// Draw `icon` into `rect` (a square).
pub fn paint(painter: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    let k = rect.width() / VIEW;
    let at = |&(x, y): &(f32, f32)| -> Pos2 { pos2(rect.left() + x * k, rect.top() + y * k) };
    let width = 2.0 * k;
    for line in lines(icon) {
        let points: Vec<Pos2> = line.points.iter().map(at).collect();
        let stroke = Stroke::new(width, color);
        if line.closed {
            painter.add(Shape::closed_line(points, stroke));
        } else {
            // round ends
            for p in [points[0], points[points.len() - 1]] {
                painter.circle_filled(p, width / 2.0, color);
            }
            painter.add(Shape::line(points, stroke));
        }
    }
}

/// An icon as a widget of `size` points.
pub fn show(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    paint(ui.painter(), icon, rect, color);
    r
}

fn parse_svg(svg: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for tag in svg.split('<').skip(1) {
        let Some(name) = tag.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next() else { continue };
        let num = |a: &str| attr(tag, a).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match name {
            "path" => path(attr(tag, "d").unwrap_or_default(), &mut out),
            "circle" => {
                let (cx, cy, r) = (num("cx"), num("cy"), num("r"));
                path(&format!("M{} {cy}a{r} {r} 0 1 0 {} 0a{r} {r} 0 1 0 {} 0z", cx - r, 2.0 * r, -2.0 * r), &mut out);
            }
            "rect" => {
                let (x, y, w, h) = (num("x"), num("y"), num("width"), num("height"));
                let r = num("rx").max(num("ry"));
                let d = format!(
                    "M{} {y}h{}a{r} {r} 0 0 1 {r} {r}v{}a{r} {r} 0 0 1 -{r} {r}h{}a{r} {r} 0 0 1 -{r} -{r}v{}a{r} {r} 0 0 1 {r} -{r}z",
                    x + r,
                    w - 2.0 * r,
                    h - 2.0 * r,
                    2.0 * r - w,
                    2.0 * r - h
                );
                path(&d, &mut out);
            }
            "line" => {
                path(&format!("M{} {}L{} {}", num("x1"), num("y1"), num("x2"), num("y2")), &mut out);
            }
            "polyline" | "polygon" => {
                let end = if name == "polygon" { "z" } else { "" };
                path(&format!("M{}{end}", attr(tag, "points").unwrap_or_default()), &mut out);
            }
            _ => {}
        }
    }
    out
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let start = tag.match_indices(name).find_map(|(i, _)| {
        let rest = tag[i + name.len()..].strip_prefix("=\"")?;
        tag[..i].ends_with(char::is_whitespace).then_some(rest)
    })?;
    start.split('"').next()
}

/// Numbers of SVG path data.
struct Data<'a>(&'a str);

impl Data<'_> {
    fn skip(&mut self) {
        self.0 = self.0.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }

    fn command(&mut self) -> Option<char> {
        self.skip();
        let c = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
        self.0 = &self.0[1..];
        Some(c)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let mut dot = false;
        let end = self
            .0
            .char_indices()
            .find(|&(i, c)| match c {
                '-' | '+' => i > 0,
                '.' => std::mem::replace(&mut dot, true),
                _ => !c.is_ascii_digit(),
            })
            .map_or(self.0.len(), |(i, _)| i);
        let v = self.0[..end].parse().ok()?;
        self.0 = &self.0[end..];
        Some(v)
    }

    /// The flags of an arc may stand without spaces: `a1 1 0 011 1`.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = self.0.chars().next().filter(|c| matches!(c, '0' | '1'))?;
        self.0 = &self.0[1..];
        Some(c == '1')
    }
}

/// Turn path data into lines; curves become short segments.
fn path(d: &str, out: &mut Vec<Line>) {
    let mut data = Data(d);
    let mut cur = (0.0f32, 0.0f32);
    let mut start = cur;
    // Second control point of the previous curve (for `S`).
    let mut control = None;
    let mut line: Vec<(f32, f32)> = Vec::new();
    let mut cmd = 'M';
    loop {
        match data.command() {
            Some(c) => cmd = c,
            None if data.0.is_empty() => break,
            None => {}
        }
        let relative = cmd.is_ascii_lowercase();
        let base = if relative { cur } else { (0.0, 0.0) };
        if line.is_empty() && !matches!(cmd, 'M' | 'm') {
            line.push(cur);
        }
        let point = |data: &mut Data| Some((base.0 + data.number()?, base.1 + data.number()?));
        let mut next_control = None;
        let ok = (|| {
            match cmd.to_ascii_uppercase() {
                'M' => {
                    let p = point(&mut data)?;
                    finish(&mut line, false, out);
                    line.push(p);
                    (cur, start) = (p, p);
                    // More points after a move are lines.
                    cmd = if relative { 'l' } else { 'L' };
                }
                'L' => {
                    cur = point(&mut data)?;
                    line.push(cur);
                }
                'H' => {
                    cur.0 = base.0 + data.number()?;
                    line.push(cur);
                }
                'V' => {
                    cur.1 = base.1 + data.number()?;
                    line.push(cur);
                }
                c @ ('C' | 'S') => {
                    let a = if c == 'C' {
                        point(&mut data)?
                    } else {
                        control.map_or(cur, |(x, y): (f32, f32)| (2.0 * cur.0 - x, 2.0 * cur.1 - y))
                    };
                    let (b, end) = (point(&mut data)?, point(&mut data)?);
                    const N: usize = 12;
                    for i in 1..=N {
                        let t = i as f32 / N as f32;
                        let u = 1.0 - t;
                        let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
                        line.push((
                            k[0] * cur.0 + k[1] * a.0 + k[2] * b.0 + k[3] * end.0,
                            k[0] * cur.1 + k[1] * a.1 + k[2] * b.1 + k[3] * end.1,
                        ));
                    }
                    next_control = Some(b);
                    cur = end;
                }
                'A' => {
                    let (rx, ry, _tilt) = (data.number()?, data.number()?, data.number()?);
                    let (large, sweep) = (data.flag()?, data.flag()?);
                    let end = point(&mut data)?;
                    arc(cur, end, rx.max(ry), large, sweep, &mut line);
                    cur = end;
                }
                'Z' => {
                    finish(&mut line, true, out);
                    cur = start;
                }
                _ => return None,
            }
            Some(())
        })();
        control = next_control;
        if ok.is_none() {
            debug_assert!(false, "unsupported path data: {cmd} in {d}");
            break;
        }
    }
    finish(&mut line, false, out);
}

fn finish(line: &mut Vec<(f32, f32)>, closed: bool, out: &mut Vec<Line>) {
    let mut points = std::mem::take(line);
    points.dedup_by(|a, b| (a.0 - b.0).hypot(a.1 - b.1) < 1e-3);
    if closed && points.len() > 1 {
        let (a, b) = (points[0], points[points.len() - 1]);
        if (a.0 - b.0).hypot(a.1 - b.1) < 1e-2 {
            points.pop();
        }
    }
    if points.len() > 1 {
        out.push(Line { closed: closed && points.len() > 2, points });
    }
}

/// A circular arc (Lucide has no tilted ellipses) from `a` to `b`.
fn arc(a: (f32, f32), b: (f32, f32), r: f32, large: bool, sweep: bool, line: &mut Vec<(f32, f32)>) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let half = dx.hypot(dy) / 2.0;
    if half < 1e-4 || r < 1e-4 {
        line.push(b);
        return;
    }
    let r = r.max(half);
    // The centre lies on the perpendicular through the middle of a-b.
    let h = (r * r - half * half).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = (a.0 + dx / 2.0 - dy / (2.0 * half) * h, a.1 + dy / 2.0 + dx / (2.0 * half) * h);
    let from = (a.1 - cy).atan2(a.0 - cx);
    let mut turn = (b.1 - cy).atan2(b.0 - cx) - from;
    if sweep && turn < 0.0 {
        turn += std::f32::consts::TAU;
    } else if !sweep && turn > 0.0 {
        turn -= std::f32::consts::TAU;
    }
    let n = (turn.abs() / 0.2).ceil().max(2.0) as usize;
    for i in 1..n {
        let t = from + turn * i as f32 / n as f32;
        line.push((cx + r * t.cos(), cy + r * t.sin()));
    }
    line.push(b);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_drawn_inside_its_square() {
        for (i, src) in SOURCES.iter().enumerate() {
            let lines = parse_svg(src);
            assert!(!lines.is_empty(), "icon {i}");
            for (x, y) in lines.iter().flat_map(|l| &l.points) {
                assert!((0.0..=VIEW).contains(x) && (0.0..=VIEW).contains(y), "icon {i}: {x} {y}");
            }
        }
    }

    #[test]
    fn path_data() {
        let points = |d: &str| {
            let mut out = Vec::new();
            path(d, &mut out);
            out.into_iter().map(|l| (l.points, l.closed)).collect::<Vec<_>>()
        };
        assert_eq!(points("m1 2 3 4H8v-1"), [(vec![(1.0, 2.0), (4.0, 6.0), (8.0, 6.0), (8.0, 5.0)], false)]);
        assert_eq!(points("M1 1h2v2zM5 5l.5.5").len(), 2);
        // half a circle over the top: sweep = clockwise on the screen
        let top = points("M0 5a5 5 0 0 1 10 0").remove(0).0;
        assert!(top.iter().any(|p| p.1 < 0.1) && top.iter().all(|p| p.1 <= 5.01), "{top:?}");
        // glued flags, and the long way round
        let long = points("M5 0a5 5 0 115 5").remove(0).0;
        assert_eq!(*long.last().unwrap(), (10.0, 5.0));
        assert!(long.iter().any(|p| p.0 < 5.0 || p.1 < 0.0), "{long:?}");
    }
}
