//! The Overgrove client where it can be seen: its tab, the question on Home, and the safe start after a crash.
use crate::lang::tf;
use super::{manage::Tab, *};
use crate::client;

/// `sought` is in small letters; the words may be English or translated.
fn holds(s: &str, sought: &str) -> bool {
    s.to_lowercase().contains(sought) || crate::lang::t(s).to_lowercase().contains(sought)
}
pub(super) fn pack_holds(p: &crate::packs::Pack, sought: &str) -> bool {
    holds(&p.name, sought) || holds(&p.about, sought) || p.mods.iter().any(|m| holds(&m.name, sought))
}

#[derive(Default)]
pub struct State {
    /// The instance whose config was read, and what it said. None there: the file can't be read.
    of: String,
    config: Option<serde_json::Value>,
    running: bool,
    find: Field,
    /// 0 is all, then the categories.
    pub(super) category: usize,
    /// Games that got as far as Java, so a crash there counts.
    pub spawned: std::collections::HashSet<String>,
    pub(super) packs: super::packs::Shown,
}

impl App {
    pub(super) fn read_client(&mut self, id: &str) {
        self.client.config = client::config(&self.store.game_dir(id));
        self.client.of = id.into();
    }

    pub(super) fn switch_client(&mut self, id: &str, on: bool) {
        let game = self.store.game_dir(id);
        if let Err(e) = if on { client::turn_on(&game) } else { client::turn_off(&game) } {
            self.say(tf!("Couldn't change the Overgrove client: {0}", e));
        }
        self.notes.seen.asked.insert(id.into());
        // A crash is about the client as it was.
        self.notes.seen.crashed.remove(id);
        self.save_seen();
        self.reload_items();
    }

    pub(super) fn client_tab(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let game = self.store.game_dir(&i.id);
        let running = self.running(&i.id);
        // The game writes the file too.
        if self.client.of != i.id || self.client.running != running {
            self.read_client(&i.id);
            self.client.running = running;
        }
        let on = client::is_on(&game);
        let (x, w) = (v.x, v.w - 10.0);
        // The client is for one version; the packs are for any Fabric instance.
        if !client::fits(i) {
            let h = u.block("The Overgrove client is for Fabric 26.4.1. Mod packs work on any Fabric version.", x + 12.0, v.y, w - 24.0, 14.0, false, t.soft) + 10.0;
            u.text("Mod packs", x + 12.0, v.y + h, w, 15.0, true, t.ink);
            return self.packs_list(u, r(v.x, v.y + h + 28.0, v.w, (v.h - h - 28.0).max(0.0)), i, "");
        }
        let packs = self.client.category == client::features().categories.len() + 1;
        let mut y = v.y;
        let mut flip = None;
        if on {
            if u.switch("client main", r(x, y, w, 56.0), "Overgrove client", "Extra screen info and comforts in the game. Right Shift opens its menu there.", on) && !self.in_use(&i.id) {
                flip = Some(false);
            }
        } else {
            let label = "Turn on the Overgrove client";
            let bw = u.button_width(label, false, false).min(w - 12.0);
            if u.button("client main", r(x + 6.0, y + 6.0, bw, 44.0), Kind::Primary, None, label, "", !running) && !self.in_use(&i.id) {
                flip = Some(true);
            }
        }
        if let Some(on) = flip {
            self.switch_client(&i.id, on);
        }
        y += 60.0;
        let readable = self.client.config.is_some();
        if running {
            y += u.block("This game is running, so these switches are locked. Change them in the game with Right Shift.", x + 12.0, y, w - 24.0, 14.0, false, t.bad) + 8.0;
        } else if !readable {
            y += u.block("The client's settings file in this instance can't be read, so it is left alone.", x + 12.0, y, w - 24.0, 14.0, false, t.bad) + 8.0;
        }
        u.field("client find", r(x + 6.0, y, w - 12.0, 40.0), &mut self.client.find, "Search features", Some("search"));
        y += 48.0;
        let all = client::features();
        let mut bx = x + 6.0;
        for (n, name) in std::iter::once("All").chain(all.categories.iter().map(String::as_str)).chain(std::iter::once("Mod packs")).enumerate() {
            let bw = u.measure(name, 15.0, true) + 24.0;
            if bx + bw > x + w {
                (bx, y) = (x + 6.0, y + 40.0);
            }
            if self.choice(u, name, r(bx, y, bw, 36.0), self.client.category == n) {
                self.client.category = n;
                u.scroll_to("client list", 0.0);
            }
            bx += bw + 2.0;
        }
        y += 44.0;
        let sought = self.client.find.text.to_lowercase();
        if packs {
            return self.packs_list(u, r(v.x, y, v.w, (v.y + v.h - y).max(0.0)), i, &sought);
        }
        let category = self.client.category.checked_sub(1).and_then(|n| all.categories.get(n));
        let has = |s: &str| holds(s, &sought);
        let shown: Vec<&client::Feature> = all.features.iter().filter(|f| category.is_none_or(|c| f.category == *c) && (has(&f.name) || has(&f.about))).collect();
        let list = r(v.x, y, v.w, (v.y + v.h - y).max(0.0));
        const ROW: f32 = 56.0;
        // A search through everything finds mod packs too.
        let found: Vec<&crate::packs::Pack> = crate::packs::list().iter().filter(|p| self.client.category == 0 && !sought.is_empty() && pack_holds(p, &sought)).collect();
        let off = u.scroll("client list", list, (shown.len() + found.len()) as f32 * ROW);
        u.clip_to(Some(list));
        if shown.is_empty() && found.is_empty() {
            u.text("Nothing found.", x + 12.0, y + 10.0, w, 15.0, false, t.soft);
        }
        let mut changed = None;
        let was = (u.live, u.alpha);
        for (n, f) in shown.iter().enumerate() {
            let b = r(x, y - off + n as f32 * ROW, w, ROW);
            let on = self.client.config.as_ref().is_some_and(|c| client::enabled(c, f));
            if !on || running || !readable {
                (u.live, u.alpha) = (false, was.1 * 0.55);
            }
            if u.switch(&format!("client {}", f.id), b, &f.name, &crate::lang::t(&f.about), on) {
                changed = Some((f.id.clone(), !on));
            }
        }
        (u.live, u.alpha) = was;
        for (n, p) in found.iter().enumerate() {
            let y = y - off + (shown.len() + n) as f32 * ROW;
            let bw = u.button_width("Show mods", false, false);
            u.text(&p.name, x + 12.0, y + 8.0, w - bw - 30.0, 15.0, true, t.ink);
            u.text("Mod packs", x + 12.0, y + 31.0, w - bw - 30.0, 12.5, false, t.soft);
            let key = format!("found pack {}", p.id);
            if u.button(&key, r(x + w - bw - 8.0, y + 11.0, bw, 34.0), Kind::Quiet, None, "Show mods", "", true) {
                self.client.category = all.categories.len() + 1;
                self.client.packs.open = Some(p.id.clone());
                u.scroll_to("pack list", 0.0);
            }
            u.named(id(&key), &format!("{}: {}", crate::lang::t("Show mods"), crate::lang::t(&p.name)));
        }
        u.clip_to(None);
        if let Some((feature, on)) = changed {
            if let Err(e) = client::set_enabled(&game, &feature, on) {
                self.say(tf!("Couldn't change the Overgrove client: {0}", e));
            }
            self.read_client(&i.id);
        }
    }

