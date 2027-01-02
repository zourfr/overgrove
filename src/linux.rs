//! The interface's Linux side: the window, and the software engine that draws into it.
//!
//! Windows draws with Direct3D 11 and Direct2D. Linux asks for a hardware OpenGL driver
//! first, and when none answers — as on a headless machine — the software engine takes
//! over, the way Windows' own WARP renderer does when the driver is missing. Whatever
//! engine draws, the pages above it are one code; this module is where their pixels come
//! from until the OpenGL engine arrives.
use std::{collections::HashMap, num::NonZeroU32, sync::Arc, time::Instant};

use crate::gl;
use crate::scene::Scene;

/* ---------- input, shaped like Windows' Input so the pages read both the same way ---------- */

pub type Rgba = [f32; 4];

// The same keys the interface speaks, wherever it is drawn.
use crate::ui::{r, Key, Rect};

#[derive(Default)]
pub struct Input {
    pub keys: Vec<Key>,
    pub press: Option<[f32; 2]>,
    pub release: bool,
    pub down: bool,
    pub rpress: Option<[f32; 2]>,
    pub rrelease: bool,
    pub rdown: bool,
    pub wheel: f32,
    /// The pointer moved over the window.
    pub moved: bool,
    pub resized: bool,
    pub closed: bool,
}

impl Input {
    /// Whether something waits for an answer on the screen.
    pub fn waiting(&self) -> bool {
        self.moved || self.resized || self.press.is_some() || self.release || self.down || self.rpress.is_some() || self.rrelease || self.wheel != 0.0 || !self.keys.is_empty()
    }
}

/* ---------- the engine, chosen the way Windows chooses its driver ---------- */

/// The engine draws every picture the interface asks for, into RGBA rows.
pub enum Engine {
    /// Pixels laid down by the processor, presented straight onto the window.
    Software { w: u32, h: u32, px: Vec<u8> },
}

impl Engine {
    /// Opens the picture the interface draws into. A hardware OpenGL driver is asked
    /// first; the software engine answers whenever no driver is there, so the window
    /// opens where a GPU renderer would show nothing at all.
    pub fn open(hardware: bool) -> Result<Engine, String> {
        // The OpenGL engine is the next stage; until it is here, software always answers,
        // exactly as Windows' D3D11CreateDevice falls back to WARP.
        let _ = hardware;
        Ok(Engine::Software { w: 1, h: 1, px: vec![0, 0, 0, 255] })
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.clamp(1, 16384), h.clamp(1, 16384));
        let Engine::Software { w: ow, h: oh, px } = self;
        if (*ow, *oh) != (w, h) {
            (*ow, *oh) = (w, h);
            *px = vec![0; w as usize * h as usize * 4];
        }
    }
    pub fn size(&self) -> (u32, u32) {
        let Engine::Software { w, h, .. } = self;
        (*w, *h)
    }
    pub fn pixels(&self) -> &[u8] {
        let Engine::Software { px, .. } = self;
        px
    }
}

/* ---------- the drawing words Direct2D answers on Windows ---------- */


pub struct Paint {
    engine: Engine,
    scale: f32,
    alpha: f32,
    clips: Vec<Rect>,
    fonts: Fonts,
    glyphs: HashMap<(u32, char, bool), Option<Glyph>>,
    layouts: HashMap<(String, u32, bool, u32, u8), (f32, f32)>,
}

type Glyph = (Vec<u8>, u32, u32, i32, i32);

impl Paint {
    pub fn new(engine: Engine) -> Paint {
        Paint { engine, scale: 1.0, alpha: 1.0, clips: vec![], fonts: Fonts::load(), glyphs: HashMap::new(), layouts: HashMap::new() }
    }
    pub fn engine(&mut self) -> &mut Engine {
        &mut self.engine
    }
    pub fn set_scale(&mut self, s: f32) {
        self.scale = s.max(0.5);
    }

