//! "Compare settings": what differs between two instances, in plain words, and taking single settings over.
use crate::lang::tf;
use super::*;
use overgrove_core::{Difference, compare, copy_settings};

#[derive(Default)]
pub struct Compare {
    a: String,
    b: String,
    /// The settings in options.txt that differ; None while the files are read.
    rows: Option<Vec<Difference>>,
    find: Field,
    /// How tall the sheet wants to be for its rows.
    pub(super) tall: f32,
}

const GROUPS: [&str; 4] = ["Controls and keys", "Video", "Sound", "Other"];
const VIDEO: &[&str] = &["ao", "attackIndicator", "biomeBlendRadius", "bobView", "chunkSectionFadeInTime", "cloudRange", "cutoutLeaves", "enableVsync", "entityDistanceScaling", "entityShadows", "fancyGraphics", "fov", "fovEffectScale", "fullscreen", "gamma", "graphicsMode", "graphicsPreset", "guiScale", "improvedTransparency", "maxAnisotropyBit", "maxFps", "menuBackgroundBlurriness", "mipmapLevels", "particles", "prioritizeChunkUpdates", "renderClouds", "renderDistance", "screenEffectScale", "simulationDistance", "textureFiltering", "vignette", "weatherRadius"];
const CONTROLS: &[&str] = &["autoJump", "discrete_mouse_scroll", "invertXMouse", "invertYMouse", "mouseSensitivity", "mouseWheelSensitivity", "rawMouseInput", "sprintWindow", "toggleAttack", "toggleCrouch", "toggleSprint", "toggleUse"];
/// Settings and key bindings that have a better name than their own.
const NAMES: &[(&str, &str)] = &[
    ("launcher:memory", "Memory"),
    ("launcher:window", "Window size"),
    ("launcher:fullscreen", "Start in full screen"),
    ("key.forward", "Walk forward"),
    ("key.back", "Walk backwards"),
    ("key.left", "Strafe left"),
    ("key.right", "Strafe right"),
    ("key.jump", "Jump"),
    ("key.sneak", "Sneak"),
    ("key.sprint", "Sprint"),
    ("key.attack", "Attack"),
    ("key.use", "Use item"),
    ("key.drop", "Drop item"),
    ("key.inventory", "Inventory"),
    ("key.chat", "Open chat"),
    ("key.playerlist", "Player list"),
    ("key.pickItem", "Pick block"),
    ("key.swapOffhand", "Swap hands"),
    ("key.togglePerspective", "Change view"),
    ("key.screenshot", "Take screenshot"),
    ("autoJump", "Auto-jump"),
    ("mouseSensitivity", "Mouse sensitivity"),
    ("invertYMouse", "Invert mouse"),
    ("toggleCrouch", "Toggle sneak"),
    ("toggleSprint", "Toggle sprint"),
    ("renderDistance", "Render distance"),
    ("simulationDistance", "Simulation distance"),
    ("maxFps", "Frame rate limit"),
    ("enableVsync", "VSync"),
    ("fov", "Field of view"),
    ("gamma", "Brightness"),
    ("guiScale", "Interface size"),
    ("fullscreen", "Full screen"),
    ("bobView", "View bobbing"),
    ("particles", "Particles"),
    ("renderClouds", "Clouds"),
    ("entityShadows", "Entity shadows"),
    ("soundCategory_master", "Master volume"),
    ("soundCategory_music", "Music"),
    ("soundCategory_record", "Jukebox and note blocks"),
    ("soundCategory_weather", "Weather"),
    ("soundCategory_block", "Blocks"),
    ("soundCategory_hostile", "Hostile creatures"),
    ("soundCategory_neutral", "Friendly creatures"),
    ("soundCategory_player", "Players"),
    ("soundCategory_ambient", "Ambient sounds"),
    ("soundCategory_voice", "Voice and speech"),
    ("lang", "Language"),
    ("chatVisibility", "Chat"),
    ("showSubtitles", "Subtitles"),
];