    /// Asked once for each instance that can use it.
    pub(super) fn client_card(&mut self, u: &mut Ui) {
        let Some(i) = self.current() else { return };
        if self.launch.is_some() || self.running(&i.id) || !client::fits(i) || self.notes.seen.asked.contains(&i.id) {
            return;
        }
        let id = i.id.clone();
        if client::is_on(&self.store.game_dir(&id)) {
            return;
        }
        let t = u.theme;
        let words = tf!("{0} can use the Overgrove client: FPS, keys, coordinates, zoom and more in the game.", i.name);
        let (yw, nw) = (u.button_width("Turn on", false, false), u.button_width("No thanks", false, false));
        let pw = 340.0f32.max(yw + nw + 44.0);
        let th = u.block_height(&words, pw - 36.0, 14.0, false);
        let p = r(u.size[0] - pw - 20.0, 92.0 - up(), pw, th + 98.0);
        u.panel(p, 18.0);
        u.text("Try the Overgrove client?", p.x + 18.0, p.y + 14.0, pw - 36.0, 16.0, true, t.ink);
        u.block(&words, p.x + 18.0, p.y + 40.0, pw - 36.0, 14.0, false, t.soft);
        let by = p.y + p.h - 50.0;
        if u.button("client yes", r(p.x + 16.0, by, yw, 40.0), Kind::Primary, None, "Turn on", "", true) {
            self.switch_client(&id, true);
        }
        if u.button("client no", r(p.x + 24.0 + yw, by, nw, 40.0), Kind::Ghost, None, "No thanks", "", true) {
            self.notes.seen.asked.insert(id);
            self.save_seen();
        }
    }

    pub(super) fn open_client(&mut self, u: &mut Ui, id: &str) {
        self.show_instance(u, Some(id.into()), Tab::Client);
    }

    /// True when it asked first whether to start without the client.
    pub(super) fn ask_safe_start(&mut self, id: &str, join: &Option<String>) -> bool {
        let ask = self.notes.seen.crashed.contains(id) && client::is_on(&self.store.game_dir(id));
        if ask {
            self.open(Sheet::SafeStart(id.into(), join.clone()));
        }
        ask
    }

    pub(super) fn safe_start_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32, id: String, join: Option<String>) {
        u.block("The last start with the Overgrove client crashed. You can start once without it. It comes back after that game.", x, y, iw, 15.0, false, u.theme.soft);
        let without = u.button("safe without", r(x, foot - 56.0, iw, 48.0), Kind::Primary, None, "Start without the client", "", true);
        let with = u.button("safe with", r(x, foot, iw, 48.0), Kind::Ghost, None, "Start with the client", "", true);
        if without || with {
            self.sheet = None;
            self.notes.seen.crashed.remove(&id);
            if without && client::turn_off(&self.store.game_dir(&id)).is_ok() {
                self.notes.seen.without.insert(id.clone());
            }
            self.save_seen();
            self.start(&id, join);
        }
    }

    /// A game ended. Did the client's start crash?
    pub(super) fn client_after(&mut self, id: &str, crashed: bool) {
        if !self.client.spawned.remove(id) || !client::is_on(&self.store.game_dir(id)) {
            return;
        }
        let changed = if crashed { self.notes.seen.crashed.insert(id.into()) } else { self.notes.seen.crashed.remove(id) };
        if changed {
            self.save_seen();
        }
    }

    /// Puts the jar back after a start without it.
    pub(super) fn client_back(&mut self) {
        if self.notes.seen.without.is_empty() {
            return;
        }
        let done: Vec<String> = self.notes.seen.without.iter().filter(|id| !self.running(id)).cloned().collect();
        if done.is_empty() {
            return;
        }
        for id in done {
            if self.store.instances.iter().any(|i| i.id == id) {
                let _ = client::turn_on(&self.store.game_dir(&id));
            }
            self.notes.seen.without.remove(&id);
        }
        self.save_seen();
        self.reload_items();
    }
}