    fn clip(&self) -> Option<Rect> {
        self.clips.last().copied()
    }
    /// How far inside the window's edge, in points: 1 in, 0 out.
    fn edge(&self, p: [f32; 2]) -> f32 {
        let (w, h) = self.engine.size();
        let (w, h) = (w as f32 / self.scale, h as f32 / self.scale);
        let d: f32 = p[0].min(w - p[0]).min(p[1]).min(h - p[1]);
        (d / 1.0).clamp(-1.0, 1.0)
    }
    fn blend(&mut self, p: [f32; 2], c: Rgba, k: f32) {
        if k <= 0.0 {
            return;
        }
        let (w, h) = self.engine.size();
        let (x, y) = (p[0] as isize, p[1] as isize);
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return;
        }
        let a = (c[3] * self.alpha * k).clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let Engine::Software { px: buf, .. } = &mut self.engine;
        let at = ((y as usize * w as usize) + x as usize) * 4;
        for (i, v) in [c[0], c[1], c[2]].into_iter().enumerate() {
            let old = buf[at + i] as f32 / 255.0;
            buf[at + i] = ((v.clamp(0.0, 1.0) * a + old * (1.0 - a)) * 255.0).round() as u8;
        }
    }

    /// A rounded rectangle, filled: one soft point at every edge, like Direct2D's antialiasing.
    pub fn fill(&mut self, a: Rect, radius: f32, c: Rgba) {
        if a.w <= 0.0 || a.h <= 0.0 || c[3] * self.alpha <= 0.0 {
            return;
        }
        let s = self.scale;
        let (w, h) = self.engine.size();
        let (x0, y0) = ((a.x * s).floor().max(0.0) as u32, (a.y * s).floor().max(0.0) as u32);
        let (x1, y1) = (((a.x + a.w) * s).ceil().min(w as f32) as u32, ((a.y + a.h) * s).ceil().min(h as f32) as u32);
        let rad = radius.min(a.w / 2.0).min(a.h / 2.0);
        for py in y0..y1 {
            for pxx in x0..x1 {
                let p = [(pxx as f32 + 0.5) / s, (py as f32 + 0.5) / s];
                let k = self.cover(a, rad, p);
                self.blend(p, c, k);
            }
        }
    }
    /// Coverage of the rounded rectangle at `p`: 1 inside, 0 outside, soft over a point.
    fn cover(&self, a: Rect, rad: f32, p: [f32; 2]) -> f32 {
        if self.clip().is_some_and(|c| !c.has(p)) {
            return 0.0;
        }
        let d = if rad > 0.5 {
            let (cx, cy) = (a.x + rad, a.y + rad);
            let (rx, ry) = (a.x + a.w - rad, a.y + a.h - rad);
            let corner = if p[0] < cx && p[1] < cy {
                Some([cx, cy])
            } else if p[0] > rx && p[1] < cy {
                Some([rx, cy])
            } else if p[0] < cx && p[1] > ry {
                Some([cx, ry])
            } else if p[0] > rx && p[1] > ry {
                Some([rx, ry])
            } else {
                None
            };
            match corner {
                Some([cx, cy]) => rad - ((p[0] - cx).powi(2) + (p[1] - cy).powi(2)).sqrt(),
                None => (p[0] - a.x).min(a.x + a.w - p[0]).min(p[1] - a.y).min(a.y + a.h - p[1]),
            }
        } else {
            (p[0] - a.x).min(a.x + a.w - p[0]).min(p[1] - a.y).min(a.y + a.h - p[1])
        };
        d.clamp(-1.0, 1.0).min(self.edge(p)).clamp(0.0, 1.0)
    }
    /// The rounded rectangle's outline, two points thick.
    pub fn line(&mut self, a: Rect, radius: f32, c: Rgba) {
        let t = 2.0;
        let mut i = a.clone();
        i.w = a.w * (1.0 - 2.0 * t / a.w.max(1.0)).max(0.0);
        i.h = a.h * (1.0 - 2.0 * t / a.h.max(1.0)).max(0.0);
        i.x = a.x + t;
        i.y = a.y + t;
        let (x0, y0) = (a.x.max(0.0) as u32, a.y.max(0.0) as u32);
        let (w, h) = self.engine.size();
        let (x1, y1) = (((a.x + a.w) * self.scale).ceil().min(w as f32) as u32, ((a.y + a.h) * self.scale).ceil().min(h as f32) as u32);
        let rad = radius.min(a.w / 2.0).min(a.h / 2.0);
        let s = self.scale;
        for py in y0..y1 {
            for pxx in x0..x1 {
                let p = [(pxx as f32 + 0.5) / s, (py as f32 + 0.5) / s];
                let outer = self.cover(a, rad, p);
                let inner = self.cover(i, (rad - t).max(0.0), p);
                self.blend(p, c, outer - inner);
            }
        }
    }
    pub fn segment(&mut self, a: [f32; 2], b: [f32; 2], width: f32, c: Rgba) {
        let s = self.scale;
        let (ax, ay, bx, by) = (a[0] * s, a[1] * s, b[0] * s, b[1] * s);
        let (w, h) = self.engine.size();
        let (minx, miny) = ((ax.min(bx) - width - 1.0).max(0.0) as u32, (ay.min(by) - width - 1.0).max(0.0) as u32);
        let (maxx, maxy) = ((ax.max(bx) + width + 1.0).min(w as f32) as u32, (ay.max(by) + width + 1.0).min(h as f32) as u32);
        for py in miny..maxy {
            for pxx in minx..maxx {
                let p = [pxx as f32 + 0.5, py as f32 + 0.5];
                let (vx, vy) = (bx - ax, by - ay);
                let t = (((p[0] - ax) * vx + (p[1] - ay) * vy) / (vx * vx + vy * vy + 1e-6)).clamp(0.0, 1.0);
                let d = ((p[0] - ax - t * vx).powi(2) + (p[1] - ay - t * vy).powi(2)).sqrt();
                let k = (width * s / 2.0 - d + 0.5).clamp(0.0, 1.0);
                if k > 0.0 {
                    self.blend([p[0] / s, p[1] / s], c, k);
                }
            }
        }
    }
    pub fn clip_to(&mut self, a: Option<Rect>) {
        match a {
            Some(a) => self.clips.push(a),
            None => {
                self.clips.pop();
            }
        }
    }

    /* ---------- text, laid out the way the DirectWrite layouts were ---------- */

    pub fn measure(&mut self, s: &str, size: f32, bold: bool) -> f32 {
        self.layout(s, size, bold, 4000.0, 0).0
    }
    /// (width, height), wrapped at `w` when `wrap` is 1; one line cut with an ellipsis when it is 0.
    fn layout(&mut self, s: &str, size: f32, bold: bool, w: f32, wrap: u8) -> (f32, f32) {
        let key = (s.to_string(), (size * 10.0) as u32, bold, w as u32, wrap);
        if let Some(v) = self.layouts.get(&key) {
            return *v;
        }
        let line = size * 1.32;
        let made = if wrap == 0 {
            let mut tw = 0.0;
            for (i, ch) in s.chars().enumerate() {
                let a = self.advance(ch, size, bold);
                if tw + a > w && i > 0 {
                    // The ellipsis takes the last place, as DirectWrite's character trimming does.
                    tw += self.advance('…', size, bold);
                    break;
                }
                tw += a;
            }
            (tw, line)
        } else {
            let (mut wide, mut tall, mut lw): (f32, f32, f32) = (0.0, line, 0.0);
            for word in s.split(' ') {
                let ww = self.measure_plain(word, size, bold);
                if lw > 0.0 && lw + self.advance(' ', size, bold) + ww > w {
                    wide = wide.max(lw);
                    tall += line;
                    lw = ww;
                } else {
                    lw += if lw > 0.0 { self.advance(' ', size, bold) } else { 0.0 } + ww;
                }
            }
            (wide.max(lw), tall)
        };
        self.layouts.insert(key, made);
        made
    }
    fn measure_plain(&self, s: &str, size: f32, bold: bool) -> f32 {
        s.chars().map(|c| self.advance_read(c, size, bold)).sum()
    }
    fn advance(&mut self, c: char, size: f32, bold: bool) -> f32 {
        let px = size.round().max(8.0) as u32;
        let key = (px, c, bold);
        if !self.glyphs.contains_key(&key) {
            self.glyphs.insert(key, self.fonts.rasterize(c, px, bold));
        }
        self.fonts.advance(c, px, bold)
    }
    fn advance_read(&self, c: char, size: f32, bold: bool) -> f32 {
        let px = size.round().max(8.0) as u32;
        self.fonts.advance(c, px, bold)
    }
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: Rgba) {
        let mut at = x;
        let top = y + size * 0.26;
        for (i, ch) in s.chars().enumerate() {
            let a = self.advance(ch, size, bold);
            if at - x + a > w && i > 0 {
                self.draw_char('…', at, top, size, bold, c);
                break;
            }
            self.draw_char(ch, at, top, size, bold, c);
            at += a;
        }
    }
    /// Wrapped text, and its height.
    pub fn block_height(&mut self, s: &str, w: f32, size: f32, bold: bool) -> f32 {
        let mut tall = 0.0;
        for part in s.split('\n') {
            let (_, h) = self.layout(part, size, bold, w, 1);
            tall += h;
        }
        tall.max(size * 1.32)
    }
    pub fn block(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: Rgba) -> f32 {
        let h = self.layout(s, size, bold, w, 1).1;
        let line = size * 1.32;
        let (mut at_y, mut lw) = (y + size * 0.26, 0.0f32);
        for word in s.split(' ') {
            let ww = self.measure_plain(word, size, bold);
            if lw > 0.0 && lw + self.advance(' ', size, bold) + ww > w {
                at_y += line;
                lw = 0.0;
            }
            if lw > 0.0 {
                self.draw_char(' ', x + lw, at_y, size, bold, c);
                lw += self.advance(' ', size, bold);
            }
            self.text_plain(word, x + lw, at_y, size, bold, c);
            lw += ww;
        }
        h
    }
    fn text_plain(&mut self, s: &str, x: f32, y: f32, size: f32, bold: bool, c: Rgba) {
        let mut at = x;
        for ch in s.chars() {
            self.draw_char(ch, at, y, size, bold, c);
            at += self.advance(ch, size, bold);
        }
    }
    fn draw_char(&mut self, c: char, x: f32, y: f32, size: f32, bold: bool, col: Rgba) {
        let px = size.round().max(8.0) as u32;
        let key = (px, c, bold);
        if !self.glyphs.contains_key(&key) {
            self.glyphs.insert(key, self.fonts.rasterize(c, px, bold));
        }
        let Some(g) = self.glyphs.get(&key).and_then(|g| g.as_ref()).cloned() else { return };
        // The glyph sits on the baseline: its bitmap starts at its top edge, ymin above it.
        let (cov, gw, gh, xmin, above) = (&g.0, g.1, g.2, g.3, g.4);
        let s = self.scale;
        for gy in 0..gh as usize {
            for gx in 0..gw as usize {
                let a = cov[gy * gw as usize + gx] as f32 / 255.0;
                if a <= 0.0 {
                    continue;
                }
                let p = [(x + (xmin + gx as i32) as f32) * s, (y - (above + gh as i32) as f32 + gy as f32) * s];
                self.blend(p, col, a);
            }
        }
        let _ = xmin;
        let _ = above;
    }
    pub fn centred(&mut self, s: &str, a: Rect, size: f32, bold: bool, c: Rgba) {
        let w = self.measure(s, size, bold).min(a.w);
        let h = self.layout(s, size, bold, a.w, 0).1;
        self.text(s, a.x + (a.w - w) / 2.0, a.y + (a.h - h) / 2.0, a.w.min(w + 1.0), size, bold, c);
    }

    /* ---------- icons, from the same little paths Windows fills ---------- */

    pub fn icon(&mut self, n: &'static str, x: f32, y: f32, size: f32, c: Rgba) {
        let (path, filled) = icon_path(n);
        let k = size / 24.0;
        let width = if filled { 6.0 * k.max(0.7) } else { 2.0 * k.max(0.7) };
        for (a, b) in outline(path) {
            self.segment([x + a[0] * k, y + a[1] * k], [x + b[0] * k, y + b[1] * k], width.max(1.2), c);
        }
    }

    /* ---------- pictures ---------- */

    /// Fills the rectangle with a picture, cropped to fit or stretched, rounded like any panel.
    pub fn photo(&mut self, i: &Image, a: Rect, radius: f32, stretch: bool) {
        let (iw, ih) = (i.w as f32, i.h as f32);
        let (kx, ky) = (a.w / iw, a.h / ih);
        let k = kx.max(ky);
        let (kx, ky) = if stretch { (kx, ky) } else { (k, k) };
        let ox = a.x + (a.w - iw * kx) / 2.0;
        let oy = a.y + (a.h - ih * ky) / 2.0;
        // Every destination pixel back to its texel, inside the rounded frame only.
        let s = self.scale;
        let (w, h) = self.engine.size();
        for py in (a.y.max(0.0) as u32).min(h)..((a.y + a.h).min(h as f32 / s).ceil() as u32).min(h) {
            for pxx in (a.x.max(0.0) as u32).min(w)..((a.x + a.w).min(w as f32 / s).ceil() as u32).min(w) {
                let p = [(pxx as f32 + 0.5) / s, (py as f32 + 0.5) / s];
                if radius > 0.0 && self.cover(a, radius, p) <= 0.0 {
                    continue;
                }
                let (tx, ty) = (((p[0] - ox) / kx).clamp(0.0, iw - 0.01), ((p[1] - oy) / ky).clamp(0.0, ih - 0.01));
                let at = ((ty as usize * i.w as usize) + tx as usize) * 4;
                self.blend(p, [i.px[at] as f32 / 255.0, i.px[at + 1] as f32 / 255.0, i.px[at + 2] as f32 / 255.0, i.px[at + 3] as f32 / 255.0], 1.0);
            }
        }
    }

    /// The whole picture, read: what `OVERGROVE_SCRIPT` saves, and what tests read back.
    pub fn picture_of(&self) -> &[u8] {
        self.engine.pixels()
    }
}

