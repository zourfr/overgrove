//! The mod tools of an instance: earlier setups, what an update changes, groups, another Minecraft, the broken mod, share codes.
use super::*;
use crate::{
    modrinth::{Block, Kind as What, Lock},
    modset::{Hunt, Setup, Shared},
    scan::{self, Mark, Report},
};
use overgrove_core::ModList;
use std::collections::BTreeSet;

#[derive(Default)]
pub struct Mods {
    setups: Vec<Setup>,
    about: Option<Item>,
    words: Option<Result<Vec<Block>, String>>,
    list_name: Field,
    picks: BTreeSet<String>,
    ready: Option<Result<Vec<Item>, String>>,
    pub hunt: Option<Hunt>,
    /// Horizon instances whose mods were compared with its library.
    pub looked: BTreeSet<String>,
    /// What the malware check found for the mods of `marks_of`, by file.
    marks: std::collections::BTreeMap<String, Mark>,
    marks_of: String,
    scanning: bool,
    again: bool,
    /// Instances and the mods just switched off there: title and reason.
    off: Vec<(String, String, String)>,
    /// A dangerous mod the player wants on again.
    asking: Option<Item>,
    /// Instances whose unnamed mods Modrinth was asked about, once each time Overgrove runs.
    named: BTreeSet<String>,
}
const NO_PROMISE: &str = "Overgrove checks files, but can't promise that a mod is safe.";
fn scans(i: &Instance) -> bool {
    !matches!(i.loader, Loader::Horizon | Loader::Bedrock)
}
/// What a list remembers of a thing: its project, which outlives an update, or else its file.
fn mark(i: &Item) -> &str {
    if i.project.is_empty() { &i.file } else { &i.project }
}
pub fn place_of(s: &Store, i: &Instance) -> Place {
    Place { game: s.game_dir(&i.id), list: s.root.join("instances").join(&i.id).join("content.json"), lock: Lock::of(i) }
}
/// Draws a description. Gives back where it ends.
pub fn blocks(u: &mut Ui, all: &[Block], x: f32, top: f32, iw: f32, view: Rect) -> f32 {
    let t = u.theme;
    let mut y = top;
    for b in all {
        let (s, size, bold, dx) = match b { Block::Title(s) => (s, 18.0, true, 0.0), Block::Text(s) => (s, 15.0, false, 0.0), Block::Point(s) => (s, 15.0, false, 18.0) };
        if bold && y > top {
            y += 10.0;
        }
        let bh = u.block_height(s, iw - dx, size, bold);
        if y + bh > view.y && y < view.y + view.h {
            u.block(s, x + dx, y, iw - dx, size, bold, t.ink);
            if dx > 0.0 {
                u.fill(r(x + 4.0, y + 7.0, 5.0, 5.0), 2.5, t.soft);
            }
        }
        y += bh + if dx > 0.0 { 6.0 } else { 12.0 };
    }
    y
}
fn named(all: &[String]) -> String {
    match all.len() {
        0..=4 => all.join(", "),
        n => tf!("{0} and {1} more", all[..3].join(", "), n - 3),
    }
}

impl App {
    pub(super) fn open_mods(&mut self, s: &Sheet) {
        let Some(i) = self.current().cloned() else { return };
        match s {
            Sheet::Earlier => self.mods.setups = self.place(&i).setups(),
            Sheet::Changes => {
                self.mods.words = None;
                let Some(about) = self.mods.about.clone() else { return };
                let lock = Lock::of(&i);
                self.later(move || (about.version.clone(), crate::modset::changes(&about, &lock)), |a, (of, w)| {
                    if a.mods.about.as_ref().is_some_and(|i| i.version == of) {
                        a.mods.words = Some(w);
                    }
                });
            }
            Sheet::List(at) => {
                let l = at.and_then(|n| i.lists.get(n)).cloned();
                self.mods.list_name.set(l.as_ref().map_or("", |l| &l.name));
                self.mods.picks = l.map(|l| l.holds.into_iter().collect()).unwrap_or_default();
            }
            Sheet::Version(v) => {
                self.mods.ready = None;
                let mut place = self.place(&i);
                place.lock.mc = v.clone();
                let of = v.clone();
                if i.loader == Loader::Horizon || self.items.is_empty() {
                    self.mods.ready = Some(Ok(vec![]));
                    return;
                }
                self.later(move || place.check(), move |a, r| {
                    if a.sheet == Some(Sheet::Version(of)) {
                        a.mods.ready = Some(r);
                    }
                });
            }
            Sheet::Hunt => self.mods.hunt = self.place(&i).hunt(),
            _ => {}
        }
    }

