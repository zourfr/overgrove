//! The interface layer: Direct2D shapes and DirectWrite text over the scene. Drawn and hit-tested in one pass.
use crate::tex::Image;
use std::collections::HashMap;
#[cfg(windows)]
use windows::{
    Win32::{

        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D11::{ID3D11Device, ID3D11Texture2D},
            DirectWrite::*,
            Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
        },
    },
    core::*,
};
#[cfg(windows)]
use windows_numerics::*;

pub type Rgba = [f32; 4];
pub const fn hex(c: u32) -> Rgba {
    [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, 1.0]
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn has(&self, p: [f32; 2]) -> bool {
        p[0] >= self.x && p[1] >= self.y && p[0] < self.x + self.w && p[1] < self.y + self.h
    }
    #[cfg(windows)]
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
    pub fn grow(&self, d: f32) -> Rect {
        r(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub ink: Rgba,
    pub soft: Rgba,
    pub panel: Rgba,
    pub sunk: Rgba,
    pub hover: Rgba,
    pub leaf: Rgba,
    pub leaf_hover: Rgba,
    /// Words and pictures on the accent, and the accent as words and pictures.
    pub on_leaf: Rgba,
    pub leaf_ink: Rgba,
    pub bad: Rgba,
    pub ring: Rgba,
}
pub const DAY: Theme = Theme { ink: hex(0x152019), soft: hex(0x4A5A50), panel: hex(0xFFFFFF), sunk: hex(0xEEF2EF), hover: hex(0xE1E8E3), leaf: hex(0x1E7A3E), leaf_hover: hex(0x23894A), on_leaf: hex(0xFFFFFF), leaf_ink: hex(0x1E7A3E), bad: hex(0xB3261E), ring: hex(0x1D4ED8) };
pub const NIGHT: Theme = Theme { ink: hex(0xF4F6FB), soft: hex(0xB4BDD0), panel: hex(0x1B2236), sunk: hex(0x273049), hover: hex(0x313C59), leaf: hex(0x23813F), leaf_hover: hex(0x2A9049), on_leaf: hex(0xFFFFFF), leaf_ink: hex(0x23813F), bad: hex(0xFF9A8F), ring: hex(0x9CC4FF) };

/// A colour from its code, with or without the #.
pub fn colour(code: &str) -> Option<[u8; 3]> {
    let c = code.trim().trim_start_matches('#');
    if c.len() != 6 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(c, 16).ok().map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
fn mix(a: Rgba, b: Rgba, k: f32) -> Rgba {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * k)
}
/// How far two colours stand apart, from 1 to 21, as the accessibility rules count it.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let light = |c: Rgba| {
        let l = [c[0], c[1], c[2]].map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2] + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}
/// The colour itself, or as near to it as still stands out from the panel.
fn seen(c: Rgba, t: &Theme, least: f32) -> Rgba {
    (0..=20).map(|k| mix(c, t.ink, k as f32 / 20.0)).find(|c| contrast(*c, t.panel) >= least).unwrap_or(t.ink)
}

/// The New Year looks. They bring their own accent.
pub const GOLD: Theme = Theme { ink: hex(0xFFF8E8), soft: hex(0xC3C5D6), panel: hex(0x141A30), sunk: hex(0x222A47), hover: hex(0x2E3859), leaf: hex(0xE6C67C), leaf_hover: hex(0xF1D899), on_leaf: hex(0x1C1504), leaf_ink: hex(0xE6C67C), bad: hex(0xFF9A8F), ring: hex(0xFFE9B0) };
pub const LUNAR: Theme = Theme { ink: hex(0xFFF3DF), soft: hex(0xEBC3AE), panel: hex(0x4A0F15), sunk: hex(0x64191F), hover: hex(0x7A242A), leaf: hex(0xF2C14E), leaf_hover: hex(0xF8D377), on_leaf: hex(0x3A0A0E), leaf_ink: hex(0xF2C14E), bad: hex(0xFFB9A6), ring: hex(0xFFE3A0) };
pub fn theme_for(dark: bool, accent: &str) -> Theme {
    let mut t = if dark { NIGHT } else { DAY };
    if let Some(c) = colour(accent) {
        let c = hex(u32::from_be_bytes([0, c[0], c[1], c[2]]));
        t.leaf = seen(c, &t, 1.3);
        t.leaf_ink = seen(c, &t, 3.0);
        if contrast(t.leaf, t.on_leaf) < 3.0 {
            t.on_leaf = DAY.ink;
        }
        // Away from the words on it, so they stay readable.
        t.leaf_hover = mix(t.leaf, if t.on_leaf == DAY.ink { hex(0xFFFFFF) } else { hex(0) }, 0.12);
        return t;
    }
    let (leaf, hover) = match accent {
        "ocean" => (hex(0x1D6FD8), hex(0x257EEB)),
        "cherry" => (hex(0xC93B76), hex(0xDC4A87)),
        "amber" => (hex(0xC47A14), hex(0xD98B1E)),
        "violet" => (hex(0x6D45C7), hex(0x7E55D8)),
        _ => return t,
    };
    t.leaf = leaf;
    t.leaf_ink = leaf;
    t.leaf_hover = hover;
    t
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Quiet,
    Ghost,
    Danger,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    Tab(bool),
    Enter,
    Escape,
    Left,
    Right,
    Home,
    End,
    Back,
    Delete,
    Char(char),
    Paste,
    Up,
    Down,
    /// Ctrl+K.
    Find,
    /// Ctrl+Enter: the other thing a row can do.
    Second,
}

/// A small spring that can be sent somewhere else at any moment.
#[derive(Clone, Copy, Default)]
pub struct Ease {
    pub x: f32,
    v: f32,
}
#[derive(Default, Clone)]
pub struct Field {
    pub text: String,
    caret: usize, // in chars
}
impl Field {
    pub fn set(&mut self, s: &str) {
        self.text = s.into();
        self.caret = s.chars().count();
    }
}