/// "chatLineSpacing" as "Chat line spacing".
fn tidy(key: &str) -> String {
    let key = key.trim_start_matches("key_").trim_start_matches("key.").trim_start_matches("soundCategory_");
    let mut out = String::new();
    let mut before = ' ';
    for c in key.chars() {
        let split = c == '_' || c == '.' || c.is_uppercase() && before.is_lowercase();
        if split && !out.ends_with(' ') {
            out.push(' ');
        }
        if c != '_' && c != '.' {
            if out.is_empty() { out.extend(c.to_uppercase()) } else { out.extend(c.to_lowercase()) }
        }
        before = c;
    }
    out
}

fn name(key: &str) -> String {
    let bare = key.strip_prefix("key_").unwrap_or(key);
    if let Some(n) = bare.strip_prefix("key.hotbar.") {
        return tf!("Hotbar slot {0}", n);
    }
    NAMES.iter().find(|n| n.0 == bare).map_or_else(|| tidy(key), |n| crate::lang::t(n.1).into_owned())
}

fn group(key: &str) -> usize {
    if key.starts_with("key_") || CONTROLS.contains(&key) {
        0
    } else if VIDEO.contains(&key) {
        1
    } else if key.starts_with("soundCategory_") {
        2
    } else {
        3
    }
}

/// A key as Minecraft writes it: "key.keyboard.left.shift", or a number before 1.13.
fn key_name(v: &str) -> String {
    // Forge adds a held key after a colon.
    let v = v.split(':').next().unwrap_or(v);
    let t = |s: &str| crate::lang::t(s).into_owned();
    if let Ok(n) = v.parse::<i32>() {
        const ROWS: [(i32, &str); 4] = [(2, "1234567890"), (16, "QWERTYUIOP"), (30, "ASDFGHJKL"), (44, "ZXCVBNM")];
        if let Some(c) = ROWS.iter().find_map(|r| usize::try_from(n - r.0).ok().and_then(|at| r.1.chars().nth(at))) {
            return c.to_string();
        }
        return match n {
            -100 => t("Left mouse button"),
            -99 => t("Right mouse button"),
            -98 => t("Middle mouse button"),
            -97..=-85 => tf!("Mouse {0}", n + 101),
            0 => t("Not set"),
            1 => "Escape".into(),
            15 => "Tab".into(),
            28 => "Enter".into(),
            29 => t("Left Control"),
            42 => t("Left Shift"),
            54 => t("Right Shift"),
            56 => t("Left Alt"),
            57 => t("Space"),
            58 => "Caps Lock".into(),
            59..=68 => format!("F{}", n - 58),
            87 | 88 => format!("F{}", n - 76),
            157 => t("Right Control"),
            184 => t("Right Alt"),
            200 => t("Up arrow"),
            203 => t("Left arrow"),
            205 => t("Right arrow"),
            208 => t("Down arrow"),
            _ => tf!("Key {0}", n),
        };
    }
    if let Some(b) = v.strip_prefix("key.mouse.") {
        return match b {
            "left" => t("Left mouse button"),
            "right" => t("Right mouse button"),
            "middle" => t("Middle mouse button"),
            n => tf!("Mouse {0}", n),
        };
    }
    match v.strip_prefix("key.keyboard.").unwrap_or(v) {
        "unknown" => t("Not set"),
        "space" => t("Space"),
        "left.shift" => t("Left Shift"),
        "right.shift" => t("Right Shift"),
        "left.control" => t("Left Control"),
        "right.control" => t("Right Control"),
        "left.alt" => t("Left Alt"),
        "right.alt" => t("Right Alt"),
        "up" => t("Up arrow"),
        "down" => t("Down arrow"),
        "left" => t("Left arrow"),
        "right" => t("Right arrow"),
        k => k.split('.').map(|w| w[..w.len().min(1)].to_uppercase() + &w[w.len().min(1)..]).collect::<Vec<_>>().join(" "),
    }
}