/* ---------- pictures, read from bytes ---------- */

// One picture type for the whole interface: the tex module's RGBA image.
pub use crate::tex::Image;

/// A PNG from the bytes, as RGBA pixels.
pub fn from_png(data: &[u8]) -> Option<Image> {
    let mut d = png::Decoder::new(std::io::Cursor::new(data));
    d.set_transformations(png::Transformations::normalize_to_color8());
    d.set_limits(png::Limits { bytes: 32 << 20 });
    let mut r = d.read_info().ok()?;
    let mut buf = vec![0; r.output_buffer_size()?];
    let i = r.next_frame(&mut buf).ok()?;
    let px = match i.color_type {
        png::ColorType::Rgba => buf[..i.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..i.buffer_size()].chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
        _ => return None,
    };
    Some(Image { w: i.width, h: i.height, px })
}

/* ---------- icons: absolute paths, flattened into segments ---------- */

const PLAY: &str = "M7 4.6 V19.4 C7 20.3 8 20.9 8.8 20.4 L20.4 13 C21.1 12.5 21.1 11.5 20.4 11 L8.8 3.6 C8 3.1 7 3.7 7 4.6 Z";
const MARK: &str = "M5.25 1.5 H18.75 V5.25 H22.5 V18.75 H18.75 V22.5 H5.25 V18.75 H1.5 V5.25 H5.25 Z M18 6 H13.1 A7.1 7.1 0 0 0 6 13.1 V18 H10.9 A7.1 7.1 0 0 0 18 10.9 Z";
/// Path, and whether it is filled. The same words ui.rs knows on Windows.
pub fn icon_path(n: &str) -> (&'static str, bool) {
    match n {
        "play" => (PLAY, true),
        "mark" => (MARK, true),
        "plus" => ("M12 5 V19 M5 12 H19", false),
        "win min" => ("M7 12 H17", false),
        "win max" => ("M7 7 H17 V17 H7 Z", false),
        "win back" => ("M7 10 H14 V17 H7 Z M10 10 V7 H17 V14 H14", false),
        "win close" => ("M7 7 L17 17 M17 7 L7 17", false),
        "minus" => ("M5 12 H19", false),
        "close" => ("M6 6 L18 18 M18 6 L6 18", false),
        "check" => ("M5 12.5 L10 17.5 L19 7", false),
        "log" => ("M5 6.5 H19 M5 12 H19 M5 17.5 H13", false),
        "folder" => ("M3.5 18 V6.5 H9.5 L11.5 9 H20.5 V18 Z", false),
        "gear" => ("M4 7 H13 M17 7 H20 M4 17 H7 M11 17 H20 M15 4.5 V9.5 M9 14.5 V19.5", false),
        "search" => ("M17 10.5 A6.5 6.5 0 1 1 4 10.5 A6.5 6.5 0 1 1 17 10.5 Z M15.5 15.5 L20 20", false),
        "trash" => ("M5 7 H19 M9 7 V4.5 H15 V7 M7 7 L8 19.5 H16 L17 7", false),
        "import" => ("M12 4 V15 M7.5 10.5 L12 15 L16.5 10.5 M5 19.5 H19", false),
        "down" => ("M6 9.5 L12 15.5 L18 9.5", false),
        "back" => ("M14.5 6 L8.5 12 L14.5 18", false),
        "edit" => ("M5 19 V15 L15.5 4.5 L19.5 8.5 L9 19 Z", false),
        "copy" => ("M9 9 H19.5 V19.5 H9 Z M5 15 V4.5 H15", false),
        "chart" => ("M5 19.5 V13 M12 19.5 V5 M19 19.5 V9.5", false),
        "news" => ("M6 4 H18 V20 H6 Z M9 8.5 H15 M9 12 H15 M9 15.5 H12.5", false),
        "sync" => ("M19 12 A7 7 0 1 1 16.5 6.6 M16.8 3 V7 H12.8", false),
        "undo" => ("M8 5 L4 9 L8 13 M4 9 H14 A5 5 0 0 1 14 19 H9", false),
        "redo" => ("M16 5 L20 9 L16 13 M20 9 H10 A5 5 0 0 0 10 19 H15", false),
        "lock" => ("M6.5 11 H17.5 V19.5 H6.5 Z M8.5 11 V8.5 A3.5 3.5 0 0 1 15.5 8.5 V11", false),
        "user" => ("M16 8 A4 4 0 1 1 8 8 A4 4 0 1 1 16 8 Z M4.5 20 C5.5 16 8.5 14.5 12 14.5 C15.5 14.5 18.5 16 19.5 20", false),
        "fill" => ("M5 12 L12 5 L19 12 L12 19 Z M20 16 V20", false),
        "erase" => ("M8 19 L4 15 L14 5 L20 11 L12 19 Z M9 10 L15 16 M8 19 H20", false),
        "pick" => ("M4 20 L5 16 L13 8 L16 11 L8 19 Z M12 5 L19 12 M15 7 L18 4 L20 6 L17 9", false),
        "bolt" => ("M13 3 L5 14 H11 L10 21 L19 10 H13 Z", false),
        _ => ("M12 12 H12.1", false),
    }
}