/// What a screen reader is told about one control or piece of text.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Button,
    Switch,
    Field,
    Text,
    Progress,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Node {
    pub key: u64,
    pub role: Role,
    pub name: String,
    pub value: String,
    pub on: Option<bool>,
    pub at: Rect,
}
#[cfg(windows)]
struct Photo {
    b: ID2D1Bitmap1,
    size: [f32; 2],
    used: u64,
}
#[cfg(not(windows))]
struct Photo {
    i: Image,
    size: [f32; 2],
    used: u64,
}

/// A label to point out for a moment, found by its words.
pub struct Mark {
    pub words: &'static str,
    pub left: f32,
}

pub struct Ui {
    pub mark: Option<Mark>,
    /// The list being drawn, so a marked label can be scrolled into view.
    listed: Option<(u64, Rect, f32)>,
    #[cfg(windows)]
    ctx: ID2D1DeviceContext,
    #[cfg(windows)]
    factory: ID2D1Factory,
    #[cfg(windows)]
    dw: IDWriteFactory5,
    #[cfg(windows)]
    brush: ID2D1SolidColorBrush,
    #[cfg(windows)]
    fonts: (Option<IDWriteFontCollection>, HSTRING, HSTRING),
    #[cfg(windows)]
    layouts: HashMap<(String, u32, bool, u32, u8), (IDWriteTextLayout, f32, f32)>,
    #[cfg(windows)]
    icons: HashMap<&'static str, ID2D1PathGeometry>,
    #[cfg(windows)]
    bitmaps: HashMap<String, Option<ID2D1Bitmap1>>,
    #[cfg(not(windows))]
    /// The Linux painter: the same shapes, drawn by Overgrove's own engine.
    pub paint: crate::linux::Paint,
    #[cfg(not(windows))]
    bitmaps: HashMap<String, Option<Image>>,
    ease: HashMap<u64, Ease>,
    photos: HashMap<String, Photo>,
    frame: u64,
    pub nodes: Vec<Node>,
    /// Controls a screen reader asked to press.
    pub asked: Vec<u64>,
    /// Words it filled into fields.
    pub typed: Vec<(u64, String)>,
    pub theme: Theme,
    pub alpha: f32,
    pub live: bool, // whether what is being drawn can be clicked
    pub size: [f32; 2],
    pub dt: f32,
    pub motion: bool,
    pub mouse: [f32; 2],
    pub down: bool,
    pub click: Option<[f32; 2]>, // released this frame, with where the press began
    pub press: Option<[f32; 2]>,
    pub rpress: Option<[f32; 2]>,
    pub rdown: bool,
    pub rclick: Option<[f32; 2]>,
    pub began: [f32; 2],
    pub rbegan: [f32; 2],
    pub wheel: f32,
    pub keys: Vec<Key>,
    pub focus: Option<u64>,
    keyboard: bool,
    order: Vec<u64>,
    pub hand: bool,
    pub beam: bool,
    pub over: bool, // the pointer is on something of ours, not on the scene
    tip: Option<(Rect, String)>,
    pub clip: Option<Rect>,
    pub time: f32,
    pub moving: bool,
}

