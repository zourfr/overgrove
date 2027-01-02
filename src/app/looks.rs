//! The wardrobe: skins, outfits and capes.
use super::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Rail {
    #[default]
    Skins,
    Outfits,
    Capes,
}
/// A skin and a cape, put on together.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Outfit {
    pub name: String,
    pub skin: String,
    #[serde(default)]
    pub cape: Option<String>,
    #[serde(default)]
    pub cape_name: String,
}
/// Letters Windows allows in a file name.
pub fn file_name(s: &str, or: &str) -> String {
    let n: String = s.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).take(60).collect();
    let n = n.trim().trim_end_matches('.').trim();
    if n.is_empty() { or.into() } else { n.into() }
}
/// Never replaces a skin that is already there.
pub fn free_name(dir: &Path, stem: &str) -> PathBuf {
    (1..).map(|n| dir.join(if n == 1 { format!("{stem}.png") } else { format!("{stem} {n}.png") })).find(|p| !p.exists()).unwrap()
}

/// What is worn: the player's choice, or one of Minecraft's own skins while no Microsoft account is chosen.
/// Only the player's own skins have a whole path as their key.
pub fn allowed(skin: &str, offline: &str, full: bool) -> String {
    let own = |k: &str| k.is_empty() || Path::new(k).is_absolute();
    let pick = if full || own(offline) { skin } else { offline };
    if full || !own(pick) { pick.into() } else { Settings::default().skin }
}

