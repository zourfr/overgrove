//! The "Mod packs" part of the Client tab.
use crate::lang::tf;
use super::*;
use crate::packs::{self, Pack, State};

#[derive(Default)]
pub struct Shown {
    pub state: State,
    pub(super) open: Option<String>,
}
const ROW: f32 = 62.0;
const ONE: f32 = 44.0;

impl App {
    fn packs_file(&self, id: &str) -> PathBuf {
        self.store.root.join("instances").join(id).join("packs.json")
    }
    pub(super) fn read_packs(&mut self, id: &str) {
        self.client.packs.state = State::read(&self.packs_file(id));
    }

    /// One job at a time: they all write the same list.
    fn pack_job(&mut self, i: &Instance, title: &str, work: impl FnOnce(&crate::modrinth::Place, &Path, &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> + Send + 'static) {
        if self.in_use(&i.id) {
            return;
        }
        let (place, file, id, scan) = (self.place(i), self.packs_file(&i.id), i.id.clone(), self.store.settings.scan_mods);
        self.job("packs", title, move |tick| {
            let notes = work(&place, &file, tick)?;
            let found = scan.then(|| crate::scan::instance(&place, true, &|| _ = tick("Checking new mods", 1.0)));
            let clash = place.check_issues().unwrap_or_default();
            Ok((notes, found, clash.into_iter().find(|c| c.kind == crate::modrinth::IssueKind::Incompatible).map(|c| tf!("{0} doesn't work together with {1}, which this instance has.", c.source_title, c.target_title))))
        }, move |a, (mut notes, found, clash)| {
            notes.extend(clash);
            if !notes.is_empty() {
                a.say(notes.join(" "));
            }
            if let Some(r) = found {
                a.mods_found(id.clone(), r);
            }
            a.read_packs(&id);
            a.reload_items();
        });
    }

    /// Draws the packs from `y` on, inside a scrolled list.
    pub(super) fn packs_list(&mut self, u: &mut Ui, v: Rect, i: &Instance, sought: &str) {
        let t = u.theme;
        let (x, w) = (v.x, v.w - 10.0);
        if i.loader != Loader::Fabric {
            u.block("Mod packs need Fabric. You can change the loader under Options.", x + 12.0, v.y + 6.0, w - 24.0, 14.0, false, t.soft);
            return;
        }
        // A running game's files stay as they are.
        let free = !self.running(&i.id) && !self.busy("packs");
        let tall = u.last_height("pack list");
        let off = u.scroll("pack list", v, tall);
        u.clip_to(Some(v));
        let top = v.y - off;
        let mut y = top;
        let state = self.client.packs.state.clone();
        enum Do<'a> {
            Pack(&'a Pack, bool),
            One(&'a str, bool),
        }
        let mut wish = None;
        let was = (u.live, u.alpha);
        if !packs::list().iter().any(|p| super::clienttab::pack_holds(p, sought)) {
            u.text("Nothing found.", x + 12.0, y + 10.0, w, 15.0, false, t.soft);
        }
        for p in packs::list().iter().filter(|p| super::clienttab::pack_holds(p, sought)) {
            let on = state.on.contains(&p.id);
            let open = self.client.packs.open.as_deref() == Some(&p.id);
            let size = state.size(p);
            let mut count = if p.mods.len() == 1 { crate::lang::t("1 mod").into_owned() } else { tf!("{0} mods", p.mods.len()) };
            if size > 0 {
                count = format!("{count}, {:.1} MB", size as f32 / 1048576.0);
            }
            let label = if open { "Hide mods" } else { "Show mods" };
            let sw = u.button_width(label, false, false);
            let key = format!("pack open {}", p.id);
            if u.button(&key, r(x + w - sw - 70.0, y + 10.0, sw, 34.0), Kind::Ghost, None, label, "", true) {
                self.client.packs.open = (!open).then(|| p.id.clone());
            }
            u.named(id(&key), &format!("{}: {}", crate::lang::t(label), crate::lang::t(&p.name)));
            u.text(&p.name, x + 12.0, y + 6.0, w - sw - 100.0, 15.0, true, t.ink);
            u.text(&count, x + 12.0, y + 29.0, w - sw - 100.0, 12.5, false, t.soft);
            if !free {
                (u.live, u.alpha) = (false, was.1 * 0.55);
            }
            let key = format!("pack {}", p.id);
            if u.switch(&key, r(x + w - 62.0, y + 8.0, 62.0, 38.0), "", "", on) {
                wish = Some(Do::Pack(p, !on));
            }
            u.named(id(&key), &p.name);
            (u.live, u.alpha) = was;
            y += 50.0;
            y += u.block(&p.about, x + 12.0, y, w - 24.0, 13.0, false, t.soft) + 4.0;
            if let Some(note) = &p.note {
                y += u.block(note, x + 12.0, y, w - 24.0, 13.0, true, t.ink) + 4.0;
            }
            if let Some(names) = state.missing.get(&p.id).filter(|m| on && !m.is_empty()) {
                y += u.block(&tf!("Missing for this version: {0}", names.join(", ")), x + 12.0, y, w - 24.0, 13.0, false, t.bad) + 4.0;
            }
            if open {
                let pw = u.button_width("Page", false, false);
                for m in &p.mods {
                    u.text(&m.name, x + 28.0, y + 4.0, w - pw - 130.0, 14.0, true, t.ink);
                    u.text(&m.author, x + 28.0, y + 23.0, w - pw - 130.0, 12.5, false, t.soft);
                    let key = format!("pack page {}", m.slug);
                    if u.button(&key, r(x + w - pw - 70.0, y + 6.0, pw, 32.0), Kind::Ghost, None, "Page", "", true) {
                        win::browse(&format!("https://modrinth.com/mod/{}", m.slug));
                    }
                    u.named(id(&key), &format!("{}: {}", crate::lang::t("Page"), m.name));
                    // Only a mod this pack brought can be switched by itself.
                    if on && state.brought.contains(&m.id) {
                        let has = !state.alone.contains(&m.id);
                        if !free {
                            (u.live, u.alpha) = (false, was.1 * 0.55);
                        }
                        let key = format!("pack mod {}", m.slug);
                        if u.switch(&key, r(x + w - 62.0, y + 3.0, 62.0, 38.0), "", "", has) {
                            wish = Some(Do::One(&m.id, !has));
                        }
                        u.named(id(&key), &m.name);
                        (u.live, u.alpha) = was;
                    }
                    y += ONE;
                }
            }
            y += ROW - 50.0;
        }
        u.clip_to(None);
        u.set_height("pack list", y - top);
        match wish {
            Some(Do::Pack(p, true)) => self.pack_job(i, &tf!("Adding {0}", crate::lang::t(&p.name)), move |place, file, tick| packs::turn_on(place, file, p, tick)),
            Some(Do::Pack(p, false)) => {
                let pid = p.id.clone();
                self.pack_job(i, &tf!("Turning off {0}", crate::lang::t(&p.name)), move |place, file, _| packs::turn_off(place, file, &pid).map(|()| vec![]));
            }
            Some(Do::One(m, on)) => {
                let m = m.to_string();
                self.pack_job(i, "Changing a mod", move |place, file, _| packs::turn_one(place, file, &m, on).map(|()| vec![]));
            }
            None => {}
        }
    }
}