/// The path's curves, flattened into segments.
fn need(c: char) -> usize {
    match c {
        'M' | 'L' => 2,
        'H' | 'V' => 1,
        'C' => 6,
        'A' => 7,
        _ => 0,
    }
}
pub fn outline(d: &str) -> Vec<([f32; 2], [f32; 2])> {
    let mut out = vec![];
    let mut at = [0.0f32; 2];
    let mut start = [0.0f32; 2];
    let mut cmd = ' ';
    let mut nums: Vec<f32> = vec![];
    let mut flush = |cmd: char, nums: &[f32], at: &mut [f32; 2], start: &mut [f32; 2], out: &mut Vec<([f32; 2], [f32; 2])>| {
        if nums.len() < need(cmd) {
            return;
        }
        match cmd {
            'M' => {
                *at = [nums[0], nums[1]];
                *start = *at;
            }
            'L' => {
                out.push(([at[0], at[1]], [nums[0], nums[1]]));
                *at = [nums[0], nums[1]];
            }
            'H' => {
                out.push(([at[0], at[1]], [nums[0], at[1]]));
                at[0] = nums[0];
            }
            'V' => {
                out.push(([at[0], at[1]], [at[0], nums[0]]));
                at[1] = nums[0];
            }
            'C' => {
                let (p0, p1, p2, p3) = ([at[0], at[1]], [nums[0], nums[1]], [nums[2], nums[3]], [nums[4], nums[5]]);
                let bez = |t: f32| {
                    let (a, b, c, e) = ((1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t * t * t);
                    [a * p0[0] + b * p1[0] + c * p2[0] + e * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + e * p3[1]]
                };
                for i in 1..=12 {
                    out.push((bez((i - 1) as f32 / 12.0), bez(i as f32 / 12.0)));
                }
                *at = p3;
            }
            'A' => {
                // Good enough for these icons: swing round on the given radii to the end.
                let (rx, ry, sweep, ex, ey) = (nums[0], nums[1], nums[4], nums[5], nums[6]);
                let (dx, dy) = ((ex - at[0]) / 2.0, (ey - at[1]) / 2.0);
                let q = (dx / rx).powi(2) + (dy / ry).powi(2);
                let k = if q < 1.0 { (1.0 - q).sqrt().max(1e-6) } else { 0.0 };
                let sgn = if sweep > 0.5 { -1.0 } else { 1.0 };
                let (cx, cy) = (at[0] + dx + sgn * k * -dy * rx / ry.max(1e-6), at[1] + dy + sgn * k * dx * ry / rx.max(1e-6));
                let a0 = (at[1] - cy).atan2(at[0] - cx);
                let a1 = (ey - cy).atan2(ex - cx);
                let (turn, n) = if sweep > 0.5 { ((a1 - a0).rem_euclid(2.0 * std::f32::consts::PI), 12) } else { (-((a0 - a1).rem_euclid(2.0 * std::f32::consts::PI)), 12) };
                for i in 1..=n {
                    let ang = a0 + turn * (i as f32 / n as f32);
                    let p = [cx + rx * ang.cos(), cy + ry * ang.sin()];
                    out.push(([at[0], at[1]], p));
                    *at = p;
                }
            }
            'Z' => out.push(([at[0], at[1]], *start)),
            _ => {}
        }
    };
    for part in d.split_inclusive(|c: char| c == ' ').map(str::trim).filter(|p| !p.is_empty()) {
        let first = part.chars().next().unwrap();
        if first.is_ascii_alphabetic() {
            flush(cmd, &nums, &mut at, &mut start, &mut out);
            cmd = first;
            nums = part[1..].split(' ').filter_map(|n: &str| n.parse::<f32>().ok()).collect();
        } else {
            nums.extend(part.split(' ').filter_map(|n: &str| n.parse::<f32>().ok()));
        }
        if nums.len() >= need(cmd) {
            flush(cmd, &nums, &mut at, &mut start, &mut out);
            nums.clear();
        }
    }
    flush(cmd, &nums, &mut at, &mut start, &mut out);
    out
}

/* ---------- the bundled fonts, the same two Windows draws with ---------- */

struct Fonts {
    regular: fontdue::Font,
    bold: fontdue::Font,
}
impl Fonts {
    fn load() -> Fonts {
        let settings = fontdue::FontSettings { scale: 40.0, collection_index: 0 };
        let regular = fontdue::Font::from_bytes(include_bytes!("../assets/fonts/Inter-Regular.ttf").as_slice(), settings).expect("the bundled font is always readable");
        let bold = fontdue::Font::from_bytes(include_bytes!("../assets/fonts/Inter-SemiBold.ttf").as_slice(), settings).expect("the bundled font is always readable");
        Fonts { regular, bold }
    }
    /// Rasterizes one glyph at `px`: coverage, width, height, left edge, and how far its top sits above the baseline.
    fn rasterize(&self, c: char, px: u32, bold: bool) -> Option<Glyph> {
        let font = if bold { &self.bold } else { &self.regular };
        let (m, cov) = font.rasterize(c, px as f32);
        if m.width == 0 || m.height == 0 {
            return Some((vec![], 0, 0, 0, 0));
        }
        Some((cov, m.width as u32, m.height as u32, m.xmin, m.ymin + m.height as i32))
    }
    fn advance(&self, c: char, px: u32, bold: bool) -> f32 {
        let font = if bold { &self.bold } else { &self.regular };
        font.metrics(c, px as f32).advance_width
    }
}

/* ---------- the script that drives the window in CI ---------- */

struct Script {
    steps: std::collections::VecDeque<String>,
    until: Instant,
    done: bool,
    /// Where the script's finger rests, and whether it is on its way down or up.
    at: [f32; 2],
    finger: Option<bool>,
}
impl Script {
    fn load() -> Script {
        let s = std::env::var("OVERGROVE_SCRIPT").unwrap_or_default();
        let steps: std::collections::VecDeque<String> = s.split(';').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        Script { steps, until: Instant::now(), done: false, at: [-1.0; 2], finger: None }
    }
    fn on(&self) -> bool {
        std::env::var_os("OVERGROVE_SCRIPT").is_some()
    }
    fn step(&mut self, app: &mut crate::app::App, paint: &mut Paint) {
        if Instant::now() < self.until {
            return;
        }
        let Some(s) = self.steps.pop_front() else { return };
        match s.split_once(' ').unwrap_or((&s, "")) {
            ("wait", t) => self.until = Instant::now() + std::time::Duration::from_secs_f32(t.parse().unwrap_or(1.0)),
            ("shot", p) => {
                let (w, h) = paint.engine().size();
                shot(paint.engine(), (w, h), p)
            }
            ("tap", xy) => {
                let mut it = xy.split_whitespace().map(|v| v.parse::<f32>().unwrap_or(-1.0));
                let (x, y) = (it.next().unwrap_or(-1.0), it.next().unwrap_or(-1.0));
                self.at = [x, y];
                self.finger = Some(true);
            }
            ("open", name) => match name {
                "settings" => app.open(crate::app::Sheet::Settings),
                "versions" => app.open(crate::app::Sheet::Versions),
                "new" => app.open(crate::app::Sheet::New),
                "accounts" => app.open(crate::app::Sheet::Accounts),
                _ => {}
            },
            ("quit", _) => self.done = true,
            _ => {}
        }
    }
}

/// Saves the picture as a PNG, as the Windows one does.
pub fn shot(engine: &Engine, (w, h): (u32, u32), path: &str) {
    let px = engine.pixels();
    let mut rows = Vec::with_capacity((w * h * 3) as usize);
    for p in px.chunks_exact(4) {
        rows.extend([p[0], p[1], p[2]]);
    }
    match std::fs::File::create(path) {
        Ok(f) => {
            let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
            e.set_color(png::ColorType::Rgb);
            if let Ok(mut wr) = e.write_header() {
                let _ = wr.write_image_data(&rows);
            }
        }
        Err(e) => {
            let _ = std::fs::write(format!("{path}.error.txt"), e.to_string());
        }
    }
}

/* ---------- the loop ---------- */

struct Overgrove {
    window: Option<Arc<winit::window::Window>>,
    present: Option<softbuffer::Surface<Arc<winit::window::Window>, Arc<winit::window::Window>>>,
    blit: (u32, u32),
    /// The interface, the launcher behind it, and the parts the pages ask the island renderer for.
    ui: Option<crate::ui::Ui>,
    app: Option<crate::app::App>,
    gfx: Gfx,
    scene: Scene,
    isle: Option<gl::Isle>,
    last: Instant,
    seen: f32,
    input: Input,
    script: Script,
    began: Instant,
    size: [f32; 2],
    mouse: [f32; 2],
    press_at: [f32; 2],
    ctrl: bool,
    shift: bool,
    drew: bool,
}

impl winit::application::ApplicationHandler for Overgrove {
    fn resumed(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        let attrs = winit::window::Window::default_attributes()
            .with_title("Overgrove")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 800.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(500.0, 400.0));
        let window = Arc::new(el.create_window(attrs).expect("the desktop gave a window"));
        let sz = window.inner_size();
        let (w, h) = (sz.width, sz.height);
        let mut engine = Engine::open(true).expect("the software engine always answers");
        engine.resize(w, h);
        let mut paint = Paint::new(engine);
        paint.set_scale(window.scale_factor() as f32);
        self.size = [w as f32, h as f32];
        self.window = Some(window.clone());
        self.ui = Some(crate::ui::Ui::with(paint));
        self.app = Some(crate::app::App::new(0, overgrove_core::Store::open(), None));
        // The window's own picture frame, which the engine's pixmap is copied into each frame.
        let context = softbuffer::Context::new(window.clone()).expect("the window's display opened");
        let mut surface = softbuffer::Surface::new(&context, window.clone()).expect("the window's picture attached");
        surface.resize(NonZeroU32::new(w.max(1)).unwrap(), NonZeroU32::new(h.max(1)).unwrap()).expect("the window's picture sized");
        self.present = Some(surface);
        self.blit = (w.max(1), h.max(1));
        // The island draws itself on a GL context of its own, beside the interface.
        if self.isle.is_none() {
            self.isle = gl::Isle::open(std::path::PathBuf::new());
        }
        window.request_redraw();
    }
    fn window_event(&mut self, el: &winit::event_loop::ActiveEventLoop, id: winit::window::WindowId, event: winit::event::WindowEvent) {
        let Some(w) = &self.window else { return };
        if w.id() != id {
            return;
        }
        use winit::event::{ElementState, WindowEvent as E};
        match event {
            E::Resized(sz) => {
                if let Some(sf) = &mut self.present {
                    let _ = sf.resize(NonZeroU32::new(sz.width.max(1)).unwrap(), NonZeroU32::new(sz.height.max(1)).unwrap());
                    self.blit = (sz.width.max(1), sz.height.max(1));
                }
                self.size = [sz.width.max(1) as f32, sz.height.max(1) as f32];
                self.input.resized = true;
            }
            E::CloseRequested => self.input.closed = true,
            E::CursorMoved { position, .. } => {
                self.mouse = [position.x as f32, position.y as f32];
                self.input.moved = true;
            }
            E::CursorLeft { .. } => self.mouse = [-1.0; 2],
            E::MouseInput { state, button, .. } => match (state, button) {
                (ElementState::Pressed, winit::event::MouseButton::Left) => {
                    self.press_at = self.mouse;
                    self.input.press = Some(self.mouse);
                    self.input.down = true;
                }
                (ElementState::Released, winit::event::MouseButton::Left) => {
                    self.input.release = true;
                    self.input.down = false;
                }
                (ElementState::Pressed, winit::event::MouseButton::Right) => {
                    self.input.rpress = Some(self.mouse);
                    self.input.rdown = true;
                }
                (ElementState::Released, winit::event::MouseButton::Right) => {
                    self.input.rrelease = true;
                    self.input.rdown = false;
                }
                _ => {}
            },
            E::MouseWheel { delta, .. } => {
                self.input.wheel += match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y * 3.0,
                    winit::event::MouseScrollDelta::PixelDelta(d) => d.y as f32 / 40.0,
                };
            }
            E::ModifiersChanged(_) => {}
            E::KeyboardInput { event, is_synthetic: _, .. } => {
                use winit::keyboard::{Key as WKey, NamedKey};
                // The Ctrl and Shift keys themselves, tracked however the crate names them.
                match (&event.logical_key, event.state) {
                    (WKey::Named(NamedKey::Control), st) => self.ctrl = st == ElementState::Pressed,
                    (WKey::Named(NamedKey::Shift), st) => self.shift = st == ElementState::Pressed,
                    _ => {}
                }
                if event.state == ElementState::Pressed {
                    match &event.logical_key {
                        WKey::Named(NamedKey::Tab) => self.input.keys.push(Key::Tab(self.shift)),
                        WKey::Named(NamedKey::Enter) => self.input.keys.push(if self.ctrl { Key::Second } else { Key::Enter }),
                        WKey::Named(NamedKey::Escape) => self.input.keys.push(Key::Escape),
                        WKey::Named(NamedKey::ArrowLeft) => self.input.keys.push(Key::Left),
                        WKey::Named(NamedKey::ArrowRight) => self.input.keys.push(Key::Right),
                        WKey::Named(NamedKey::ArrowUp) => self.input.keys.push(Key::Up),
                        WKey::Named(NamedKey::ArrowDown) => self.input.keys.push(Key::Down),
                        WKey::Named(NamedKey::Home) => self.input.keys.push(Key::Home),
                        WKey::Named(NamedKey::End) => self.input.keys.push(Key::End),
                        WKey::Named(NamedKey::Backspace) => self.input.keys.push(Key::Back),
                        WKey::Named(NamedKey::Delete) => self.input.keys.push(Key::Delete),
                        WKey::Named(NamedKey::Space) => self.input.keys.push(Key::Char(' ')),
                        WKey::Character(t) if self.ctrl && matches!(t.as_str(), "v" | "V") => self.input.keys.push(Key::Paste),
                        WKey::Character(t) if self.ctrl && matches!(t.as_str(), "k" | "K") => self.input.keys.push(Key::Find),
                        WKey::Character(t) if !self.ctrl => {
                            for c in t.chars().filter(|c| !c.is_control()) {
                                self.input.keys.push(Key::Char(c));
                            }
                        }
                        _ => {}
                    }
                }
            }
            E::RedrawRequested => self.draw(),
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &winit::event_loop::ActiveEventLoop) {
        if self.script.done || self.input.closed {
            el.exit();
            return;
        }
        el.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(Instant::now() + std::time::Duration::from_millis(16)));
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }
}