impl App {
    pub(super) fn read_outfits(&mut self) {
        self.outfits = std::fs::read(self.store.root.join("outfits.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    }
    fn save_outfits(&mut self) {
        let to = self.store.root.join("outfits.json");
        let part = to.with_extension("part");
        if let Err(e) = std::fs::write(&part, serde_json::to_vec_pretty(&self.outfits).unwrap_or_default()).and_then(|_| std::fs::rename(&part, &to)) {
            self.say(format!("Your outfits could not be saved: {e}"));
        }
    }
    /// Files a new skin under a free name, and tries it on.
    pub(super) fn new_skin(&mut self, stem: &str, png: &[u8]) {
        if !self.may("Adding a custom skin") {
            return;
        }
        let dir = self.store.root.join("skins");
        let to = free_name(&dir, &file_name(stem, "Skin"));
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&to, png)) {
            self.say(format!("The skin could not be saved: {e}"));
            return;
        }
        if self.add_skin(&to) {
            self.trying = Some(to.to_string_lossy().into_owned());
            self.rail = Rail::Skins;
        } else {
            let _ = std::fs::remove_file(&to);
            self.say("That picture isn't a Minecraft skin. A skin is a PNG of 64 by 64 or 64 by 32 pixels.");
        }
    }
    pub(super) fn skin_by_player(&mut self, player: String) {
        self.sheet = None;
        if !self.may("Copying a player's skin") {
            return;
        }
        let trimmed = player.trim().to_string();
        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            let name = trimmed.rsplit('/').next().and_then(|s| s.split('?').next()).and_then(|s| s.strip_suffix(".png")).filter(|s| !s.is_empty()).unwrap_or("Skin").to_string();
            self.later(
                move || crate::net::bytes(&trimmed, 512 << 10).map(|png| (name, png)),
                |a, r| match r {
                    Ok((name, png)) => a.new_skin(&name, &png),
                    Err(e) => a.say(e),
                },
            );
            return;
        }
        self.later(move || crate::net::skin_of(&trimmed), |a, r| match r {
            Ok((name, png)) => a.new_skin(&name, &png),
            Err(e) => a.say(e),
        });
    }
    /// NameMC keeps programs out, so the player browses it and Overgrove picks up what they download.
    fn namemc(&mut self) {
        let Some(d) = win::downloads() else {
            self.say("Your Downloads folder could not be found. Download the skin, then add it as a file.");
            return;
        };
        let known = pngs(&d).into_iter().map(|p| p.0).collect();
        self.downloads = Some((d, known, Instant::now(), Instant::now()));
        win::browse("https://namemc.com/minecraft-skins");
        self.say("Pick a skin on NameMC and press Download. It appears here by itself.");
    }
    pub(super) fn watch_downloads(&mut self) {
        if !self.accounts.full() {
            self.downloads = None;
        }
        let Some((d, known, began, last)) = &mut self.downloads else { return };
        if last.elapsed().as_millis() < 900 {
            return;
        }
        *last = Instant::now();
        // Half an hour of looking is enough.
        if began.elapsed().as_secs() > 1800 {
            self.downloads = None;
            return;
        }
        let new = pngs(d).into_iter().find(|p| !known.contains(&p.0) && p.1 < 100_000);
        let Some((p, _)) = new else { return };
        let Ok(b) = std::fs::read(&p) else { return };
        // A browser may still be writing it: look again next time.
        let Some(i) = tex::decode(&b) else { return };
        known.push(p.clone());
        if i.w == 64 && (i.h == 64 || i.h == 32) {
            let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            self.new_skin(&stem, &b);
        }
    }
    /// Puts a skin on: here, in the game through a small pack, and on the account when there is one.
    pub(super) fn wear(&mut self, key: &str, cape: Option<Option<String>>) {
        if cape.is_some() && !self.may("Wearing an outfit") || Path::new(key).is_absolute() && !self.may("Wearing a custom skin") {
            return;
        }
        if self.accounts.full() {
            self.store.settings.skin = key.into();
        } else {
            // The one chosen with the account waits for it.
            self.store.settings.offline_skin = key.into();
        }
        self.trying = None;
        self.save();
        let Some(account) = self.microsoft() else {
            self.say(if self.store.settings.skin_in_game { "Wearing it. In Minecraft only you see it, because no Microsoft account is chosen." } else { "Wearing it in Overgrove. Settings can show it in Minecraft too." });
            return;
        };
        let Some(i) = tex::skin(&self.tex_dir, key) else { return };
        let (root, slim, png) = (self.store.root.clone(), self.skins.iter().any(|s| s.key == key && s.slim), tex::encode(&i));
        self.job("wear", "Changing your skin", move |tick| {
            tick("Sending it to Mojang", 0.3);
            set_skin(&root, &account, &png, slim)?;
            if let Some(c) = cape {
                tick("Changing the cape", 0.7);
                set_cape(&root, &account, c.as_deref())?;
            }
            Ok(())
        }, |a, _| {
            a.capes = None;
            a.say("Your new look is on. Others see it the next time you join a world.");
        });
    }
    fn body(&self, u: &mut Ui, g: &Gfx, key: &str, slim: bool, x: f32, y: f32, k: f32) {
        let a = if slim { 3.0 } else { 4.0 };
        let mut parts = Vec::with_capacity(12);
        for o in [0.0, 1.0] {
            parts.extend([[8. + 32. * o, 8., 8., 8., 4., 0.], [20., 20. + 16. * o, 8., 12., 4., 8.], [44., 20. + 16. * o, a, 12., 4. - a, 8.], [4., 20. + 16. * o, 4., 12., 4., 20.], [36. + 16. * o, 52., a, 12., 12., 8.], [20. - 16. * o, 52., 4., 12., 8., 20.]]);
        }
        self.skin_parts(u, g, key, x, y, k, &parts);
    }
    pub(super) fn wardrobe(&mut self, u: &mut Ui, g: &mut Gfx) {
        let t = u.theme;
        let [w, h] = u.size;
        let pw = (w * 0.42).max(440.0);
        let p = r(w - 28.0 - pw, 96.0 - up(), pw, h - 124.0 + up());
        u.panel(p, 28.0);
        let stage_cx = (w - pw - 28.0) / 2.0;
        if self.editor.is_some() {
            let words = "Paint on the player, drag beside it to turn";
            let sw = u.measure(words, 14.0, false) + 28.0;
            let b = r(stage_cx - sw / 2.0, h - 68.0, sw, 36.0);
            u.fill(b, 12.0, t.panel);
            u.centred(words, b, 14.0, false, t.soft);
            self.editor_panel(u, g, p);
            return;
        }
        let hint = "Drag to turn · Drop a PNG to upload";
        let hw = u.measure(hint, 13.0, false) + 20.0;
        let b = r(stage_cx - hw / 2.0, h - 112.0, hw, 30.0);
        u.fill(b, 10.0, t.panel);
        u.centred(hint, b, 13.0, false, t.soft);
        let poses = [
            (PreviewPose::Idle, "Idle"),
            (PreviewPose::Walk, "Walk"),
            (PreviewPose::Run, "Run"),
            (PreviewPose::Wave, "Wave"),
        ];
        let pose_widths: Vec<f32> = poses.iter().map(|(_, n)| u.measure(n, 14.0, true) + 22.0).collect();
        let pause_label = if self.scene.preview_paused { "Play" } else { "Pause" };
        let pause_w = u.measure(pause_label, 14.0, true) + 24.0;
        let bar_w = pose_widths.iter().sum::<f32>() + pause_w + 20.0;
        let bar = r(stage_cx - bar_w / 2.0, h - 76.0, bar_w, 44.0);
        u.panel(bar, 14.0);
        let photo_w = u.button_width("Photo", false, false);
        // Beside the poses, or above the hint where there is no room.
        let at = if bar.x > 40.0 + photo_w { [28.0, h - 74.0] } else { [stage_cx - photo_w / 2.0, h - 160.0] };
        if u.button("open photo", r(at[0], at[1], photo_w, 40.0), Kind::Quiet, None, "Photo", "Take a picture of your player", true) {
            self.open_photo();
        }
        let mut px = bar.x + 6.0;
        for (i, (pose, label)) in poses.iter().enumerate() {
            let bw = pose_widths[i];
            if self.choice(u, label, r(px, bar.y + 5.0, bw, 34.0), self.scene.preview_pose == *pose) {
                self.scene.preview_pose = *pose;
            }
            px += bw;
        }
        px += 6.0;
        if u.button("pose pause", r(px, bar.y + 5.0, pause_w, 34.0), Kind::Quiet, None, pause_label, "", true) {
            self.scene.preview_paused = !self.scene.preview_paused;
        }
        let mut x = p.x + 18.0;
        for (q, n) in [(Rail::Skins, "All skins"), (Rail::Outfits, "Outfits"), (Rail::Capes, "Capes")] {
            let bw = u.measure(n, 15.0, true) + 26.0;
            if self.choice(u, n, r(x, p.y + 22.0, bw, 40.0), self.rail == q) {
                self.rail = q;
            }
            x += bw + 2.0;
        }
        let v = r(p.x + 18.0, p.y + 78.0, p.w - 30.0, p.h - 78.0 - 90.0);
        match self.rail {
            Rail::Skins => {
                let bw = u.button_width("New", true, false);
                let items: Vec<String> = ["Paint a new one", "Open a skin file", "Copy a player's skin or URL", "Find one on NameMC"].map(String::from).into();
                let b = r(p.x + p.w - 20.0 - bw, p.y + 20.0, bw, 44.0);
                // With very large text there is only room for its icon.
                let full = u.button_width("Upload", true, false);
                let (uw, upload) = if x + full + 8.0 > b.x { (44.0, "") } else { (full, "Upload") };
                let ub = r(b.x - 8.0 - uw, p.y + 20.0, uw, 44.0);
                if self.full_button(u, "upload skin", ub, Kind::Quiet, Some("import"), upload, "Upload a PNG skin file", self.textures, "Uploading a skin") {
                    if let Some(f) = win::pick(self.hwnd, "Upload a skin file", "Minecraft skin (*.png)|*.png") {
                        match std::fs::read(&f) {
                            Ok(b) => self.new_skin(&f.file_stem().unwrap_or_default().to_string_lossy(), &b),
                            Err(e) => self.say(format!("That file could not be opened: {e}")),
                        }
                    }
                }
                let k = id("new skin");
                if u.button("new skin", b, Kind::Primary, Some("plus"), "New", "", self.textures) {
                    self.menu = Some(Menu { key: k, from: r(b.x + bw - 230.0, b.y, 230.0, b.h), items, at: usize::MAX, fresh: true, locked: if self.accounts.full() { usize::MAX } else { 1 } });
                }
                match self.picked.take_if(|p| p.0 == k).map(|p| p.1) {
                    Some(0) => {
                        self.edit(None);
                        return;
                    }
                    Some(1) => {
                        if !self.may("Adding a custom skin") {
                        } else if let Some(f) = win::pick(self.hwnd, "Add a skin file", "Minecraft skin (*.png)|*.png") {
                            match std::fs::read(&f) {
                                Ok(b) => self.new_skin(&f.file_stem().unwrap_or_default().to_string_lossy(), &b),
                                Err(e) => self.say(format!("That file could not be opened: {e}")),
                            }
                        }
                    }
                    Some(2) => if self.may("Copying a player's skin") { self.open(Sheet::Player) },
                    Some(3) => if self.may("Adding a custom skin") { self.namemc() },
                    _ => {}
                }
                self.skin_rail(u, g, v);
                self.skin_foot(u, p);
            }
            Rail::Outfits => self.outfit_rail(u, g, v, p),
            Rail::Capes => self.cape_rail(u, v, p),
        }
    }
    /// A tile with a body in it. Gives (chosen, removed).
    fn tile(&self, u: &mut Ui, g: &Gfx, b: Rect, view: Rect, key: &str, skin: &str, name: &str, on: bool, worn: bool, bin: bool) -> (bool, bool) {
        let t = u.theme;
        let k = id(key);
        let (hover, _, mut chosen) = u.hit(k, b);
        if on || hover {
            u.fill(b, 18.0, t.sunk);
        }
        let slim = self.skins.iter().any(|s| s.key == skin && s.slim);
        if b.y + b.h > view.y && b.y < view.y + view.h {
            self.body(u, g, skin, slim, b.x + b.w / 2.0 - 30.0, b.y + 14.0, 3.75);
        }
        let nw = u.measure(name, 14.0, on).min(b.w - 34.0);
        let x = b.x + (b.w - nw - if worn { 21.0 } else { 0.0 }) / 2.0;
        if worn {
            u.icon("check", x, b.y + 149.0, 16.0, t.leaf_ink);
        }
        u.text(name, x + if worn { 21.0 } else { 0.0 }, b.y + 148.0, nw + 1.0, 14.0, on, t.ink);
        u.named(k, name);
        if Path::new(skin).is_absolute() && !self.accounts.full() || key.starts_with("outfit ") && !self.accounts.full() {
            u.icon("lock", b.x + 10.0, b.y + 10.0, 18.0, t.soft);
            u.named(k, &format!("{name}. {LOCKED}"));
        }
        u.focus_ring(k, b.grow(-3.0), 15.0);
        let mut gone = false;
        if bin && (hover || on) {
            gone = u.button(&format!("bin {key}"), r(b.x + b.w - 36.0, b.y + 4.0, 32.0, 32.0), Kind::Ghost, Some("trash"), "", &format!("Remove {name}"), true);
            chosen &= !gone;
        }
        (chosen, gone)
    }
    fn skin_rail(&mut self, u: &mut Ui, g: &Gfx, view: Rect) {
        let (worn, wears) = (self.skin(), self.worn());
        let cols = (view.w / 128.0).floor().max(3.0);
        let cw = (view.w / cols).floor();
        let off = u.scroll("skins list", view, (self.skins.len() as f32 / cols).ceil() * 190.0);
        u.clip_to(Some(view));
        let (mut pick, mut bin) = (None, None);
        for (n, s) in self.skins.iter().enumerate() {
            let b = r(view.x + (n as f32 % cols) * cw + 5.0, view.y + (n as f32 / cols).floor() * 190.0 - off + 5.0, cw - 10.0, 180.0);
            let own = Path::new(&s.key).is_absolute();
            let (chosen, gone) = self.tile(u, g, b, view, &s.key, &s.key, &s.name, s.key == worn, s.key == wears, own);
            if chosen {
                pick = Some(s.key.clone());
            }
            if gone {
                bin = Some(s.key.clone());
            }
        }
        u.clip_to(None);
        if let Some(k) = bin {
            match win::recycle(Path::new(&k)) {
                Ok(()) => {
                    self.skins.retain(|s| s.key != k);
                    self.trying = None;
                    if self.store.settings.skin == k {
                        self.store.settings.skin = Settings::default().skin;
                        self.save();
                    }
                }
                Err(e) => self.say(e),
            }
        } else if let Some(k) = pick {
            self.trying = Some(k);
        }
    }
    fn skin_foot(&mut self, u: &mut Ui, p: Rect) {
        let t = u.theme;
        let worn = self.skin();
        let Some(s) = self.skins.iter().find(|s| s.key == worn) else { return };
        let (key, name, slim) = (s.key.clone(), s.name.clone(), s.slim);
        let wearing = key == self.worn();
        let own = Path::new(&key).is_absolute();
        let ww = u.button_width("Wear", false, false) + 16.0;
        let y = p.y + p.h - 76.0;
        let mut x = p.x + p.w - 24.0 - ww;
        let (b, can) = (r(x, y + 3.0, ww, 50.0), !wearing && !self.busy("wear"));
        if if own { self.full_button(u, "wear", b, Kind::Primary, None, "Wear", "", can, "Wearing a custom skin") } else { u.button("wear", b, Kind::Primary, None, "Wear", "", can) } {
            self.wear(&key, None);
        }
        for (k, icon, tip) in [("edit skin", "edit", "Paint on a copy"), ("keep outfit", "plus", "Save as an outfit")] {
            x -= 52.0;
            let (b, tip) = (r(x, y + 5.0, 46.0, 46.0), if k == "edit skin" && own { "Paint on it" } else { tip });
            if if k == "edit skin" { u.button(k, b, Kind::Quiet, Some(icon), "", tip, true) } else { self.full_button(u, k, b, Kind::Quiet, Some(icon), "", tip, true, "Saving an outfit") } {
                if k == "edit skin" {
                    self.edit(Some(&key));
                } else {
                    let cape = self.capes.as_ref().and_then(|c| c.as_ref().ok()).and_then(|c| c.iter().find(|c| c.active)).cloned();
                    self.outfits.push(Outfit { name: name.clone(), skin: key.clone(), cape: cape.as_ref().map(|c| c.id.clone()), cape_name: cape.map_or(String::new(), |c| c.name) });
                    self.save_outfits();
                    self.rail = Rail::Outfits;
                }
            }
        }
        let tw = x - p.x - 34.0;
        u.text(&name, p.x + 26.0, y + 5.0, tw, 18.0, true, t.ink);
        u.text(if wearing { "You wear this" } else if slim { "Slim arms" } else { "Wide arms" }, p.x + 26.0, y + 30.0, tw, 14.0, false, t.soft);
    }
    fn outfit_rail(&mut self, u: &mut Ui, g: &Gfx, view: Rect, p: Rect) {
        let t = u.theme;
        if self.outfits.is_empty() {
            u.block("No outfits yet. An outfit is a skin with its cape, saved so you can put both on with one click. Choose a skin and press the plus beside Wear.", view.x + 8.0, view.y + 10.0, view.w - 24.0, 15.0, false, t.soft);
            return;
        }
        let list = self.outfits.clone();
        let cols = (view.w / 128.0).floor().max(3.0);
        let cw = (view.w / cols).floor();
        let view = r(view.x, view.y, view.w, view.h + 24.0);
        let off = u.scroll("outfits list", view, (list.len() as f32 / cols).ceil() * 190.0);
        u.clip_to(Some(view));
        for (n, o) in list.iter().enumerate() {
            let b = r(view.x + (n as f32 % cols) * cw + 5.0, view.y + (n as f32 / cols).floor() * 190.0 - off + 5.0, cw - 10.0, 180.0);
            let on = o.skin == self.store.settings.skin && self.accounts.full();
            let name = if o.cape_name.is_empty() { o.name.clone() } else { format!("{}, {}", o.name, o.cape_name) };
            let (chosen, gone) = self.tile(u, g, b, view, &format!("outfit {n}"), &o.skin, &name, on, on, true);
            if gone {
                self.outfits.remove(n);
                self.save_outfits();
                break;
            }
            if chosen && self.may("Wearing an outfit") {
                if self.skins.iter().any(|s| s.key == o.skin) {
                    self.wear(&o.skin, Some(o.cape.clone()));
                } else {
                    self.say("This outfit's skin is no longer here.");
                }
            }
        }
        u.clip_to(None);
        u.text("One click puts an outfit on.", p.x + 26.0, p.y + p.h - 46.0, p.w - 52.0, 14.0, false, t.soft);
    }
    fn cape_rail(&mut self, u: &mut Ui, v: Rect, p: Rect) {
        let t = u.theme;
        let (x, iw) = (v.x + 8.0, v.w - 24.0);
        let Some(account) = self.microsoft() else {
            u.block("Capes belong to a Microsoft account. The ones you own appear here once you sign in.", x, v.y + 10.0, iw, 15.0, false, t.soft);
            self.full_button(u, "to accounts", r(x, v.y + 76.0, 150.0, 44.0), Kind::Quiet, None, "Wear a cape", "", true, "Wearing a cape");
            return;
        };
        if self.capes.is_none() {
            self.capes = Some(Err(String::new()));
            let (root, id) = (self.store.root.clone(), account.clone());
            self.later(move || capes(&root, &id), |a, r| a.capes = Some(r));
        }
        let list = match self.capes.clone() {
            Some(Ok(c)) if c.is_empty() => {
                u.block("This account has no capes yet. Mojang gives them out at events.", x, v.y + 10.0, iw, 15.0, false, t.soft);
                return;
            }
            Some(Ok(c)) => c,
            Some(Err(e)) => {
                u.block(if e.is_empty() { "Asking Mojang which capes you own" } else { &e }, x, v.y + 10.0, iw, 15.0, false, if e.is_empty() { t.soft } else { t.bad });
                return;
            }
            None => return,
        };
        let mut want: Option<Option<String>> = None;
        let off = u.scroll("capes list", v, (list.len() + 1) as f32 * 84.0);
        u.clip_to(Some(v));
        let none = !list.iter().any(|c| c.active);
        for n in 0..=list.len() {
            let c = n.checked_sub(1).map(|n| &list[n]);
            let b = r(v.x, v.y + n as f32 * 84.0 - off, v.w - 10.0, 80.0);
            let k = id("cape") ^ n as u64;
            let on = c.map_or(none, |c| c.active);
            let (hover, _, chosen) = u.hit(k, b);
            if on || hover {
                u.fill(b, 18.0, t.sunk);
            }
            if let Some(c) = c {
                self.picture_part(u, &c.url, [1.0, 1.0, 10.0, 16.0], r(b.x + 18.0, b.y + 8.0, 40.0, 64.0));
            }
            u.text(c.map_or("No cape", |c| &c.name), b.x + 78.0, b.y + 30.0, b.w - 130.0, 16.0, true, t.ink);
            if on {
                u.icon("check", b.x + b.w - 40.0, b.y + 30.0, 20.0, t.leaf_ink);
            }
            u.state(k, on);
            u.focus_ring(k, b.grow(-3.0), 15.0);
            if chosen && !on {
                want = Some(c.map(|c| c.id.clone()));
            }
        }
        u.clip_to(None);
        if let Some(c) = want {
            let root = self.store.root.clone();
            self.job("wear", "Changing your cape", move |tick| {
                tick("Sending it to Mojang", 0.5);
                set_cape(&root, &account, c.as_deref())
            }, |a, _| a.capes = None);
        }
        u.text("Others see it the next time you join a world.", p.x + 26.0, p.y + p.h - 46.0, p.w - 52.0, 14.0, false, t.soft);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_custom_skin_waits_for_its_account() {
        // An absolute path is the player's own file, whatever the drive is called.
        let (own, alex, steve) = (if cfg!(windows) { r"C:\skins\Mine.png".to_string() } else { "/skins/Mine.png".to_string() }, "entity/player/slim/alex".to_string(), "entity/player/wide/steve".to_string());
        // With the account: the player's choice, whatever was worn offline.
        assert_eq!(allowed(&own, &alex, true), own);
        // Without: a default skin, and never a custom one, even if the settings file says so.
        assert_eq!((allowed(&own, "", false), allowed(&own, &own, false)), (steve.clone(), steve.clone()));
        assert_eq!((allowed(&own, &alex, false), allowed(&alex, "", false)), (alex.clone(), alex.clone()));
    }
}
fn pngs(d: &Path) -> Vec<(PathBuf, u64)> {
    std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("png"))).map(|e| (e.path(), e.metadata().map_or(u64::MAX, |m| m.len()))).collect()
}