/// Where everything stood: what stays when the window's pictures are made again.
#[derive(Default)]
pub struct Stand {
    ease: HashMap<u64, Ease>,
    focus: Option<u64>,
    keyboard: bool,
}
pub fn id(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

const PLAY: &str = "M7 4.6 V19.4 C7 20.3 8 20.9 8.8 20.4 L20.4 13 C21.1 12.5 21.1 11.5 20.4 11 L8.8 3.6 C8 3.1 7 3.7 7 4.6 Z";
const MARK: &str = "M5.25 1.5 H18.75 V5.25 H22.5 V18.75 H18.75 V22.5 H5.25 V18.75 H1.5 V5.25 H5.25 Z M18 6 H13.1 A7.1 7.1 0 0 0 6 13.1 V18 H10.9 A7.1 7.1 0 0 0 18 10.9 Z";
/// Path, and whether it is filled.
fn icon_path(n: &str) -> (&'static str, bool) {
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

#[cfg(windows)]
fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

impl Ui {
    /// The Linux interface: the same shape of everything, drawn by Overgrove's own engine.
    #[cfg(not(windows))]
    pub fn with(paint: crate::linux::Paint) -> Ui {
        Ui {
            paint, bitmaps: HashMap::new(), ease: HashMap::new(), photos: HashMap::new(), frame: 0, nodes: vec![], asked: vec![], typed: vec![],
            mark: None, listed: None, theme: DAY, alpha: 1.0, live: true, size: [1280.0, 800.0], dt: 0.0, motion: true, mouse: [-1.0; 2], down: false, click: None, press: None, rpress: None, rdown: false, rclick: None, began: [-1.0; 2], rbegan: [-1.0; 2], wheel: 0.0, keys: vec![], focus: None, keyboard: false,
            order: vec![], hand: false, beam: false, over: false, tip: None, clip: None, time: 0.0, moving: false,
        }
    }
    #[cfg(windows)]
    pub fn new(dev: &ID3D11Device) -> Result<Ui> {
        unsafe {
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d = factory.CreateDevice(&dev.cast::<IDXGIDevice>()?)?;
            d.SetMaximumTextureMemory(8 << 20);
            let ctx = d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            Ok(Ui {
                fonts: fonts(&dw)?, factory: factory.cast()?, ctx, dw, brush, layouts: HashMap::new(), icons: HashMap::new(), bitmaps: HashMap::new(), ease: HashMap::new(), photos: HashMap::new(), frame: 0, nodes: vec![], asked: vec![], typed: vec![],
                mark: None, listed: None, theme: DAY, alpha: 1.0, live: true, size: [1280.0, 800.0], dt: 0.0, motion: true, mouse: [-1.0; 2], down: false, click: None, press: None, rpress: None, rdown: false, rclick: None, began: [-1.0; 2], rbegan: [-1.0; 2], wheel: 0.0, keys: vec![], focus: None, keyboard: false,
                order: vec![], hand: false, beam: false, over: false, tip: None, clip: None, time: 0.0, moving: false,
            })
        }
    }
    pub fn stand(&mut self) -> Stand {
        Stand { ease: std::mem::take(&mut self.ease), focus: self.focus, keyboard: self.keyboard }
    }
    pub fn stand_as(&mut self, s: Stand) {
        (self.ease, self.focus, self.keyboard) = (s.ease, s.focus, s.keyboard);
    }
    /// The Linux frame: the same bookkeeping, no D2D target to bind.
    #[cfg(not(windows))]
    pub fn begin(&mut self, w: f32, h: f32, scale: f32) {
        self.size = [w, h];
        self.paint.set_scale(scale);
        self.order.clear();
        self.nodes.clear();
        self.listed = None;
        self.mark = self.mark.take().filter(|m| m.left > 0.0);
        self.frame += 1;
        self.moving = false;
        (self.hand, self.beam, self.over, self.tip, self.alpha, self.live) = (false, false, false, None, 1.0, true);
        if self.press.is_some() {
            self.keyboard = false;
        }
    }
    #[cfg(windows)]
    pub fn begin(&mut self, target: &ID3D11Texture2D, scale: f32) -> Result<()> {
        unsafe {
            let dpi = 96.0 * scale;
            let b = self.ctx.CreateBitmapFromDxgiSurface(&target.cast::<IDXGISurface>()?, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: dpi, dpiY: dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() }))?;
            self.ctx.SetDpi(dpi, dpi);
            self.ctx.SetTarget(&b);
            self.ctx.BeginDraw();
        }
        self.order.clear();
        self.nodes.clear();
        self.listed = None;
        self.mark = self.mark.take().filter(|m| m.left > 0.0);
        self.frame += 1;
        self.moving = false;
        (self.hand, self.beam, self.over, self.tip, self.alpha, self.live) = (false, false, false, None, 1.0, true);
        if self.press.is_some() {
            self.keyboard = false;
        }
        Ok(())
    }
    /// One `end` for both platforms: the shared tail, with D2D's own closing behind cfg.
    #[cfg(windows)]
    pub fn end(&mut self) -> Result<()> {
        if let Some((at, words)) = self.tip.take() {
            self.alpha = 1.0;
            let w = self.measure(&words, 13.0, false) + 20.0;
            let x = (at.x + at.w / 2.0 - w / 2.0).clamp(8.0, self.size[0] - w - 8.0);
            let y = if at.y > 46.0 { at.y - 38.0 } else { at.y + at.h + 8.0 };
            self.fill(r(x, y, w, 30.0), 9.0, self.theme.ink);
            self.text(&words, x + 10.0, y + 7.0, w, 13.0, false, self.theme.panel);
        }
        for k in std::mem::take(&mut self.keys) {
            match k {
                Key::Tab(back) if !self.order.is_empty() => {
                    let n = self.order.len();
                    let i = self.focus.and_then(|f| self.order.iter().position(|o| *o == f));
                    self.focus = Some(self.order[match (i, back) { (None, false) => 0, (None, true) => n - 1, (Some(i), false) => (i + 1) % n, (Some(i), true) => (i + n - 1) % n }]);
                    self.keyboard = true;
                }
                _ => {}
            }
        }
        if self.press.is_some() && !self.hand && !self.beam {
            self.focus = None;
        }
        (self.press, self.click, self.wheel) = (None, None, 0.0);
        #[cfg(windows)]
        if self.layouts.len() > 700 {
            self.layouts.clear();
        }
        // Pictures from the internet stay only while there is room: about 12 MB.
        // Pictures nobody has looked at for some fifteen seconds go; coming back reads them from the disk again.
        let now = self.frame;
        self.photos.retain(|_, p| p.used + 900 > now);
        while self.photos.values().map(|p| p.size[0] * p.size[1] * 4.0).sum::<f32>() > 12e6 {
            let Some(k) = self.photos.iter().filter(|p| p.1.used < self.frame).min_by_key(|p| p.1.used).map(|p| p.0.clone()) else { break };
            self.photos.remove(&k);
        }
        self.asked.clear();
        self.typed.clear();
        self.name_controls();
        #[cfg(windows)]
        unsafe {
            self.ctx.EndDraw(None, None)?;
            self.ctx.SetTarget(None);
        }
        Ok(())
    }
    /// The same closing, on Linux, where nothing can fail.
    #[cfg(not(windows))]
    pub fn end(&mut self) -> std::result::Result<(), String> {
        if let Some((at, words)) = self.tip.take() {
            self.alpha = 1.0;
            let w = self.measure(&words, 13.0, false) + 20.0;
            let x = (at.x + at.w / 2.0 - w / 2.0).clamp(8.0, self.size[0] - w - 8.0);
            let y = if at.y > 46.0 { at.y - 38.0 } else { at.y + at.h + 8.0 };
            self.fill(r(x, y, w, 30.0), 9.0, self.theme.ink);
            self.text(&words, x + 10.0, y + 7.0, w, 13.0, false, self.theme.panel);
        }
        for k in std::mem::take(&mut self.keys) {
            match k {
                Key::Tab(back) if !self.order.is_empty() => {
                    let n = self.order.len();
                    let i = self.focus.and_then(|f| self.order.iter().position(|o| *o == f));
                    self.focus = Some(self.order[match (i, back) { (None, false) => 0, (None, true) => n - 1, (Some(i), false) => (i + 1) % n, (Some(i), true) => (i + n - 1) % n }]);
                    self.keyboard = true;
                }
                _ => {}
            }
        }
        if self.press.is_some() && !self.hand && !self.beam {
            self.focus = None;
        }
        (self.press, self.click, self.wheel) = (None, None, 0.0);
        // Pictures from the internet stay only while there is room: about 12 MB.
        // Pictures nobody has looked at for some fifteen seconds go; coming back reads them from the disk again.
        let now = self.frame;
        self.photos.retain(|_, p| p.used + 900 > now);
        while self.photos.values().map(|p| p.size[0] * p.size[1] * 4.0).sum::<f32>() > 12e6 {
            let Some(k) = self.photos.iter().filter(|p| p.1.used < self.frame).min_by_key(|p| p.1.used).map(|p| p.0.clone()) else { break };
            self.photos.remove(&k);
        }
        self.asked.clear();
        self.typed.clear();
        self.name_controls();
        Ok(())
    }

    /// Controls take their name from the words drawn on them; those words are then not read out twice.
    fn name_controls(&mut self) {
        let (mut controls, words): (Vec<Node>, Vec<Node>) = std::mem::take(&mut self.nodes).into_iter().partition(|n| n.role != Role::Text);
        let mut loose = vec![];
        for w in words {
            let mid = [w.at.x + w.at.w.min(8.0) / 2.0, w.at.y + w.at.h / 2.0];
            match controls.iter_mut().rev().find(|c| c.at.has(mid)) {
                Some(c) if c.role == Role::Field => {}
                Some(c) if c.value == "named" => {}
                Some(c) => {
                    if !c.name.is_empty() {
                        c.name += ", ";
                    }
                    c.name += &w.name;
                }
                None => loose.push(w),
            }
        }
        for c in controls.iter_mut().filter(|c| c.value == "named") {
            c.value.clear();
        }
        controls.extend(loose);
        controls.sort_by_key(|n| ((n.at.y / 12.0) as i32, n.at.x as i32));
        self.nodes = controls;
    }
    /// Says what the control just drawn is, when the words on it do not.
    pub fn named(&mut self, key: u64, name: &str) {
        if let Some(n) = self.nodes.iter_mut().rev().find(|n| n.key == key) {
            (n.name, n.value) = (name.into(), "named".into());
        }
    }
    pub fn state(&mut self, key: u64, on: bool) {
        if let Some(n) = self.nodes.iter_mut().rev().find(|n| n.key == key) {
            n.on = Some(on);
        }
    }
    fn read_out(&mut self, s: &str, at: Rect) {
        if self.live && self.alpha > 0.5 && self.visible(at) && !s.is_empty() {
            self.nodes.push(Node { key: id(s) ^ (at.y as u64) << 20, role: Role::Text, name: s.into(), value: String::new(), on: None, at });
        }
    }

    /// Moves towards `to`. Critically damped, a little under 300 ms.
    pub fn ease(&mut self, key: u64, to: f32) -> f32 {
        let (dt, motion) = (self.dt, self.motion);
        let e = self.ease.entry(key).or_insert(Ease { x: to, v: 0.0 });
        if !motion {
            *e = Ease { x: to, v: 0.0 };
        } else {
            let n = (dt / 0.008).ceil().max(1.0);
            for _ in 0..n as i32 {
                let h = dt / n;
                e.v += (420.0 * (to - e.x) - 38.0 * e.v) * h;
                e.x += e.v * h;
            }
        }
        let x = e.x;
        self.moving |= (x - to).abs() > 0.004;
        x
    }

    /* ---------- drawing ---------- */
    #[cfg(windows)]
    fn paint(&self, c: Rgba) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c[0], g: c[1], b: c[2], a: c[3] * self.alpha }) };
        &self.brush
    }
    pub fn fill(&mut self, a: Rect, radius: f32, c: Rgba) {
        let c = [c[0], c[1], c[2], c[3] * self.alpha];
        #[cfg(windows)]
        unsafe {
            self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: radius, radiusY: radius }, self.paint(c))
        }
        #[cfg(not(windows))]
        self.paint.fill(a, radius, c);
    }
    pub fn panel(&mut self, a: Rect, radius: f32) {
        self.fill(a, radius, self.theme.panel);
        if a.has(self.mouse) {
            self.over = true;
        }
    }
    pub fn line(&mut self, a: Rect, radius: f32, c: Rgba) {
        let c = [c[0], c[1], c[2], c[3] * self.alpha];
        #[cfg(windows)]
        unsafe {
            self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: radius, radiusY: radius }, self.paint(c), 2.0, None)
        }
        #[cfg(not(windows))]
        self.paint.line(a, radius, c);
    }
    pub fn segment(&mut self, a: [f32; 2], b: [f32; 2], width: f32, c: Rgba) {
        let c = [c[0], c[1], c[2], c[3] * self.alpha];
        #[cfg(windows)]
        unsafe {
            self.ctx.DrawLine(Vector2 { X: a[0], Y: a[1] }, Vector2 { X: b[0], Y: b[1] }, self.paint(c), width, None)
        }
        #[cfg(not(windows))]
        self.paint.segment(a, b, width, c);
    }
    pub fn clip_to(&mut self, a: Option<Rect>) {
        #[cfg(windows)]
        unsafe {
            if self.clip.is_some() {
                self.ctx.PopAxisAlignedClip();
            }
            if let Some(a) = a {
                self.ctx.PushAxisAlignedClip(&a.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
        }
        #[cfg(not(windows))]
        self.paint.clip_to(a);
        self.clip = a;
    }
    #[cfg(windows)]
    fn layout(&mut self, s: &str, size: f32, bold: bool, w: f32, wrap: u8) -> (IDWriteTextLayout, f32, f32) {
        let key = (s.to_string(), (size * 10.0) as u32, bold, w as u32, wrap);
        if let Some(l) = self.layouts.get(&key) {
            return l.clone();
        }
        let made = (|| unsafe {
            let family = if size >= 20.0 { &self.fonts.2 } else { &self.fonts.1 };
            let f = self.dw.CreateTextFormat(family, self.fonts.0.as_ref(), if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL }, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""))?;
            let u: Vec<u16> = s.encode_utf16().collect();
            let l = self.dw.CreateTextLayout(&u, &f, w.max(1.0), 4000.0)?;
            if wrap == 0 {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let dots = self.dw.CreateEllipsisTrimmingSign(&f)?;
                l.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 }, &dots)?;
            }
            if size >= 30.0 {
                l.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, -size * 0.018, 0.0, DWRITE_TEXT_RANGE { startPosition: 0, length: u.len() as u32 })?;
                l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, size * 1.04, size * 0.86)?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m)?;
            Ok::<_, Error>((l, m.widthIncludingTrailingWhitespace, m.height))
        })();
        match made {
            Ok(v) => {
                self.layouts.insert(key, v.clone());
                v
            }
            Err(e) => panic!("text layout failed: {e}"),
        }
    }
    pub fn measure(&mut self, s: &str, size: f32, bold: bool) -> f32 {
        #[cfg(windows)]
        return self.layout(s, size, bold, 4000.0, 0).1;
        #[cfg(not(windows))]
        return self.paint.measure(s, size, bold);
    }
    /// One line, cut with an ellipsis when it does not fit.
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: Rgba) {
        #[cfg(windows)]
        {
            let (l, tw, th) = self.layout(s, size, bold, w, 0);
            self.read_out(s, r(x, y, tw.min(w), th));
            if self.mark.as_ref().is_some_and(|m| m.words == s) {
                self.point_out(r(x, y, tw.min(w), th));
            }
            unsafe { self.ctx.DrawTextLayout(v2(x, y), &l, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
        }
        #[cfg(not(windows))]
        {
            let tw = self.paint.measure(s, size, bold).min(w);
            self.read_out(s, r(x, y, tw, size * 1.3));
            self.paint.text(s, x, y, w, size, bold, [c[0], c[1], c[2], c[3] * self.alpha]);
        }
    }
    /// Whatever the screen reader and Tab found so far is covered by what comes next.
    pub fn cover(&mut self) {
        self.order.clear();
        self.nodes.clear();
    }
    fn point_out(&mut self, a: Rect) {
        let Some(left) = self.mark.as_mut().map(|m| {
            m.left -= self.dt.min(0.05);
            m.left
        }) else {
            return;
        };
        // Only while the page is still coming in, so it can be scrolled by hand afterwards.
        if let Some((k, view, at)) = self.listed.filter(|_| left > 1.6) {
            self.ease.insert(k ^ 9, Ease { x: (at + a.y - view.y - 60.0).max(0.0), v: 0.0 });
        }
        let c = self.theme.leaf;
        self.fill(r(a.x - 8.0, a.y - 6.0, a.w + 16.0, a.h + 12.0), 10.0, [c[0], c[1], c[2], 0.28]);
        self.moving = true;
    }
    /// Wraps, and returns its height.
    pub fn block(&mut self, s: &str, x: f32, y: f32, w: f32, size: f32, bold: bool, c: Rgba) -> f32 {
        #[cfg(windows)]
        {
            let (l, tw, h) = self.layout(s, size, bold, w, 1);
            self.read_out(s, r(x, y, tw.min(w), h));
            unsafe { self.ctx.DrawTextLayout(v2(x, y), &l, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) }
            h
        }
        #[cfg(not(windows))]
        {
            let h = self.paint.block(s, x, y, w, size, bold, [c[0], c[1], c[2], c[3] * self.alpha]);
            self.read_out(s, r(x, y, w, h));
            h
        }
    }
    pub fn block_height(&mut self, s: &str, w: f32, size: f32, bold: bool) -> f32 {
        #[cfg(windows)]
        return self.layout(s, size, bold, w, 1).2;
        #[cfg(not(windows))]
        return self.paint.block_height(s, w, size, bold);
    }
    pub fn centred(&mut self, s: &str, a: Rect, size: f32, bold: bool, c: Rgba) {
        #[cfg(windows)]
        {
            let (w, h) = (self.measure(s, size, bold).min(a.w), self.layout(s, size, bold, a.w, 0).2);
            self.text(s, a.x + (a.w - w) / 2.0, a.y + (a.h - h) / 2.0, a.w.min(w + 1.0), size, bold, c);
        }
        #[cfg(not(windows))]
        {
            let w = self.measure(s, size, bold).min(a.w);
            self.text(s, a.x + (a.w - w) / 2.0, a.y + (a.h - size * 1.3) / 2.0, a.w.min(w + 1.0), size, bold, c);
        }
    }
    pub fn icon(&mut self, n: &'static str, x: f32, y: f32, size: f32, c: Rgba) {
        #[cfg(not(windows))]
        {
            self.paint.icon(n, x, y, size, [c[0], c[1], c[2], c[3] * self.alpha]);
            return;
        }
        #[cfg(windows)]
        {
            let (path, filled) = icon_path(n);
            if !self.icons.contains_key(n) {
                if let Ok(g) = geometry(&self.factory, path, filled) {
                    self.icons.insert(n, g);
                }
            }
        let k = size / 24.0;
        unsafe {
            self.ctx.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y });
            if let Some(g) = self.icons.get(n) {
                if filled {
                    self.ctx.FillGeometry(g, self.paint(c), None);
                } else {
                    self.ctx.DrawGeometry(g, self.paint(c), 2.0, None);
                }
            }
            self.ctx.SetTransform(&Matrix3x2::identity());
        }
        }
    }
    pub fn forget_images(&mut self) {
        self.bitmaps.clear();
        self.photos.retain(|k, _| self.bitmaps.contains_key(k));
    }
    pub fn forget_image(&mut self, key: &str) {
        self.bitmaps.remove(key);
    }
    #[cfg(windows)]
    fn bitmap(&self, i: &Image) -> Option<ID2D1Bitmap1> {
        let px: Vec<u8> = i.px.chunks_exact(4).flat_map(|p| { let a = p[3] as u32; [(p[0] as u32 * a / 255) as u8, (p[1] as u32 * a / 255) as u8, (p[2] as u32 * a / 255) as u8, p[3]] }).collect();
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_R8G8B8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
        unsafe { self.ctx.CreateBitmap(D2D_SIZE_U { width: i.w, height: i.h }, Some(px.as_ptr() as _), i.w * 4, &props).ok() }
    }
    pub fn has_photo(&self, key: &str) -> bool {
        self.photos.contains_key(key)
    }
    #[cfg(windows)]
    pub fn add_photo(&mut self, key: &str, i: &Image) {
        if let Some(b) = self.bitmap(i) {
            self.photos.insert(key.into(), Photo { b, size: [i.w as f32, i.h as f32], used: self.frame });
        }
    }
    #[cfg(not(windows))]
    pub fn add_photo(&mut self, key: &str, i: &Image) {
        self.photos.insert(key.into(), Photo { i: i.clone(), size: [i.w as f32, i.h as f32], used: self.frame });
    }
    /// Fills the rectangle with a smooth picture, cropped to fit or stretched.
    pub fn photo(&mut self, key: &str, a: Rect, radius: f32, stretch: bool) {
        let frame = self.frame;
        let Some(p) = self.photos.get_mut(key) else { return };
        p.used = frame;
        #[cfg(not(windows))]
        self.paint.photo(&p.i, a, radius, stretch);
        #[cfg(windows)]
        unsafe {
            let (kx, ky) = (a.w / p.size[0], a.h / p.size[1]);
            let k = kx.max(ky);
            let props = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: if k < 1.0 { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC } else { D2D1_INTERPOLATION_MODE_LINEAR } };
            let Ok(b) = self.ctx.CreateBitmapBrush(&p.b, Some(&props), None) else { return };
            b.SetTransform(&Matrix3x2 { M11: kx, M12: 0.0, M21: 0.0, M22: ky, M31: a.x + (a.w - p.size[0] * kx) / 2.0, M32: a.y + (a.h - p.size[1] * ky) / 2.0 });
            b.SetOpacity(self.alpha);
            self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: a.d2d(), radiusX: radius, radiusY: radius }, &b);
        }
    }
    /// Draws part of a picture onto a parallelogram: origin, and the two edges leaving it. Texels stay sharp.
    /// On Linux this arrives with the scenes tranche; for now the place is left empty.
    #[cfg(not(windows))]
    pub fn picture(&mut self, _key: &str, _load: impl FnOnce() -> Option<Image>, _from: Rect, _at: [f32; 2], _across: [f32; 2], _along: [f32; 2], _shade: f32) {
    }
    #[cfg(windows)]
    pub fn picture(&mut self, key: &str, load: impl FnOnce() -> Option<Image>, from: Rect, at: [f32; 2], across: [f32; 2], along: [f32; 2], shade: f32) {
        if !self.bitmaps.contains_key(key) {
            let b = load().and_then(|i| self.bitmap(&i));
            self.bitmaps.insert(key.into(), b);
        }
        let Some(Some(b)) = self.bitmaps.get(key) else { return };
        unsafe {
            self.ctx.SetTransform(&Matrix3x2 { M11: across[0], M12: across[1], M21: along[0], M22: along[1], M31: at[0], M32: at[1] });
            let unit = r(0.0, 0.0, 1.0, 1.0).d2d();
            self.ctx.DrawBitmap(b, Some(&unit), self.alpha, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, Some(&from.d2d()), None);
            if shade > 0.0 {
                self.ctx.FillRectangle(&unit, self.paint([0.05, 0.06, 0.16, shade]));
            }
            self.ctx.SetTransform(&Matrix3x2::identity());
        }
    }

    /* ---------- controls ---------- */
    fn visible(&self, a: Rect) -> bool {
        self.clip.is_none_or(|c| a.y < c.y + c.h && a.y + a.h > c.y)
    }
    pub fn pointed(&self, a: Rect) -> bool {
        self.live && a.has(self.mouse) && self.clip.is_none_or(|c| c.has(self.mouse))
    }
    /// Any clickable area: hovered, held, chosen.
    pub fn hit(&mut self, key: u64, a: Rect) -> (bool, bool, bool) {
        if !self.live || !self.visible(a) {
            return (false, false, false);
        }
        self.order.push(key);
        self.nodes.push(Node { key, role: Role::Button, name: String::new(), value: String::new(), on: None, at: a });
        let hover = self.pointed(a);
        if hover {
            self.hand = true;
            self.over = true;
            if self.press.is_some() {
                self.focus = Some(key);
            }
        }
        let began = |p: [f32; 2]| a.has(p);
        let mut chosen = hover && self.click.is_some_and(began) || self.asked.contains(&key);
        if self.focus == Some(key) {
            if self.keyboard && self.keys.iter().any(|k| matches!(k, Key::Enter | Key::Char(' '))) {
                self.keys.retain(|k| !matches!(k, Key::Enter | Key::Char(' ')));
                chosen = true;
            }
        }
        (hover, hover && self.down, chosen)
    }
    /// A button that Windows itself presses. Here it is only named, and True when a screen reader presses it.
    pub fn outer(&mut self, name: &str, a: Rect) -> bool {
        let key = id(name) ^ 91;
        self.nodes.push(Node { key, role: Role::Button, name: name.into(), value: "named".into(), on: None, at: a });
        self.asked.contains(&key)
    }
    pub fn focus_ring(&mut self, key: u64, a: Rect, radius: f32) {
        if self.live && self.focus == Some(key) && self.keyboard {
            self.line(a.grow(3.0), radius + 3.0, self.theme.ring);
        }
    }
    pub fn tip(&mut self, a: Rect, s: &str) {
        self.tip = Some((a, s.into()));
    }
    pub fn button_width(&mut self, words: &str, icon: bool, big: bool) -> f32 {
        let size = if big { 22.0 } else { 15.0 };
        self.measure(words, size, true) + if icon { if big { 34.0 } else { 27.0 } } else { 0.0 } + if big { 60.0 } else { 34.0 }
    }
    /// `words` may be empty: then the icon stands alone and `tip` names it.
    pub fn button(&mut self, key: &str, a: Rect, kind: Kind, icon: Option<&'static str>, words: &str, tip: &str, enabled: bool) -> bool {
        let k = id(key);
        let was = (self.live, self.alpha);
        if !enabled {
            self.live = false;
            self.alpha *= 0.45;
        }
        let (hover, held, chosen) = self.hit(k, a);
        let t = self.theme;
        let h = self.ease(k ^ 1, hover as i32 as f32).clamp(0.0, 1.0);
        let press = self.ease(k ^ 2, if held { 1.0 } else { 0.0 });
        let (base, over, fg) = match kind {
            Kind::Primary => (t.leaf, t.leaf_hover, t.on_leaf),
            Kind::Danger => (hex(0xB3261E), hex(0xC4382F), hex(0xffffff)),
            Kind::Quiet => (t.sunk, t.hover, t.ink),
            Kind::Ghost => ([t.sunk[0], t.sunk[1], t.sunk[2], 0.0], t.sunk, t.ink),
        };
        let big = a.h > 54.0;
        let radius = if big { 18.0 } else { 13.0 };
        let b = r(a.x + a.w * 0.015 * press, a.y + a.h * 0.015 * press, a.w * (1.0 - 0.03 * press), a.h * (1.0 - 0.03 * press));
        self.fill(b, radius, [0, 1, 2, 3].map(|i| base[i] + (over[i] - base[i]) * h));
        let (size, isize) = if big { (22.0, 22.0) } else { (15.0, if words.is_empty() { 23.0 } else { 20.0 }) };
        if words.is_empty() {
            self.named(k, tip);
            if let Some(i) = icon {
                self.icon(i, a.x + (a.w - isize) / 2.0, a.y + (a.h - isize) / 2.0, isize, fg);
            }
            if hover {
                self.tip(a, tip);
            }
        } else {
            let gap = if big { 12.0 } else { 7.0 };
            let w = self.measure(words, size, true);
            let mut x = a.x + (a.w - w - if icon.is_some() { isize + gap } else { 0.0 }) / 2.0;
            if let Some(i) = icon {
                self.icon(i, x, a.y + (a.h - isize) / 2.0, isize, fg);
                x += isize + gap;
            }
            self.centred(words, r(x, a.y, w + 1.0, a.h), size, true, fg);
        }
        self.focus_ring(k, a, radius);
        (self.live, self.alpha) = was;
        chosen && enabled
    }
    /// A one-line text field. Returns true when Enter is pressed in it.
    pub fn field(&mut self, key: &str, a: Rect, f: &mut Field, hint: &str, icon: Option<&'static str>) -> bool {
        let k = id(key);
        let t = self.theme;
        if self.live {
            self.order.push(k);
            self.nodes.push(Node { key: k, role: Role::Field, name: hint.into(), value: f.text.clone(), on: None, at: a });
        }
        if let Some(i) = self.typed.iter().position(|t| self.live && t.0 == k) {
            f.text = self.typed.remove(i).1;
            f.caret = f.text.chars().count();
        }
        let hover = self.pointed(a);
        if hover {
            self.beam = true;
            self.over = true;
            if let Some(p) = self.press {
                self.focus = Some(k);
                f.caret = self.caret_at(&f.text, p[0] - a.x - if icon.is_some() { 42.0 } else { 14.0 });
            }
        }
        self.fill(a, 13.0, t.sunk);
        let mut x = a.x + 14.0;
        if let Some(i) = icon {
            self.icon(i, x - 1.0, a.y + (a.h - 18.0) / 2.0, 18.0, t.soft);
            x = a.x + 42.0;
        }
        let w = a.x + a.w - x - 12.0;
        let on = self.live && self.focus == Some(k);
        let mut enter = false;
        if on {
            let mut c: Vec<char> = f.text.chars().collect();
            f.caret = f.caret.min(c.len());
            self.keys.retain(|q| {
                match *q {
                    Key::Char(ch) if c.len() < 1000 => {
                        c.insert(f.caret, ch);
                        f.caret += 1;
                    }
                    Key::Paste => {
                        for ch in crate::win::clipboard().chars().filter(|c| !c.is_control()).take(1000 - c.len().min(1000)) {
                            c.insert(f.caret, ch);
                            f.caret += 1;
                        }
                    }
                    Key::Back if f.caret > 0 => {
                        f.caret -= 1;
                        c.remove(f.caret);
                    }
                    Key::Delete if f.caret < c.len() => {
                        c.remove(f.caret);
                    }
                    Key::Left => f.caret = f.caret.saturating_sub(1),
                    Key::Right => f.caret = (f.caret + 1).min(c.len()),
                    Key::Home => f.caret = 0,
                    Key::End => f.caret = c.len(),
                    Key::Enter => enter = true,
                    _ => return true,
                }
                false
            });
            f.text = c.into_iter().collect();
            self.line(a, 13.0, t.ring);
        }
        let head: String = f.text.chars().take(f.caret).collect();
        let at = if on { self.measure(&head, 15.0, false) } else { 0.0 };
        let slide = (at - w + 4.0).max(0.0);
        let ty = a.y + (a.h - 18.0) / 2.0;
        if f.text.is_empty() {
            self.text(hint, x, ty, w, 15.0, false, t.soft);
        } else {
            let outer = self.clip;
            self.clip_to(Some(r(x, a.y, w + 2.0, a.h)));
            self.text(&f.text.clone(), x - slide, ty, 4000.0, 15.0, false, t.ink);
            self.clip_to(outer);
        }
        if on && self.time % 1.06 < 0.6 {
            self.fill(r(x + at - slide, a.y + a.h / 2.0 - 10.0, 1.6, 20.0), 0.0, t.ink);
        }
        enter
    }
    fn caret_at(&mut self, s: &str, x: f32) -> usize {
        let n = s.chars().count();
        (0..=n).min_by_key(|i| ((self.measure(&s.chars().take(*i).collect::<String>(), 15.0, false) - x).abs() * 100.0) as i64).unwrap_or(n)
    }
    /// A row that turns something on or off.
    pub fn switch(&mut self, key: &str, b: Rect, words: &str, more: &str, on: bool) -> bool {
        let (k, t) = (id(key), self.theme);
        let (hover, _, chosen) = self.hit(k, b);
        self.state(k, on);
        if let Some(n) = self.nodes.last_mut().filter(|n| n.key == k) {
            n.role = Role::Switch;
        }
        if hover {
            self.fill(b, 15.0, t.sunk);
        }
        let x = b.x + 12.0;
        let small = more.is_empty();
        self.text(words, x, b.y + if small { (b.h - 19.0) / 2.0 } else { b.h / 2.0 - 19.0 }, b.w - 86.0, 15.0, true, t.ink);
        if !small {
            self.text(more, x, b.y + b.h / 2.0 + 2.0, b.w - 86.0, 13.0, false, t.soft);
        }
        let q = self.ease(k ^ 6, on as i32 as f32).clamp(0.0, 1.0);
        let s = r(b.x + b.w - 58.0, b.y + b.h / 2.0 - 14.0, 46.0, 28.0);
        self.fill(s, 14.0, if on { t.leaf } else { t.soft });
        self.fill(r(s.x + 4.0 + 18.0 * q, s.y + 4.0, 20.0, 20.0), 10.0, if on { t.on_leaf } else { hex(0xffffff) });
        self.focus_ring(k, b, 15.0);
        chosen
    }
    /// How tall a list was when last drawn, for lists that only know once they are drawn.
    pub fn last_height(&self, key: &str) -> f32 {
        self.ease.get(&(id(key) ^ 8)).map_or(0.0, |e| e.x)
    }
    pub fn set_height(&mut self, key: &str, h: f32) {
        self.ease.insert(id(key) ^ 8, Ease { x: h, v: 0.0 });
    }
    pub fn scroll_to(&mut self, key: &str, y: f32) {
        self.ease.insert(id(key) ^ 9, Ease { x: y, v: 0.0 });
        self.ease.insert(id(key), Ease { x: y, v: 0.0 });
    }
    /// A list scrolled by the wheel. Gives the offset to draw at.
    pub fn scroll(&mut self, key: &str, view: Rect, content: f32) -> f32 {
        let k = id(key);
        let max = (content - view.h).max(0.0);
        let mut to = self.ease.get(&(k ^ 9)).map_or(0.0, |e| e.x);
        if self.pointed(view) && self.wheel != 0.0 {
            to -= self.wheel * 96.0;
        }
        to = to.clamp(0.0, max);
        self.ease.insert(k ^ 9, Ease { x: to, v: 0.0 });
        let at = self.ease(k, to);
        self.listed = Some((k, view, at));
        if max > 0.0 {
            let h = (view.h * view.h / content).max(30.0);
            let y = view.y + (view.h - h) * (at / max).clamp(0.0, 1.0);
            self.fill(r(view.x + view.w - 6.0, y, 4.0, h), 2.0, [self.theme.soft[0], self.theme.soft[1], self.theme.soft[2], 0.45]);
        }
        at
    }
}