/// A value in plain words.
fn value(key: &str, v: Option<&str>) -> String {
    let t = |s: &str| crate::lang::t(s).into_owned();
    let Some(v) = v else { return t("Not in this version") };
    if key.starts_with("key_") {
        return key_name(v);
    }
    let number = v.parse::<f64>().ok();
    match (v, number) {
        ("true", _) => t("On"),
        ("false", _) => t("Off"),
        (_, Some(n)) if key.starts_with("soundCategory_") || key == "gamma" => format!("{}%", (n * 100.0).round()),
        (_, Some(n)) if key == "mouseSensitivity" => format!("{}%", (n * 200.0).round()),
        // Kept as a step from the usual 70 degrees.
        (_, Some(n)) if key == "fov" && (-1.0..=1.0).contains(&n) => format!("{}°", (70.0 + 40.0 * n).round()),
        (_, Some(n)) if key == "maxFps" && n >= 260.0 => t("Unlimited"),
        _ => v.to_string(),
    }
}

/// What the launcher keeps for each instance, where the two differ.
fn launcher_rows(a: &Instance, b: &Instance) -> Vec<Difference> {
    let memory = |i: &Instance| i.memory_mb.map_or_else(|| crate::lang::t("As in Settings").into_owned(), |m| format!("{:.1} GB", m as f32 / 1024.0));
    let window = |i: &Instance| i.window.map_or_else(|| crate::lang::t("Default").into_owned(), |w| format!("{} x {}", w[0], w[1]));
    let full = |i: &Instance| i.fullscreen.to_string();
    [("launcher:memory", memory(a), memory(b)), ("launcher:window", window(a), window(b)), ("launcher:fullscreen", full(a), full(b))]
        .into_iter()
        .filter(|r| r.1 != r.2)
        .map(|r| Difference { key: r.0.into(), a: Some(r.1), b: Some(r.2) })
        .collect()
}

impl App {
    /// Instances whose settings can be compared and copied: not Bedrock, last played first.
    pub(super) fn settings_instances(&self) -> Vec<(String, String)> {
        let mut all: Vec<&Instance> = self.store.instances.iter().filter(|i| i.loader != Loader::Bedrock).collect();
        all.sort_by_key(|i| std::cmp::Reverse(i.last_played));
        all.into_iter().map(|i| (i.id.clone(), format!("{} ({})", i.name, i.version))).collect()
    }

    pub(super) fn open_compare(&mut self, a: &str, b: Option<&str>) {
        let others = self.settings_instances();
        let Some(b) = b.map(str::to_string).or_else(|| others.iter().find(|o| o.0 != a).map(|o| o.0.clone())) else { return self.say("There is only one instance. Make another, then copy to it.") };
        self.compare = Compare { a: a.into(), b, ..Default::default() };
        self.open(Sheet::Compare);
        self.read_compare();
    }

    fn read_compare(&mut self) {
        let pair = (self.compare.a.clone(), self.compare.b.clone());
        self.compare.rows = None;
        let (a, b) = pair.clone();
        self.later(move || compare(&Store::open(), &a, &b), move |app, rows| {
            if (app.compare.a.as_str(), app.compare.b.as_str()) == (pair.0.as_str(), pair.1.as_str()) {
                app.compare.rows = Some(rows);
            }
        });
    }

    /// Gives `keys` of one instance to the other: from A to B, or the other way round.
    fn take_settings(&mut self, keys: Vec<String>, from_a: bool) {
        let (from, to) = if from_a { (self.compare.a.clone(), self.compare.b.clone()) } else { (self.compare.b.clone(), self.compare.a.clone()) };
        if self.in_use(&from) || self.in_use(&to) {
            return;
        }
        let (launcher, options): (Vec<String>, Vec<String>) = keys.into_iter().partition(|k| k.starts_with("launcher:"));
        if let Some(of) = self.store.instances.iter().find(|i| i.id == from).cloned()
            && let Some(mut new) = self.store.instances.iter().find(|i| i.id == to).cloned()
            && !launcher.is_empty()
        {
            for k in &launcher {
                match k.as_str() {
                    "launcher:memory" => new.memory_mb = of.memory_mb,
                    "launcher:window" => new.window = of.window,
                    _ => new.fullscreen = of.fullscreen,
                }
            }
            if let Err(e) = self.store.save_instance(&new) {
                self.say(e);
            }
            if let Some(i) = self.store.instances.iter_mut().find(|i| i.id == to) {
                *i = new;
            }
        }
        if options.is_empty() {
            return;
        }
        self.later(move || copy_settings(&Store::open(), &from, &to, &options), |app, done| {
            if let Err(e) = done {
                app.say(e);
            }
            app.read_compare();
        });
    }