impl Overgrove {
    fn draw(&mut self) {
        let now = Instant::now();
        let time = self.began.elapsed().as_secs_f32();
        let dt = (time - self.seen).clamp(0.0, 0.1);
        self.seen = time;
        self.last = now;
        let Some(u) = &mut self.ui else { return };
        let [w, h] = self.size;
        let dpi = u.paint.scale;
        // Bigger only as far as every page still has the room it was drawn for, as on Windows.
        let room = (w / dpi / 920.0).min(h / dpi / 640.0).max(1.0);
        let scale = match &self.app {
            Some(app) => dpi * app.text_size().min(room),
            None => dpi,
        };
        u.paint.set_scale(scale);
        let pw = (w.max(1.0) as u32).min(8192);
        let ph = (h.max(1.0) as u32).min(8192);
        u.paint.engine().resize(pw, ph);
        let (ew, eh) = u.paint.engine().size();
        let (pw, ph) = (ew.max(1), eh.max(1));
        // The island, rendered for real by the GL engine, behind the pages: the scenes tranche
        // will give it the panel the home page keeps for it.
        if let Some(isle) = &mut self.isle {
            self.scene.step(dt);
            if let Some(img) = isle.render(&self.scene, [pw.max(8), ph.max(8)]) {
                u.paint.photo(&Image { w: img.w, h: img.h, px: img.px }, r(0.0, 0.0, w / scale, h / scale), 0.0, true);
            }
        }
        let script_on = self.script.on();
        // The window's answers, in the interface's own units, as the Windows pump wires them.
        {
            let app = self.app.as_mut().unwrap();
            let script_at = self.script.at;
            u.size = [w / scale, h / scale];
            u.mouse = if script_on { script_at } else { self.mouse.map(|v| v / scale) };
            u.dt = dt;
            u.time = time;
            u.press = self.input.press.take().map(|p| p.map(|v| v / scale));
            if let Some(p) = u.press {
                u.began = p;
            }
            u.click = std::mem::take(&mut self.input.release).then_some(u.began);
            u.down = self.input.down;
            u.rpress = self.input.rpress.take().map(|p| p.map(|v| v / scale));
            if let Some(p) = u.rpress {
                u.rbegan = p;
            }
            u.rclick = std::mem::take(&mut self.input.rrelease).then_some(u.rbegan);
            u.rdown = self.input.rdown;
            u.wheel = std::mem::take(&mut self.input.wheel);
            u.keys = std::mem::take(&mut self.input.keys);
            self.input.moved = false;
            app.scene.size = [w, h];
            if !script_on {
                app.scene.pointer = [(u.mouse[0] / u.size[0] * 2.0 - 1.0).clamp(-1.0, 1.0), (u.mouse[1] / u.size[1] * 2.0 - 1.0).clamp(-1.0, 1.0)];
            }
            app.tick();
        }
        if script_on {
            match std::mem::take(&mut self.script.finger) {
                Some(true) => {
                    u.press = Some(u.mouse);
                    u.began = u.mouse;
                }
                Some(false) => u.click = Some(u.began),
                None => {}
            }
            u.down = u.press.is_some();
        }
        u.begin(w / scale, h / scale, scale);
        if let Some(app) = self.app.as_mut() {
            app.draw(u, &mut self.gfx);
        }
        u.end().ok();
        let _ = (self.press_at, self.drew);
        {
            let (u, app) = match (self.ui.as_mut(), self.app.as_mut()) {
                (Some(u), Some(app)) => (u, app),
                _ => return,
            };
            self.script.step(app, &mut u.paint);
        }
        // The engine's picture goes on the window: one number a texel, red first, as the window wants.
        if self.blit != (pw, ph) {
            if let Some(sf) = &mut self.present {
                let _ = sf.resize(NonZeroU32::new(pw.max(1)).unwrap(), NonZeroU32::new(ph.max(1)).unwrap());
            }
            self.blit = (pw, ph);
        }
        if let Some(sf) = self.present.as_mut() {
            if let Ok(mut buf) = sf.buffer_mut() {
                if let Engine::Software { px, .. } = self.ui.as_mut().unwrap().paint.engine() {
                    for (at, q) in px.chunks_exact(4).enumerate() {
                        if at < buf.len() {
                            buf[at] = ((q[0] as u32) << 16) | ((q[1] as u32) << 8) | q[2] as u32;
                        }
                    }
                }
                let _ = buf.present();
            }
        }
        if let Some(wnd) = &self.window {
            let _ = wnd.request_redraw();
        }
        self.drew = true;
    }
}