    /* ---------- earlier setups ---------- */
    pub(super) fn earlier_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let Some(i) = self.current().cloned() else { return };
        let said = u.block("Overgrove remembers your mods, packs and shaders before every update. Going back leaves worlds and mod settings alone.", x, y, iw, 15.0, false, t.soft);
        let v = r(x - 12.0, y + said + 12.0, iw + 24.0, foot + 48.0 - y - said - 12.0);
        let all = std::mem::take(&mut self.mods.setups);
        if all.is_empty() {
            u.block("Nothing yet. The first one is made the next time you update something here.", x, v.y + 10.0, iw, 15.0, false, t.ink);
        }
        const ROW: f32 = 66.0;
        let off = u.scroll("earlier", v, all.len() as f32 * ROW);
        let mut go = None;
        u.clip_to(Some(v));
        for (n, s) in all.iter().enumerate() {
            let b = r(v.x, v.y + n as f32 * ROW - off, v.w - 8.0, ROW);
            let bw = u.button_width("Go back", true, false);
            u.text(&s.why, b.x + 12.0, b.y + 12.0, b.w - bw - 36.0, 16.0, true, t.ink);
            u.text(&format!("{}, {}, {} {}", manage::when(s.made()), count(s.count() as u64, "thing"), s.loader.label(), s.version), b.x + 12.0, b.y + 36.0, b.w - bw - 36.0, 13.0, false, t.soft);
            if u.button(&format!("setup {n}"), r(b.x + b.w - bw - 6.0, b.y + 12.0, bw, 42.0), Kind::Quiet, Some("undo"), "Go back", "", !self.busy("go back")) {
                go = Some(n);
            }
        }
        u.clip_to(None);
        if let Some(n) = go && !self.in_use(&i.id) {
            self.sheet = None;
            let (place, s) = (self.place(&i), all[n].clone());
            let (id, old) = (i.id.clone(), s.clone());
            self.job("go back", "Going back to the earlier setup", move |_| {
                place.keep(&i, "Before going back")?;
                place.go_back(&s)
            }, move |a, _| {
                if let Some(i) = a.store.instances.iter_mut().find(|i| i.id == id) {
                    (i.version, i.loader, i.loader_version) = (old.version.clone(), old.loader, old.loader_version.clone());
                    let i = i.clone();
                    if let Err(e) = a.store.save_instance(&i) {
                        a.say(e);
                        return;
                    }
                }
                a.manage.forget_checks();
                a.say(tf!("Your mods are back to {0}.", manage::when(old.made())));
            });
        }
        self.mods.setups = all;
    }

    /* ---------- what's new ---------- */
    pub(super) fn show_changes(&mut self, i: &Item) {
        self.mods.about = Some(i.clone());
        self.open(Sheet::Changes);
    }
    pub(super) fn changes_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let Some(i) = self.mods.about.clone() else { return };
        let to = i.newer.as_ref().map_or(String::new(), |v| v.version_number.clone());
        u.text(&i.title, x, y, iw, 15.0, true, t.ink);
        u.text(&tf!("You have {0}. The newest is {1}.", i.number, to), x, y + 22.0, iw, 14.0, false, t.soft);
        let v = r(x, y + 54.0, iw + 10.0, foot - y - 68.0);
        match &self.mods.words {
            None => u.text("Asking Modrinth", x, v.y + 6.0, iw, 15.0, false, t.soft),
            Some(Err(e)) => {
                u.block(e, x, v.y + 6.0, iw, 15.0, false, t.bad);
            }
            Some(Ok(all)) => {
                let tall = u.last_height("changes");
                let off = u.scroll("changes", v, tall);
                u.clip_to(Some(v));
                let top = v.y - off + 6.0;
                let end = blocks(u, all, x, top, iw - 8.0, v);
                u.clip_to(None);
                u.set_height("changes", end - top);
            }
        }
        if u.button("update this", r(x, foot, iw, 48.0), Kind::Primary, Some("sync"), &tf!("Update to {0}", to), "", !self.busy(&i.project)) {
            self.sheet = None;
            self.update(vec![i]);
        }
    }

    /* ---------- lists ---------- */
    /// A row of groups to switch together. Gives back how much room it took.
    pub(super) fn lists_row(&mut self, u: &mut Ui, x: f32, y: f32, w: f32, i: &Instance) -> f32 {
        let (mut px, mut py) = (x, y);
        for (n, l) in i.lists.iter().enumerate() {
            let its: Vec<&Item> = self.items.iter().filter(|i| l.holds.iter().any(|h| h == mark(i))).collect();
            let on = !its.is_empty() && its.iter().all(|i| !i.off);
            let label = format!("{}, {}", l.name, its.len());
            let cw = (u.measure(&label, 15.0, true) + 24.0).min(w - 40.0);
            if px > x && px + cw + 36.0 > x + w {
                (px, py) = (x, py + 38.0);
            }
            if self.choice(u, &label, r(px, py, cw, 32.0), on) && !its.is_empty() && !self.in_use(&i.id) {
                let holds = l.holds.clone();
                if let Err(e) = self.place(i).arrange(&|i| holds.iter().any(|h| h == mark(i)).then_some(!on)) {
                    self.say(e);
                }
                self.reload_items();
            }
            if u.button(&format!("edit list {n}"), r(px + cw + 2.0, py, 32.0, 32.0), Kind::Ghost, Some("edit"), "", &tf!("Change the list {0}", l.name), true) {
                self.open(Sheet::List(Some(n)));
            }
            px += cw + 40.0;
        }
        let bw = u.button_width("New list", true, false);
        if px > x && px + bw > x + w {
            (px, py) = (x, py + 38.0);
        }
        if u.button("new list", r(px, py, bw, 32.0), Kind::Quiet, Some("plus"), "New list", "Things you switch on and off together", true) {
            self.open(Sheet::List(None));
        }
        py + 40.0 - y
    }
    pub(super) fn list_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32, at: Option<usize>) {
        let t = u.theme;
        u.block("Choose what belongs together, such as everything for PvP. One click in Content then switches all of it.", x, y, iw, 15.0, false, t.soft);
        u.field("list name", r(x, y + 50.0, iw, 44.0), &mut self.mods.list_name, "Name, such as PvP or Building", None);
        const ROW: f32 = 44.0;
        let v = r(x - 12.0, y + 106.0, iw + 24.0, foot - y - 120.0);
        let items = self.items.clone();
        let off = u.scroll("list items", v, items.len() as f32 * ROW);
        u.clip_to(Some(v));
        for (n, i) in items.iter().enumerate().skip((off / ROW) as usize).take((v.h / ROW) as usize + 2) {
            let b = r(v.x, v.y + n as f32 * ROW - off, v.w - 8.0, ROW);
            let k = id(&format!("pick {}", i.file));
            let (hover, _, chosen) = u.hit(k, b);
            let on = self.mods.picks.contains(mark(i));
            if hover {
                u.fill(b, 12.0, t.sunk);
            }
            u.fill(r(b.x + 12.0, b.y + 11.0, 22.0, 22.0), 7.0, if on { t.leaf } else { t.hover });
            if on {
                u.icon("check", b.x + 15.0, b.y + 14.0, 16.0, t.on_leaf);
            }
            u.text(&i.title, b.x + 46.0, b.y + 12.0, b.w - 60.0, 15.0, on, t.ink);
            u.state(k, on);
            u.named(k, &i.title);
            u.focus_ring(k, b.grow(-3.0), 10.0);
            if chosen && !self.mods.picks.remove(mark(i)) {
                self.mods.picks.insert(mark(i).into());
            }
        }
        u.clip_to(None);
        let name = self.mods.list_name.text.trim().to_string();
        let ok = !name.is_empty() && !self.mods.picks.is_empty();
        let bw = if at.is_some() { iw - 116.0 } else { iw };
        if u.button("save list", r(x, foot, bw, 48.0), Kind::Primary, None, "Save", "", ok) {
            let new = ModList { name, holds: self.mods.picks.iter().cloned().collect() };
            self.record(|i| match at {
                Some(n) if n < i.lists.len() => i.lists[n] = new,
                _ => i.lists.push(new),
            });
            self.sheet = None;
        }
        if let Some(n) = at && u.button("forget list", r(x + iw - 106.0, foot, 106.0, 48.0), Kind::Quiet, None, "Remove", "", true) {
            self.record(|i| {
                if n < i.lists.len() {
                    i.lists.remove(n);
                }
            });
            self.sheet = None;
        }
    }

    /* ---------- another Minecraft ---------- */
    /// Every version there is, to change this instance to.
    pub(super) fn versions_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let Some(now) = self.current().map(|i| i.version.clone()) else { return };
        if let Some(to) = self.version_list(u, x, y, iw, foot + 48.0, Some(&now)).filter(|v| *v != now) {
            self.open(Sheet::Version(to));
        }
    }
    pub(super) fn version_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32, to: &str) {
        let t = u.theme;
        let Some(i) = self.current().cloned() else { return };
        let at = |v: &str| match &self.versions { Some(Ok(l)) => l.iter().position(|x| x.id == v), _ => None };
        // The list of versions runs from new to old.
        let older = at(to).zip(at(&i.version)).is_some_and(|(to, now)| to > now);
        let mut y = y + u.block(&tf!("{0} runs {1} now. Its mods and packs are updated for {2}, and those that aren't ready are switched off.", i.name, describe(&i), to), x, y, iw, 15.0, false, t.ink) + 10.0;
        let risk = if older { "Worlds you opened in a newer Minecraft can break in an older one." } else { "Worlds you open in the newer Minecraft can't go back to the old one." };
        y += u.block(risk, x, y, iw, 14.0, false, if older { t.bad } else { t.soft }) + 14.0;
        let ready = self.mods.ready.take();
        match &ready {
            None => u.text("Asking Modrinth which mods are ready", x, y, iw, 15.0, false, t.soft),
            Some(Err(e)) => {
                u.block(e, x, y, iw, 15.0, false, t.bad);
            }
            Some(Ok(all)) => {
                let late: Vec<&Item> = all.iter().filter(|i| i.kind == What::Mod && !i.fits && !i.off).collect();
                let mods = all.iter().filter(|i| i.kind == What::Mod && !i.off).count();
                let words = match (mods, late.len()) {
                    (0, _) => "There are no mods to move.".to_string(),
                    (n, 0) => format!("All {} are ready for {to}.", count(n as u64, "mod")),
                    (n, l) => format!("{} of {n} mods are ready. {}:", n - l, if l == 1 { "This one isn't".into() } else { format!("These {l} aren't") }),
                };
                u.text(&words, x, y, iw, 15.0, true, t.ink);
                let v = r(x, y + 26.0, iw + 10.0, foot - 74.0 - y - 26.0);
                const ROW: f32 = 28.0;
                let off = u.scroll("late", v, late.len() as f32 * ROW);
                u.clip_to(Some(v));
                for (n, i) in late.iter().enumerate().skip((off / ROW) as usize).take((v.h / ROW) as usize + 2) {
                    let why = if i.project.is_empty() { "added by hand, so Overgrove can't tell" } else { "nothing for this version yet" };
                    let ty = v.y + n as f32 * ROW - off + 4.0;
                    let tw = u.measure(&i.title, 14.0, true).min(iw * 0.55);
                    u.text(&i.title, x, ty, iw * 0.55, 14.0, true, t.ink);
                    u.text(why, x + tw + 10.0, ty, iw - tw - 20.0, 14.0, false, t.soft);
                }
                u.clip_to(None);
            }
        }
        let can = matches!(ready, Some(Ok(_))) && !self.busy("change version");
        self.mods.ready = ready;
        let keep = self.store.settings.back_up_first;
        if u.switch("back up first", r(x - 12.0, foot - 66.0, iw + 24.0, 56.0), "Back it up first", "Keeps a full copy, with its worlds, in the group Backups", keep) {
            self.store.settings.back_up_first = !keep;
            self.save();
        }
        let half = (iw - 8.0) / 2.0;
        if u.button("copy version", r(x, foot, half, 48.0), Kind::Quiet, Some("copy"), &tf!("New copy on {0}", to), "", can) {
            self.sheet = None;
            let (biome, to) = (self.free_biome(), to.to_string());
            self.job("change version", &tf!("Copying {0} to {1}", i.name, to), move |tick| {
                let mut s = Store::open();
                let mut n = duplicate(&mut s, &i.id, &format!("{} {to}", i.name), tick)?;
                (n.biome, n.version, n.loader_version) = (biome, to, None);
                match s.save_instance(&n).and_then(|()| place_of(&s, &n).move_over(tick)) {
                    Ok(late) => Ok((n, late)),
                    Err(e) => {
                        let _ = s.remove(&n.id);
                        Err(e)
                    }
                }
            }, |a, (n, late)| {
                let name = n.name.clone();
                a.welcome_in(n);
                if !late.is_empty() {
                    a.say(tf!("{0} is ready. Switched off because they aren't: {1}.", name, named(&late)));
                }
            });
            self.jobs.makes_instance("change version");
            return;
        }
        if u.button("move version", r(x + half + 8.0, foot, half, 48.0), Kind::Primary, None, &tf!("Change to {0}", to), "", can) && !self.in_use(&i.id) {
            self.sheet = None;
            let (to, id) = (to.to_string(), i.id.clone());
            let now = to.clone();
            self.job("change version", &tf!("Changing {0} to {1}", i.name, to), move |tick| {
                let mut s = Store::open();
                let copy = if keep {
                    let mut b = duplicate(&mut s, &i.id, &format!("{} (backup, {})", i.name, i.version), tick)?;
                    b.group = "Backups".into();
                    s.save_instance(&b)?;
                    Some(b)
                } else {
                    None
                };
                let mut place = place_of(&s, &i);
                place.keep(&i, &format!("Before changing to {to}"))?;
                place.lock.mc = to;
                match place.move_over(tick) {
                    Ok(late) => Ok((copy, late)),
                    Err(e) => {
                        // Halfway is worse than not at all.
                        if let Some(was) = place.setups().first() {
                            place.go_back(was)?;
                        }
                        if let Some(b) = copy {
                            let _ = s.remove(&b.id);
                        }
                        Err(e)
                    }
                }
            }, move |a, (copy, late)| {
                a.store.instances.extend(copy);
                if let Some(i) = a.store.instances.iter_mut().find(|i| i.id == id) {
                    (i.version, i.loader_version) = (now.clone(), None);
                    let i = i.clone();
                    if let Err(e) = a.store.save_instance(&i) {
                        a.say(e);
                        return;
                    }
                }
                a.manage.forget_checks();
                a.say(if late.is_empty() { tf!("Now on Minecraft {0}.", now) } else { tf!("Now on Minecraft {0}. Switched off because they aren't ready: {1}.", now, named(&late)) });
            });
        }
    }

    /* ---------- the broken mod ---------- */
    /// A game ended. During a search, that is the moment to ask how it went.
    pub(super) fn ask_how_it_went(&mut self, id: &str) {
        if self.current().is_some_and(|i| i.id == id && self.place(i).hunt().is_some()) {
            self.open(Sheet::Hunt);
        }
    }
    fn hunt_step(&mut self, i: &Instance, key: &'static str, f: impl FnOnce(&Place) -> Result<Option<Hunt>, String> + Send + 'static) {
        if self.in_use(&i.id) {
            return;
        }
        let place = self.place(i);
        self.job(key, "Switching mods", move |_| f(&place), |a, h| a.mods.hunt = h);
    }
    pub(super) fn hunt_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let Some(i) = self.current().cloned() else { return };
        let half = (iw - 8.0) / 2.0;
        let (left, right) = (r(x, foot, half, 48.0), r(x + half + 8.0, foot, half, 48.0));
        let idle = !self.busy("hunt");
        let titles = |a: &App, h: &Hunt| h.suspects.iter().map(|f| a.items.iter().find(|i| i.file == *f).map_or(f.clone(), |i| i.title.clone())).collect::<Vec<_>>();
        let Some(h) = self.mods.hunt.clone() else {
            let n = self.items.iter().filter(|i| i.kind == What::Mod && !i.off).count();
            let mut y = y + u.block(&tf!("{0} has {1} switched on. If one of them breaks the game, this finds it.", i.name, count(n as u64, "mod")), x, y, iw, 15.0, false, t.ink) + 12.0;
            y += u.block(&tf!("Overgrove switches half of them off, you start the game, and say whether it broke. That halves the question each time, so about {0} will do.", count((n.max(2) as f32).log2().ceil() as u64, "start")), x, y, iw, 15.0, false, t.soft) + 12.0;
            u.block("Nothing is deleted, and you can stop at any time. Use a test world: worlds can lose blocks from mods that are off.", x, y, iw, 15.0, false, t.soft);
            if u.button("start hunt", r(x, foot, iw, 48.0), Kind::Primary, None, if idle { "Start the search" } else { "Looking at your mods" }, "", idle && n > 1) {
                self.hunt_step(&i, "hunt", |p| {
                    let h = p.new_hunt();
                    p.follow(&h)?;
                    Ok(Some(h))
                });
            }
            return;
        };
        let end = |a: &mut App, leave: bool, h: Hunt| {
            a.sheet = None;
            a.hunt_step(&i, "hunt", move |p| p.end_hunt(&h, leave).map(|()| None));
        };
        if h.found {
            let who = named(&titles(self, &h));
            let words = if h.wrong {
                "It broke without that mod too, so the cause isn't one mod alone. It may be two that don't get along, the loader, or Minecraft itself. The Log tab says more.".to_string()
            } else {
                if h.suspects.len() == 1 { tf!("It looks like {0}. It is off now, and every other mod is on again, except those that need it. Play once to be sure.", who) } else { tf!("It looks like {0}. They are off now, and every other mod is on again, except those that need it. Play once to be sure.", who) }
            };
            u.block(&words, x, y, iw, 15.0, false, t.ink);
            let third = (iw - 16.0) / 3.0;
            if h.wrong {
                if u.button("hunt end", r(x, foot, iw, 48.0), Kind::Primary, None, "Switch everything back on", "", idle) {
                    end(self, false, h);
                }
                return;
            }
            if u.button("hunt broke", r(x, foot, third, 48.0), Kind::Quiet, None, "Still broken", "", idle) {
                let mut h = h.clone();
                h.answer(true);
                self.hunt_step(&i, "hunt", move |p| p.follow(&h).map(|()| Some(h)));
            }
            if u.button("hunt play", r(x + third + 8.0, foot, third, 48.0), Kind::Quiet, Some("play"), "Play", "", idle) {
                self.sheet = None;
                self.start(&i.id, None);
            }
            if u.button("hunt keep", r(x + 2.0 * (third + 8.0), foot, third, 48.0), Kind::Primary, None, "Leave it off", "", idle) {
                end(self, true, h);
            }
            return;
        }
        let y = y + u.block(&tf!("Start {0}. {1} of {2} mods are on, and {3} are still in question. About {4} to go.", h.round, h.on.len(), h.total(), h.suspects.len(), count(h.left() as u64, "start")), x, y, iw, 15.0, true, t.ink) + 12.0;
        u.block("Play until it breaks, or until it would have. Then say here how it went.", x, y, iw, 15.0, false, t.soft);
        let up = foot - 56.0;
        for (key, b, words, broke) in [("hunt broke", r(left.x, up, left.w, 48.0), "It broke", true), ("hunt fine", r(right.x, up, right.w, 48.0), "It worked", false)] {
            if u.button(key, b, Kind::Quiet, None, words, "", idle) {
                let mut h = h.clone();
                h.answer(broke);
                self.hunt_step(&i, "hunt", move |p| p.follow(&h).map(|()| Some(h)));
            }
        }
        if u.button("hunt stop", left, Kind::Ghost, None, "Stop and switch back", "", idle) {
            end(self, false, h.clone());
        }
        if u.button("hunt play", right, Kind::Primary, Some("play"), "Play", "", idle) {
            self.sheet = None;
            self.start(&i.id, None);
        }
    }

    /* ---------- share codes ---------- */
    pub(super) fn share_code(&mut self, i: &Instance) {
        let (place, i) = (self.place(i), i.clone());
        self.job("share code", "Making a code", move |_| Shared::code(&i, &place), |a, (code, left)| {
            let ok = win::copy(&code);
            a.say(match (ok, left) {
                (false, _) => "Another program is using the clipboard. Try again.".into(),
                (_, 0) => "Code copied. Send it to a friend, who chooses Import and Paste a code.".into(),
                (_, n) => format!("Code copied, without {} that Modrinth doesn't have. Send those yourself.", count(n as u64, "file")),
            });
        });
    }
    pub(super) fn build_from_code(&mut self) {
        let code = win::clipboard();
        if code.trim().starts_with("OGI1:") {
            return self.read_invite(&code);
        }
        match Shared::read(&code) {
            Err(e) => self.say(e),
            Ok(s) => {
                self.sheet = None;
                let biome = self.free_biome();
                self.job("from code", "Building your friend's instance", move |tick| s.build(&mut Store::open(), biome, &place_of, tick), |a, (i, gone)| {
                    a.welcome_in(i);
                    if gone > 0 {
                        a.say(tf!("Ready, but {0} from your friend's instance can't be downloaded any more.", count(gone as u64, "thing")));
                    }
                });
                self.jobs.makes_instance("from code");
            }
        }
    }

    /* ---------- malware check ---------- */
    /// Looks at new and changed mods of the chosen instance, while no game runs.
    pub(super) fn scan_mods_soon(&mut self) {
        if !self.store.settings.scan_mods {
            self.mods.marks.clear();
            return;
        }
        if self.launch.is_some() || !self.background_runs.is_empty() || !self.items.iter().any(|i| i.kind == What::Mod) {
            return;
        }
        let Some(i) = self.current().filter(|i| scans(i)).cloned() else { return };
        if self.mods.scanning {
            self.mods.again = true;
            return;
        }
        self.mods.scanning = true;
        scan::give_way(false);
        let (place, id) = (self.place(&i), i.id);
        self.later(
            move || {
                scan::lower_priority();
                scan::instance(&place, false, &|| {})
            },
            move |a, mut r| {
                a.mods.scanning = false;
                a.mods.marks = std::mem::take(&mut r.marks);
                a.mods.marks_of = id.clone();
                let changed = !r.off.is_empty();
                a.mods_found(id, r);
                if std::mem::take(&mut a.mods.again) || changed {
                    a.reload_items();
                }
            },
        );
    }
    /// The same check before a game or server starts. An error means: don't start.
    pub(super) fn mod_guard(&self, i: &Instance) -> impl FnOnce(&dyn Fn(&str)) -> Result<(), String> + Send + 'static {
        let on = self.store.settings.scan_mods && scans(i);
        let (place, id, tx) = (self.place(i), i.id.clone(), self.tx.clone());
        let (instance, game, root) = (i.clone(), place.game.clone(), self.store.root.clone());
        move |say| {
            // a stale copy is harmless enough that it never blocks the game
            let _ = crate::client::refresh(&instance, &game);
            if crate::client::fits(&instance) && crate::client::is_on(&game) {
                let online = crate::lists::url("rules.json").and_then(|u| crate::net::bytes(&u, 1 << 20).ok());
                let _ = crate::client::put_rules(&game, &crate::lists::kept(&root, "rules.json"), online);
            }
            if !on {
                return Ok(());
            }
            scan::give_way(true);
            let r = scan::instance(&place, true, &|| say("Checking new mods"));
            if r.off.is_empty() && r.stuck.is_empty() {
                return Ok(());
            }
            let _ = tx.send(News::Do(Box::new(move |a| {
                a.mods_found(id, r);
                a.reload_items();
            })));
            Err(String::new())
        }
    }
    pub(super) fn mods_found(&mut self, id: String, r: Report) {
        if let Some(title) = r.stuck.first() {
            self.say(tf!("{0} looks dangerous and couldn't be switched off. Remove it before you play.", title));
        }
        if !r.off.is_empty() {
            self.mods.off.extend(r.off.into_iter().map(|(title, why)| (id.clone(), title, why)));
            self.mods.asking = None;
            self.open(Sheet::Danger);
        }
    }
    /// The content list was opened: mods nobody named yet are asked about, so that known ones show as known.
    pub(super) fn name_mods(&mut self, id: &str) {
        if self.store.settings.scan_mods && self.items.iter().any(|i| i.kind == What::Mod && i.project.is_empty()) && self.mods.named.insert(id.into()) {
            self.check_updates();
        }
    }
    fn mark_of(&self, i: &Item) -> Option<&Mark> {
        self.mods.marks.get(&i.file).filter(|_| i.kind == What::Mod && self.mods.marks_of == self.items_of)
    }
    /// After a mod's detail line, at `x`.
    pub(super) fn mod_label(&mut self, u: &mut Ui, i: &Item, x: f32, y: f32) {
        let t = u.theme;
        let Some(m) = self.mark_of(i) else { return };
        let bad = !m.found.danger.is_empty();
        if m.sha1 == *crate::client::SHA1 {
            u.text("Part of Overgrove", x, y, 120.0, 13.0, false, t.soft);
            return;
        }
        if !bad && !i.project.is_empty() && i.sha1 == m.sha1 {
            u.text("On Modrinth", x, y, 120.0, 13.0, false, t.soft);
            return;
        }
        let words = if bad { "Dangerous" } else { "Not known" };
        let mut tip = if bad { vec![m.found.danger.clone()] } else { m.found.notes.clone() };
        tip.push(String::new());
        let tip = format!("{}{}", tip.join(". "), crate::lang::t(NO_PROMISE));
        let w = u.measure(words, 13.0, bad);
        let a = r(x - 2.0, y - 2.0, w + 16.0, 21.0);
        let k = id(&format!("scan {}", i.file));
        let (hover, ..) = u.hit(k, a);
        if bad {
            u.fill(a, 7.0, crate::ui::hex(0xB3261E));
        }
        u.text(words, x + 6.0, y, w + 4.0, 13.0, bad, if bad { crate::ui::hex(0xffffff) } else { t.soft });
        if hover {
            u.tip(a, &tip);
        }
        u.named(k, &format!("{words}. {tip}"));
        u.focus_ring(k, a, 7.0);
    }
    /// True when switching this one on needs a yes first, which is then asked.
    pub(super) fn ask_before_on(&mut self, i: &Item) -> bool {
        if !i.off || self.mark_of(i).is_none_or(|m| m.found.danger.is_empty()) {
            return false;
        }
        self.mods.asking = Some(i.clone());
        self.open(Sheet::Danger);
        true
    }
    pub(super) fn danger_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let half = (iw - 8.0) / 2.0;
        let (left, right) = (r(x, foot, half, 48.0), r(x + half + 8.0, foot, half, 48.0));
        if let Some(i) = self.mods.asking.clone() {
            let why = self.mark_of(&i).map_or(String::new(), |m| m.found.danger.clone());
            u.block(&tf!("{0} looks dangerous. {1}. If you switch it on, it can run on this PC the next time you play.", i.title, why), x, y, iw, 15.0, false, t.ink);
            if u.button("danger keep", left, Kind::Primary, None, "Keep it off", "", true) {
                (self.sheet, self.mods.asking) = (None, None);
            }
            if u.button("danger on", right, Kind::Danger, None, "Switch it on", "", true) {
                (self.sheet, self.mods.asking) = (None, None);
                let Some(of) = self.current().cloned() else { return };
                if self.in_use(&of.id) {
                    return;
                }
                let place = self.place(&of);
                if let Some(m) = self.mark_of(&i) {
                    scan::allow(&place, &m.sha1);
                }
                if let Err(e) = place.toggle(&i) {
                    self.say(e);
                }
                self.reload_items();
            }
            return;
        }
        let Some((id, title, why)) = self.mods.off.first().cloned() else {
            self.sheet = None;
            return;
        };
        let more = match self.mods.off.len() { 1 => String::new(), n => format!(" {} more after this one.", n - 1) };
        u.block(&tf!("{0} looked dangerous, so Overgrove switched it off. {1}. The file is still in the mods folder.{2}", title, why, more), x, y, iw, 15.0, false, t.ink);
        if u.button("danger folder", left, Kind::Quiet, Some("folder"), "Show in folder", "", true) {
            win::open(&self.store.game_dir(&id).join("mods"));
        }
        if u.button("danger keep", right, Kind::Primary, None, "Keep it off", "", true) {
            self.mods.off.remove(0);
            if self.mods.off.is_empty() {
                self.sheet = None;
            }
        }
    }
}