    pub(super) fn compare_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let all = self.settings_instances();
        let names: Vec<String> = all.iter().map(|i| i.1.clone()).collect();
        let at = |id: &str| all.iter().position(|i| i.0 == id);
        let (Some(a), Some(b)) = (at(&self.compare.a), at(&self.compare.b)) else {
            self.sheet = None;
            return;
        };
        let half = (iw - 56.0) / 2.0;
        u.text("A", x, y, half, 13.0, true, t.soft);
        u.text("B", x + half + 56.0, y, half, 13.0, true, t.soft);
        let mut pair = None;
        if let Some(n) = self.dropdown(u, "compare a", r(x, y + 20.0, half, 44.0), "A", &names, a) {
            pair = Some((all[n].0.clone(), self.compare.b.clone()));
        }
        if let Some(n) = self.dropdown(u, "compare b", r(x + half + 56.0, y + 20.0, half, 44.0), "B", &names, b) {
            pair = Some((self.compare.a.clone(), all[n].0.clone()));
        }
        if u.button("compare swap", r(x + half + 6.0, y + 20.0, 44.0, 44.0), Kind::Quiet, Some("swap"), "", "Swap A and B", true) {
            pair = Some((self.compare.b.clone(), self.compare.a.clone()));
        }
        if let Some((a, b)) = pair {
            (self.compare.a, self.compare.b) = (a, b);
            u.scroll_to("compare list", 0.0);
            return self.read_compare();
        }
        let mut rows = launcher_rows(&self.store.instances.iter().find(|i| i.id == self.compare.a).cloned().unwrap_or_else(|| self.store.instances[0].clone()), &self.store.instances.iter().find(|i| i.id == self.compare.b).cloned().unwrap_or_else(|| self.store.instances[0].clone()));
        let ready = self.compare.rows.is_some() && a != b;
        if a != b {
            rows.extend(self.compare.rows.clone().unwrap_or_default());
        }
        let head = match rows.len() {
            _ if !ready && a != b => "Reading the settings".to_string(),
            0 => "No differences".into(),
            1 => "1 setting is different".into(),
            n => tf!("{0} settings are different", n),
        };
        u.text(&head, x, y + 76.0, iw, 15.0, true, t.ink);
        u.field("compare find", r(x, y + 100.0, iw, 40.0), &mut self.compare.find, "Search settings", Some("search"));
        let sought = self.compare.find.text.to_lowercase();
        let mut shown: Vec<(usize, String, &Difference)> = rows.iter().map(|d| (group(&d.key), name(&d.key), d)).filter(|r| r.1.to_lowercase().contains(&sought)).collect();
        shown.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        const ROW: f32 = 50.0;
        const HEAD: f32 = 28.0;
        let heads = (0..GROUPS.len()).filter(|g| shown.iter().any(|r| r.0 == *g)).count();
        // By all the rows, so that a search doesn't make the sheet jump.
        let groups = (0..GROUPS.len()).filter(|g| rows.iter().any(|d| group(&d.key) == *g)).count();
        self.compare.tall = rows.len().max(3) as f32 * ROW + groups as f32 * HEAD + 302.0;
        let v = r(x - 12.0, y + 150.0, iw + 24.0, (foot - y - 162.0).max(0.0));
        let off = u.scroll("compare list", v, shown.len() as f32 * ROW + heads as f32 * HEAD);
        u.clip_to(Some(v));
        let (ua, ub) = (u.button_width("Use A's", false, false), u.button_width("Use B's", false, false));
        let bw = ua.max(ub).min(iw * 0.24);
        let mut line = v.y - off;
        let mut last = usize::MAX;
        let mut take = None;
        for (g, words, d) in &shown {
            if *g != last {
                last = *g;
                u.text(GROUPS[last], x, line + 7.0, iw, 12.5, true, t.soft);
                line += HEAD;
            }
            if line + ROW > v.y && line < v.y + v.h {
                u.text(words, x, line + 6.0, iw - 2.0 * bw - 20.0, 14.0, true, t.ink);
            }
            let show = |v: &Option<String>| if d.key.starts_with("launcher:") && d.key != "launcher:fullscreen" { v.clone().unwrap_or_default() } else { value(&d.key, v.as_deref()) };
            let (va, vb) = (show(&d.a), show(&d.b));
            u.text(&va, x, line + 29.0, half, 13.0, false, t.soft);
            u.text(&vb, x + half + 56.0, line + 29.0, half, 13.0, false, t.soft);
            let bx = x + iw - 2.0 * bw - 8.0;
            // The buttons show where the mouse or the keyboard is.
            let row = r(x - 12.0, line, iw + 24.0, ROW);
            let mouse = u.mouse;
            let over = mouse[0] >= row.x && mouse[0] < row.x + row.w && mouse[1] >= row.y.max(v.y) && mouse[1] < (row.y + row.h).min(v.y + v.h);
            let seen = over || ["Use A's", "Use B's"].iter().any(|l| u.focus == Some(id(&format!("{l} {}", d.key))));
            for (from_a, at, label, has) in [(true, bx, "Use A's", d.a.is_some()), (false, bx + bw + 8.0, "Use B's", d.b.is_some())] {
                let key = format!("{label} {}", d.key);
                let alpha = u.alpha;
                if !seen {
                    u.alpha = 0.0;
                }
                if u.button(&key, r(at, line + 2.0, bw, 28.0), Kind::Quiet, None, label, "", has) {
                    take = Some((vec![d.key.clone()], from_a));
                }
                u.alpha = alpha;
                u.named(id(&key), &format!("{}: {words}", crate::lang::t(label)));
            }
            line += ROW;
        }
        u.clip_to(None);
        let half = (iw - 8.0) / 2.0;
        for (from_a, key, at, label) in [(true, "all a", x, "Use all of A"), (false, "all b", x + half + 8.0, "Use all of B")] {
            if u.button(key, r(at, foot, half, 48.0), Kind::Quiet, None, label, "", ready && !rows.is_empty()) {
                take = Some((rows.iter().filter(|d| if from_a { d.a.is_some() } else { d.b.is_some() }).map(|d| d.key.clone()).collect(), from_a));
            }
        }
        if let Some((keys, from_a)) = take {
            self.take_settings(keys, from_a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_names_are_plain_words() {
        assert_eq!(value("key_key.sneak", Some("key.keyboard.left.shift")), "Left Shift");
        assert_eq!(value("key_key.use", Some("key.mouse.4")), "Mouse 4");
        assert_eq!((key_name("-97"), key_name("17"), key_name("key.keyboard.page.up:SHIFT")), ("Mouse 4".into(), "W".into(), "Page Up".into()));
        assert_eq!(value("autoJump", Some("false")), "Off");
        assert_eq!(value("soundCategory_music", Some("0.25")), "25%");
        assert_eq!(value("maxFps", Some("260")), "Unlimited");
        assert_eq!(value("fov", Some("0.5")), "90°");
        assert_eq!(value("chatLineSpacing", None), "Not in this version");
        assert_eq!(name("chatLineSpacing"), "Chat line spacing");
        assert_eq!((name("key_key.sneak"), name("key_key.hotbar.3"), name("key_of.zoom")), ("Sneak".into(), "Hotbar slot 3".into(), "Of zoom".into()));
    }
}