/// Apple's font where the player has it installed. It is never shipped: everyone else gets Inter, which is.
#[cfg(windows)]
fn fonts(dw: &IDWriteFactory5) -> Result<(Option<IDWriteFontCollection>, HSTRING, HSTRING)> {
    unsafe {
        let mut system = None;
        dw.GetSystemFontCollection(false, &mut system, false)?;
        let has = |n: &str| {
            let (mut i, mut found) = (0, BOOL(0));
            system.as_ref().is_some_and(|s| s.FindFamilyName(&HSTRING::from(n), &mut i, &mut found).is_ok() && found.as_bool())
        };
        if has("SF Pro Text") && has("SF Pro Display") && std::env::var_os("OVERGROVE_INTER").is_none() {
            return Ok((None, "SF Pro Text".into(), "SF Pro Display".into()));
        }
        let loader = dw.CreateInMemoryFontFileLoader()?;
        dw.RegisterFontFileLoader(&loader)?;
        let set = dw.CreateFontSetBuilder()?;
        for f in [&include_bytes!("../assets/fonts/Inter-Regular.ttf")[..], &include_bytes!("../assets/fonts/Inter-SemiBold.ttf")[..]] {
            let file = loader.CreateInMemoryFontFileReference(dw, f.as_ptr() as _, f.len() as u32, None)?;
            set.AddFontFile(&file)?;
        }
        let c = dw.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?;
        Ok((Some(c.cast()?), "Inter".into(), "Inter".into()))
    }
}