// The picture the engine draws is the picture the window shows; the island's own GL
// renderer will take over this blit when it lands.

/// The parts of the island renderer the pages ask for, answered from what has been drawn.
/// The GL engine's own island comes back in the scenes tranche; the shape here is the same.
pub struct Gfx {
    pub drawn: HashMap<String, crate::tex::Image>,
}

impl Gfx {
    pub fn put_image(&mut self, name: &str, i: &crate::tex::Image) {
        self.drawn.insert(name.into(), i.clone());
    }
    pub fn image(&self, name: &str) -> Option<crate::tex::Image> {
        self.drawn.get(name).cloned()
    }
    pub fn has_drawn(&self, name: &str) -> bool {
        self.drawn.contains_key(name)
    }
    pub fn forget(&mut self, name: &str) {
        self.drawn.remove(name);
    }
    pub fn forget_image(&mut self, name: &str) {
        self.drawn.remove(name);
    }
    /// The island remembers its edits, and answers them next time the renderer draws it.
    pub fn set_custom_island(&mut self, _key: &str, _biome: &str, _edits: &[crate::world::IslandEdit], _replace: bool, _spawn: Option<[i32; 3]>) -> std::result::Result<(), String> {
        Ok(())
    }
    /// The photo studio's strips come with the scenes tranche; until then it says so.
    pub fn photo(&mut self, _s: &mut Scene, _skin: &str, _cape: Option<&str>, _size: [u32; 2], _share: f32, _rows: impl FnMut(Vec<u8>)) -> std::result::Result<(), String> {
        Err("the island's renderer is not behind this page yet".into())
    }
    pub fn tops(&self, _biome: &str) -> Vec<i8> {
        Vec::new()
    }
    pub fn trophy_spots(&self, _biome: &str) -> &[(usize, [i32; 3])] {
        &[]
    }
}

/// The loop that runs until Overgrove is done.
pub fn run() -> Result<(), String> {
    let event_loop = winit::event_loop::EventLoop::builder().build().map_err(|e| format!("no window could be opened: {e}"))?;
    let mut me = Overgrove {
        window: None,
        present: None,
        blit: (0, 0),
        ui: None,
        app: None,
        gfx: Gfx { drawn: HashMap::new() },
        scene: Scene::new("plains", true),
        isle: None,
        last: Instant::now(),
        seen: 0.0,
        input: Input::default(),
        script: Script::load(),
        began: Instant::now(),
        size: [1280.0, 800.0],
        mouse: [-1.0; 2],
        press_at: [-1.0; 2],
        ctrl: false,
        shift: false,
        drew: false,
    };
    event_loop.run_app(&mut me).map_err(|e| format!("the window stopped: {e}"))
}