/// Absolute M L H V C A Z, with spaces between numbers.
#[cfg(windows)]
fn geometry(f: &ID2D1Factory, d: &str, filled: bool) -> Result<ID2D1PathGeometry> {
    unsafe {
        let g = f.CreatePathGeometry()?;
        let s = g.Open()?;
        s.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
        let (mut at, mut open) = ([0.0f32; 2], false);
        let mut parts = d.split_inclusive(|c: char| c == ' ').map(str::trim).filter(|p| !p.is_empty()).peekable();
        let mut cmd = ' ';
        while let Some(p) = parts.next() {
            let first = p.chars().next().unwrap();
            let mut nums = Vec::new();
            if first.is_ascii_alphabetic() {
                cmd = first;
                if p.len() > 1 {
                    nums.push(p[1..].parse::<f32>().unwrap_or(0.0));
                }
            } else {
                nums.push(p.parse().unwrap_or(0.0));
            }
            let need = match cmd { 'M' | 'L' => 2, 'H' | 'V' => 1, 'C' => 6, 'A' => 7, _ => 0 };
            while nums.len() < need {
                nums.push(parts.next().and_then(|n| n.parse().ok()).unwrap_or(0.0));
            }
            match cmd {
                'M' => {
                    if open {
                        s.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    at = [nums[0], nums[1]];
                    s.BeginFigure(v2(at[0], at[1]), if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
                    open = true;
                }
                'L' => at = [nums[0], nums[1]],
                'H' => at[0] = nums[0],
                'V' => at[1] = nums[0],
                'C' => {
                    at = [nums[4], nums[5]];
                    s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v2(nums[0], nums[1]), point2: v2(nums[2], nums[3]), point3: v2(at[0], at[1]) });
                }
                'A' => {
                    at = [nums[5], nums[6]];
                    s.AddArc(&D2D1_ARC_SEGMENT { point: v2(at[0], at[1]), size: D2D_SIZE_F { width: nums[0], height: nums[1] }, rotationAngle: nums[2], sweepDirection: if nums[4] > 0.5 { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, arcSize: if nums[3] > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
                }
                _ => {
                    s.EndFigure(D2D1_FIGURE_END_CLOSED);
                    open = false;
                }
            }
            if matches!(cmd, 'L' | 'H' | 'V') {
                s.AddLine(v2(at[0], at[1]));
            }
        }
        if open {
            s.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        s.Close()?;
        Ok(g)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn any_accent_can_be_read() {
        assert_eq!((colour(" #1e7A3e "), colour("#12345"), colour("+12345"), colour("forest")), (Some([0x1e, 0x7a, 0x3e]), None, None, None));
        for dark in [false, true] {
            for c in ["#FFFFFF", "#000000", "#FFD400", "#00FFAA", "#808080", "#1B2236", "#0000FF", "#FF0000"] {
                let t = theme_for(dark, c);
                assert!(contrast(t.leaf, t.on_leaf) >= 3.0 && contrast(t.leaf_hover, t.on_leaf) >= 3.0, "{c}: words on it");
                assert!(contrast(t.leaf_ink, t.panel) >= 3.0 && contrast(t.leaf, t.panel) >= 1.3, "{c}: on the panel");
            }
            assert_eq!(theme_for(dark, "#oops").leaf, theme_for(dark, "forest").leaf);
        }
    }
}
