//! One instance up close: what is in it, its worlds, pictures, log and options.
use crate::lang::tf;
use super::*;
use crate::modrinth::Kind as What;
use std::{fs, io, time::SystemTime};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Content,
    Worlds,
    Pictures,
    Log,
    Friends,
    Options,
    Client,
}
pub struct World {
    folder: String,
    size: u64,
    played: Option<SystemTime>,
}
pub struct Backup {
    pub(super) file: PathBuf,
    pub(super) world: String,
    pub(super) made: SystemTime,
    pub(super) size: u64,
    pub(super) pictured: bool,
    /// Found in the cloud folder: the instance it was copied from.
    pub(super) from: Option<String>,
}
#[derive(Default)]
pub struct Manage {
    pub tab: Option<Tab>,
    /// The Java page of the options is open, not the general one.
    pub(super) java_page: bool,
    of: String,
    pub(super) worlds: Option<(Vec<World>, Vec<Backup>)>,
    shots: Option<Vec<PathBuf>>,
    log: Option<Vec<String>>,
    crashes: Option<Vec<(PathBuf, SystemTime)>>,
    javas: Option<Vec<JavaRuntime>>,
    issues: Option<Vec<crate::modrinth::ModIssue>>,
    profile_name: Field,
    adding_profile: bool,
    checking: bool,
    checked: Option<String>,
    pub(super) name: Field,
    pub(super) group: Field,
    java: Field,
    args: Field,
    width: Field,
    height: Field,
    loaders: HashMap<(String, Loader), Result<Vec<LoaderVersion>, String>>,
    asked: Option<(String, Loader)>,
    pub(super) patient: Option<super::doctor::Patient>,
}
impl Manage {
    /// After the mods changed as a whole, what was found out about them no longer holds.
    pub fn forget_checks(&mut self) {
        (self.checked, self.issues) = (None, None);
    }
}
pub fn when(t: SystemTime) -> String {
    let [y, m, d, h, n] = win::local(t);
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{d} {} {y}, {h:02}:{n:02}", crate::lang::t(MONTHS[(m as usize).clamp(1, 12) - 1]))
}
pub fn megabytes(n: u64) -> String {
    if n >= 1 << 30 { format!("{:.1} GB", n as f64 / (1u64 << 30) as f64) } else { if n < 1 << 20 { crate::lang::t("under 1 MB").into_owned() } else { tf!("{0} MB", n.div_ceil(1 << 20)) } }
}
pub fn format_playtime(secs: u64) -> String {
    let mins = secs / 60;
    if mins >= 60 { format!("{}h {}m", mins / 60, mins % 60) } else { format!("{mins}m") }
}
fn folder_size(p: &Path) -> u64 {
    fs::read_dir(p).into_iter().flatten().flatten().map(|e| match e.file_type() {
        Ok(t) if t.is_dir() => folder_size(&e.path()),
        Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
        _ => 0,
    }).sum()
}
fn files(root: &Path, at: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in fs::read_dir(at)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            files(root, &e.path(), out)?;
        } else if t.is_file() && e.file_name() != "session.lock" {
            out.push(e.path().strip_prefix(root).unwrap_or(&e.path()).to_path_buf());
        }
    }
    Ok(())
}
/// A world as a .zip next to the instance, never inside it, so deleting the instance keeps the backups.
pub(super) fn back_up(world: &Path, to: &Path, tick: jobs::Tick) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| tf!("The backup stopped: {0}", e);
    let mut list = vec![];
    files(world, world, &mut list).map_err(|x| e(&x))?;
    fs::create_dir_all(to.parent().unwrap_or(to)).map_err(|x| e(&x))?;
    let part = to.with_extension("part");
    let done = (|| {
        let mut z = zip::ZipWriter::new(io::BufWriter::new(fs::File::create(&part).map_err(|x| e(&x))?));
        let o = zip::write::SimpleFileOptions::default().large_file(true);
        for (n, f) in list.iter().enumerate() {
            if !tick(&tf!("File {0} of {1}", n + 1, list.len()), n as f32 / list.len() as f32) {
                return Err(crate::net::CANCELLED.to_string());
            }
            z.start_file(f.to_string_lossy().replace('\\', "/"), o).map_err(|x| e(&x))?;
            let mut from = fs::File::open(world.join(f)).map_err(|x| e(&x))?;
            io::copy(&mut from, &mut z).map_err(|_| "Minecraft is using this world. Leave the world, then back it up.".to_string())?;
        }
        // Unwritten data must fail the backup now: a restore relies on it.
        let out = z.finish().map_err(|x| e(&x))?.into_inner().map_err(|x| e(x.error()))?;
        out.sync_all().map_err(|x| e(&x))?;
        Ok(())
    })();
    match done {
        Ok(()) => fs::rename(&part, to).map_err(|x| e(&x)),
        Err(x) => {
            let _ = fs::remove_file(&part);
            Err(x)
        }
    }
}
/// The backups of one world, the newest first.
pub(super) fn backups_of(keep: &Path) -> Vec<PathBuf> {
    let (Some(all), Some(world)) = (keep.parent(), keep.file_name()) else { return vec![] };
    read_backups(all).into_iter().filter(|b| b.world == world.to_string_lossy()).map(|b| b.file).collect()
}
pub(super) fn read_backups(dir: &Path) -> Vec<Backup> {
    let mut b: Vec<Backup> = fs::read_dir(dir).into_iter().flatten().flatten().flat_map(|d| {
        let world = d.file_name().to_string_lossy().into_owned();
        fs::read_dir(d.path()).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "zip")).filter_map(move |f| Some(Backup { file: f.path(), world: world.clone(), made: f.metadata().ok()?.modified().ok()?, size: f.metadata().ok()?.len(), pictured: f.path().with_extension("png").is_file(), from: None }))
    }).collect();
    b.sort_by_key(|b| std::cmp::Reverse(b.made));
    b
}
/// What went wrong, in words, when the log says something known.
fn diagnose(log: &str) -> Option<&'static str> {
    const KNOWN: [(&str, &str); 9] = [
        ("OutOfMemoryError", "Minecraft ran out of memory. Give this instance more in Options."),
        ("Incompatible mods found", "Some mods don't fit together. The lines below name them; update or turn one off in Content."),
        ("ModResolutionException", "Some mods don't fit together. The lines below name them; update or turn one off in Content."),
        ("Missing or unsupported mandatory dependencies", "A mod needs another mod that isn't here. The lines below name it; add it from Browse."),
        ("requires any version of", "A mod needs another mod that isn't here. The lines below name it; add it from Browse."),
        ("Pixel format not accelerated", "The graphics driver could not start the game. Update your graphics driver."),
        ("GLFW error 65542", "The graphics driver could not start the game. Update your graphics driver."),
        ("UnsupportedClassVersionError", "This needs a different Java. Clear the Java choice in Options to use the right one."),
        ("Could not reserve enough space", "This PC doesn't have that much free memory. Give the instance less in Options."),
    ];
    KNOWN.iter().find(|k| log.contains(k.0)).map(|k| k.1)
}

impl App {
    pub(super) fn tab(&mut self, t: Tab) {
        let Some(i) = self.current().cloned() else { return };
        self.manage.tab = Some(t);
        self.manage.of = i.id.clone();
        self.reload_items();
        if i.loader == Loader::Bedrock {
            return self.bedrock_tab(t, &i);
        }
        let game = self.store.game_dir(&i.id);
        match t {
            Tab::Content => {
                self.mods.hunt = self.place(&i).hunt();
                self.name_mods(&i.id);
                // Horizon's library takes mods back, so its instances are looked at without being asked, once each time Overgrove runs.
                if i.loader == Loader::Horizon && self.mods.looked.insert(i.id.clone()) {
                    self.check_updates();
                }
            }
            Tab::Worlds => self.read_worlds(),
            Tab::Friends => self.open_friends(&i),
            Tab::Client => {
                self.read_client(&i.id);
                self.read_packs(&i.id);
            }
            Tab::Pictures => {
                let game_shots = game.clone();
                self.later(
                    move || {
                        let mut s: Vec<(SystemTime, PathBuf)> = fs::read_dir(game_shots.join("screenshots")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "png")).filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p))).collect();
                        s.sort_by(|a, b| b.cmp(a));
                        s.into_iter().map(|s| s.1).collect()
                    },
                    |a, s| a.manage.shots = Some(s),
                );
            }
            Tab::Log => {
                let ours = self.store.log_path(&i.id);
                let game_crashes = game.clone();
                self.later(
                    move || {
                        use io::{Read, Seek};
                        // The game's own log is plain text; ours also has what happened before the game could write.
                        let own = game.join("logs").join("latest.log");
                        let newer = |a: &Path, b: &Path| a.metadata().and_then(|m| m.modified()).ok() >= b.metadata().and_then(|m| m.modified()).ok().map(|t| t - std::time::Duration::from_secs(20));
                        let p = if own.exists() && newer(&own, &ours) { own } else { ours };
                        let mut b = vec![];
                        if let Ok(mut f) = fs::File::open(p) {
                            let n = f.metadata().map_or(0, |m| m.len());
                            let _ = f.seek(io::SeekFrom::Start(n.saturating_sub(200 << 10)));
                            let _ = f.read_to_end(&mut b);
                        }
                        String::from_utf8_lossy(&b).lines().map(|l| l.replace('\t', "    ").chars().take(400).collect()).collect::<Vec<String>>()
                    },
                    |a, l| a.manage.log = Some(l),
                );
                self.later(
                    move || {
                        let mut c: Vec<(SystemTime, PathBuf)> = fs::read_dir(game_crashes.join("crash-reports"))
                            .into_iter()
                            .flatten()
                            .flatten()
                            .map(|e| e.path())
                            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("txt")))
                            .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
                            .collect();
                        c.sort_by(|a, b| b.cmp(a));
                        c.into_iter().map(|(t, p)| (p, t)).collect()
                    },
                    |a, c| a.manage.crashes = Some(c),
                );
            }
            Tab::Options => {
                let m = &mut self.manage;
                m.name.set(&i.name);
                m.group.set(&i.group);
                m.java.set(i.java.as_deref().unwrap_or(""));
                m.args.set(&i.jvm_args);
                m.width.set(&i.window.map_or(String::new(), |w| w[0].to_string()));
                m.height.set(&i.window.map_or(String::new(), |w| w[1].to_string()));
                let root = self.store.root.clone();
                self.later(move || detect_javas(&root), |a, j| a.manage.javas = Some(j));
            }
        }
    }
    pub(super) fn read_worlds(&mut self) {
        let Some(i) = self.current() else { return };
        if i.loader == Loader::Bedrock {
            let i = i.clone();
            return self.read_bedrock(&i);
        }
        let (game, backups) = (self.store.game_dir(&i.id), self.store.root.join("backups").join(&i.id));
        let restoring = self.busy(&format!("restore {}", i.id));
        let cloud = self.store.settings.cloud_folder.clone();
        self.later(
            move || {
                if !restoring {
                    super::timeline::recover(&game.join("saves"));
                }
                let mut w: Vec<World> = fs::read_dir(game.join("saves")).into_iter().flatten().flatten().filter(|e| e.path().join("level.dat").exists() && !e.file_name().to_string_lossy().starts_with(".overgrove-")).map(|e| World { folder: e.file_name().to_string_lossy().into_owned(), size: folder_size(&e.path()), played: e.path().join("level.dat").metadata().and_then(|m| m.modified()).ok() }).collect();
                w.sort_by_key(|w| std::cmp::Reverse(w.played));
                let mut b = read_backups(&backups);
                b.extend(super::cloud::found(&cloud, false));
                (w, b)
            },
            |a, w| a.manage.worlds = Some(w),
        );
    }
    /// Asks Modrinth about newer versions of everything here, and names files it knows.
    pub(super) fn check_updates(&mut self) {
        let Some(i) = self.current().cloned() else { return };
        if self.manage.checking || self.items.is_empty() {
            return;
        }
        self.manage.checking = true;
        let place = self.place(&i);
        let is_horizon = i.loader == Loader::Horizon;
        let id_updates = i.id.clone();
        self.later(
            move || (id_updates, if is_horizon { crate::horizon_mods::check_updates(&place) } else { place.check() }),
            |a, (of, r)| {
                a.manage.checking = false;
                match r {
                    Ok(items) if a.items_of == of => {
                        let n = items.iter().filter(|i| i.newer.is_some()).count();
                        a.manage.checked = Some(if n == 0 { "Everything is up to date".into() } else { tf!("{0} to update", count(n as u64, "thing")) });
                        if let Some(i) = items.iter().find(|i| !i.withdrawn.is_empty()) {
                            a.say(tf!("Horizon's library withdrew {0}, so it is switched off. {1}", i.title, i.withdrawn));
                        }
                        a.items = items;
                    }
                    Ok(_) => {}
                    Err(e) => a.say(e),
                }
            },
        );
        if !is_horizon {
            let place2 = self.place(&i);
            let id_issues = i.id.clone();
            self.later(
                move || (id_issues, place2.check_issues()),
                |a, (of, r)| {
                    if a.items_of == of {
                        if let Ok(list) = r {
                            a.manage.issues = Some(list);
                        }
                    }
                },
            );
        }
    }
    pub(super) fn update(&mut self, which: Vec<Item>) {
        let Some(i) = self.current().cloned() else { return };
        let why = if let [one] = &which[..] { tf!("Before updating {0}", one.title) } else { tf!("Before updating {0} things", which.len()) };
        if let Err(e) = self.place(&i).keep(&i, &why) {
            self.say(e);
            return;
        }
        let is_horizon = i.loader == Loader::Horizon;
        for n in which {
            let Some(v) = n.newer.clone() else { continue };
            let place = self.place(&i);
            let world = n.file.strip_prefix("saves/").and_then(|f| f.split_once('/')).map(|f| f.0.to_string());
            let (kind, project) = (n.kind, n.project.clone());
            let item = n.clone();
            self.job(
                &project.clone(),
                &tf!("Updating {0}", n.title),
                move |tick| {
                    if is_horizon {
                        crate::horizon_mods::install(&place, &crate::horizon_mods::fetch_index(&place)?, &item.project, tick).map(|()| vec![item.title.clone()])
                    } else {
                        place.install(kind, &project, Some(*v), world.as_deref(), tick)
                    }
                },
                |a, _| {
                    a.manage.checked = None;
                    a.reload_items();
                },
            );
            self.jobs.works_on(&n.project, &i.id);
        }
    }

    /// The large panel beside the list of instances.
    pub(super) fn manage(&mut self, u: &mut Ui, g: &mut Gfx, c: Rect, i: &Instance) {
        let t = u.theme;
        let Some(tab) = self.manage.tab else { return };
        if self.manage.of != i.id {
            (self.manage.worlds, self.manage.shots, self.manage.log, self.manage.crashes, self.manage.javas, self.manage.issues, self.manage.checked) = (None, None, None, None, None, None, None);
            self.manage.adding_profile = false;
            self.tab(tab);
        }
        let bedrock = i.loader == Loader::Bedrock;
        let tab = self.manage.tab.unwrap_or(tab);
        // The chosen instance may not have the tab that was open.
        let tab = if tab == Tab::Client && (bedrock || i.loader == Loader::Horizon) { Tab::Content } else { tab };
        u.panel(c, 28.0);
        let pw = u.button_width("Play", true, false);
        let x = c.x + c.w - 20.0 - pw;
        if self.play_button(u, "play managed", r(x - 50.0, c.y + 20.0, pw, 44.0), "play", "Play", Some(i)) {
            self.start(&i.id, None);
        }
        // Here too: this panel covers the card that has it, and stays open while a game runs.
        let mut bw = u.button_width("Build island", false, false);
        // A narrow window: when the name would be cut, this button keeps only its picture.
        let small = x - bw - 6.0 - c.x - 134.0 < u.measure(&i.name, 19.0, true);
        if small {
            bw = 44.0;
        }
        let x = x - bw - 6.0;
        if u.button("build managed", r(x - 50.0, c.y + 20.0, bw, 44.0), Kind::Quiet, small.then_some("edit"), if small { "" } else { "Build island" }, if small { "Build island" } else { "Customize this island in 3D" }, self.textures) {
            self.open_island_editor(g);
        }
        if u.button("done managing", r(c.x + c.w - 62.0, c.y + 20.0, 44.0, 44.0), Kind::Ghost, Some("close"), "", "Done", true) {
            self.manage.tab = None;
        }
        self.block_icon(u, &i.biome, c.x + 20.0, c.y + 20.0, 44.0);
        u.text(&i.name, c.x + 76.0, c.y + 20.0, x - c.x - 134.0, 19.0, true, t.ink);
        u.text(&describe(i), c.x + 76.0, c.y + 45.0, x - c.x - 134.0, 13.0, false, t.soft);
        let mut x = c.x + 18.0;
        let named: Vec<(Tab, String)> = [Tab::Content, Tab::Worlds, Tab::Pictures, Tab::Friends, Tab::Options, Tab::Client].into_iter().filter(|q| (!bedrock || *q == Tab::Options || super::bedrock::has_tab(*q)) && (*q != Tab::Client || !bedrock && i.loader != Loader::Horizon)).map(|q| (q, if bedrock && q == Tab::Content { "Add-ons".to_string() } else { format!("{q:?}") })).collect();
        // Long words give up the room inside their tabs before the last tab leaves the panel.
        let words: f32 = named.iter().map(|n| u.measure(&n.1, 15.0, true)).sum();
        let fit = (c.w - 36.0 - words) / named.len() as f32 - 2.0;
        // Too long even when packed: with two rows there is room again.
        let pad = if fit < 8.0 { 20.0 } else { fit.min(24.0).floor() };
        let mut row = c.y + 80.0;
        for (q, n) in named {
            let cw = u.measure(&n, 15.0, true) + pad;
            // Still too wide: the rest of the tabs go on a second row.
            if x + cw > c.x + c.w - 16.0 {
                (x, row) = (c.x + 18.0, row + 42.0);
            }
            if self.choice(u, &n, r(x, row, cw, 38.0), q == tab || q == Tab::Options && tab == Tab::Log) {
                u.scroll_to("managed", 0.0);
                self.tab(q);
            }
            x += cw + 2.0;
        }
        let mut v = r(c.x + 12.0, row + 50.0, c.w - 24.0, c.y + c.h - row - 62.0);
        if !bedrock && matches!(tab, Tab::Options | Tab::Log) {
            let mut x = v.x + 6.0;
            for (n, to, java) in [("General", Tab::Options, false), ("Java", Tab::Options, true), ("Fix problems", Tab::Log, false)] {
                let b = r(x, v.y, u.measure(n, 14.0, true) + 22.0, 32.0);
                let on = tab == to && (to == Tab::Log || self.manage.java_page == java);
                let k = id(n) ^ 47;
                let (hover, _, chosen) = u.hit(k, b);
                if on || hover {
                    u.fill(b, 11.0, t.sunk);
                }
                u.state(k, on);
                u.centred(n, b, 14.0, true, if on { t.ink } else { t.soft });
                u.focus_ring(k, b, 11.0);
                if chosen {
                    u.scroll_to("managed", 0.0);
                    self.manage.java_page = java;
                    self.tab(to);
                }
                x += b.w + 4.0;
            }
            (v.y, v.h) = (v.y + 44.0, v.h - 44.0);
        }
        match tab {
            Tab::Worlds if bedrock => self.bedrock_worlds(u, v, i),
            Tab::Options if bedrock => self.bedrock_options(u, v, i),
            _ if bedrock => self.add_ons(u, v, i),
            Tab::Content => self.content(u, v, i),
            Tab::Worlds => self.worlds(u, v, i),
            Tab::Pictures => self.pictures(u, v, i),
            Tab::Log => self.log(u, v, i),
            Tab::Friends => self.friends_tab(u, v, i),
            Tab::Client => self.client_tab(u, v, i),
            Tab::Options => self.options(u, v, i),
        }
    }

    fn content(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let bw = u.button_width("Add", true, false);
        let mut x = v.x + v.w - 8.0 - bw;
        if u.button("add content", r(x, v.y, bw, 42.0), Kind::Primary, Some("plus"), "Add", "", true) {
            self.go(Page::Browse);
        }
        let ow = u.button_width("Optimize", true, false);
        x -= ow + 6.0;
        if u.button("optimize", r(x, v.y, ow, 42.0), Kind::Quiet, Some("bolt"), "Optimize", "", true) {
            self.open(Sheet::Optimize);
        }
        x -= 48.0;
        if u.button("earlier setups", r(x, v.y, 42.0, 42.0), Kind::Quiet, Some("undo"), "", "Earlier mod setups", true) {
            self.open(Sheet::Earlier);
        }
        let new: Vec<Item> = self.items.iter().filter(|i| i.newer.is_some()).cloned().collect();
        let (label, on) = if self.manage.checking { ("Checking".to_string(), false) } else if new.is_empty() { ("Check updates".into(), !self.items.is_empty()) } else { (tf!("Update all ({0})", new.len()), true) };
        let cw = u.button_width(&label, true, false);
        x -= cw + 6.0;
        // In longer languages the third button takes a second row.
        let mut row = v.y;
        if x < v.x + 6.0 {
            (x, row) = (v.x + v.w - 8.0 - cw, v.y + 48.0);
        }
        if u.button("updates", r(x, row, cw, 42.0), if new.is_empty() { Kind::Quiet } else { Kind::Primary }, Some("sync"), &label, "", on) {
            if new.is_empty() { self.check_updates() } else { self.update(new) }
        }
        let words = self.manage.checked.clone().unwrap_or_else(|| match self.items.len() { 0 => String::new(), n => count(n as u64, "thing").to_string() });
        u.text(&words, v.x + 12.0, row + 12.0, x - v.x - 20.0, 14.0, false, t.soft);
        let mut top_y = row + 50.0;
        // Visual Profiles (One-Click Loadouts)
        if !self.items.is_empty() {
            let mut px = v.x + 8.0;
            let profiles = i.profiles.clone();
            for prof in &profiles {
                let cw = u.measure(&prof.name, 13.0, true) + 20.0;
                if px + cw > v.x + v.w - 110.0 {
                    break;
                }
                let on = i.active_profile == prof.name;
                if self.choice(u, &prof.name, r(px, top_y, cw, 32.0), on) {
                    let place = self.place(i);
                    let mut errs = false;
                    for item in &self.items {
                        let want_off = prof.disabled_files.contains(&item.file);
                        if item.off != want_off {
                            if place.toggle(item).is_err() {
                                errs = true;
                            }
                        }
                    }
                    let pname = prof.name.clone();
                    self.record(|inst| inst.active_profile = pname.clone());
                    self.reload_items();
                    if errs {
                        self.say("Some items could not be toggled because the game is using them.");
                    } else {
                        self.say(tf!("Applied preset \"{0}\".", prof.name));
                    }
                }
                px += cw + 4.0;
            }
            if !i.active_profile.is_empty() && profiles.iter().any(|p| p.name == i.active_profile) {
                if u.button("del preset", r(px, top_y, 32.0, 32.0), Kind::Ghost, Some("trash"), "", "Delete active preset", true) {
                    let active = i.active_profile.clone();
                    self.record(|inst| {
                        inst.profiles.retain(|p| p.name != active);
                        inst.active_profile.clear();
                    });
                }
                px += 36.0;
            }
            if self.manage.adding_profile {
                let sw = u.button_width("Save", false, false);
                let fw = (v.x + v.w - 16.0 - px - sw - 6.0).clamp(90.0, 170.0);
                let enter = u.field("preset name", r(px, top_y, fw, 32.0), &mut self.manage.profile_name, "Preset name", None);
                let can_save = !self.manage.profile_name.text.trim().is_empty();
                if (u.button("save preset", r(px + fw + 6.0, top_y, sw, 32.0), Kind::Primary, None, "Save", "", can_save) || enter) && can_save {
                    let pname = self.manage.profile_name.text.trim().to_string();
                    let disabled_files: Vec<String> = self.items.iter().filter(|it| it.off).map(|it| it.file.clone()).collect();
                    self.record(|inst| {
                        inst.profiles.retain(|p| p.name != pname);
                        inst.profiles.push(overgrove_core::VisualProfile { name: pname.clone(), disabled_files });
                        inst.active_profile = pname;
                    });
                    self.manage.profile_name.set("");
                    self.manage.adding_profile = false;
                }
            } else {
                let pw = u.button_width("Save preset", true, false);
                if u.button("new preset", r(px, top_y, pw, 32.0), Kind::Quiet, Some("plus"), "Save preset", "", true) {
                    self.manage.adding_profile = true;
                    self.manage.profile_name.set("");
                }
                // The first list has no row of its own yet.
                let lw = u.button_width("New list", true, false);
                if i.lists.is_empty() && u.button("first list", r(px + pw + 6.0, top_y, lw, 32.0), Kind::Quiet, Some("plus"), "New list", "Things you switch on and off together", true) {
                    self.open(Sheet::List(None));
                }
            }
            top_y += 40.0;
        }
        if !self.items.is_empty() && !i.lists.is_empty() {
            top_y += self.lists_row(u, v.x + 8.0, top_y, v.w - 16.0, i);
        }
        // A search leaves mods off, so it stays in sight until it ends.
        if self.mods.hunt.is_some() {
            u.fill(r(v.x + 8.0, top_y, v.w - 16.0, 50.0), 15.0, t.sunk);
            let bw = u.button_width("Continue", false, false);
            u.text("Looking for the broken mod, so some are off.", v.x + 22.0, top_y + 16.0, v.w - bw - 60.0, 14.0, true, t.ink);
            if u.button("continue hunt", r(v.x + v.w - 16.0 - bw, top_y + 8.0, bw, 34.0), Kind::Primary, None, "Continue", "", true) {
                self.open(Sheet::Hunt);
            }
            top_y += 58.0;
        }
        // Mod Conflict & Missing Dependency Banner
        if let Some(issues) = self.manage.issues.clone().filter(|list| !list.is_empty()) {
            let shown = issues.len().min(3);
            let missing_ids: Vec<(String, String)> = issues
                .iter()
                .filter(|x| x.kind == crate::modrinth::IssueKind::MissingRequired)
                .map(|x| (x.target_id.clone(), x.target_title.clone()))
                .collect();
            let bh = 22.0 + shown as f32 * 22.0 + if missing_ids.is_empty() { 0.0 } else { 10.0 };
            u.fill(r(v.x + 8.0, top_y, v.w - 16.0, bh), 15.0, t.sunk);
            let iw_btn = if missing_ids.is_empty() { 0.0 } else { u.button_width("Install missing", false, false) + 12.0 };
            for (idx, issue) in issues.iter().take(3).enumerate() {
                let msg = match issue.kind {
                    crate::modrinth::IssueKind::MissingRequired => tf!("{0} requires {1}", issue.source_title, issue.target_title),
                    crate::modrinth::IssueKind::Incompatible => tf!("{0} conflicts with {1}", issue.source_title, issue.target_title),
                };
                u.text(&msg, v.x + 20.0, top_y + 11.0 + idx as f32 * 22.0, v.w - 40.0 - iw_btn, 13.0, true, t.bad);
            }
            if !missing_ids.is_empty() {
                let bw = u.button_width("Install missing", false, false);
                if u.button("install missing deps", r(v.x + v.w - 18.0 - bw, top_y + (bh - 34.0) / 2.0, bw, 34.0), Kind::Primary, None, "Install missing", "", !self.busy("install deps")) {
                    let place = self.place(i);
                    self.job(
                        "install deps",
                        "Installing missing dependencies",
                        move |tick| {
                            let mut added = Vec::new();
                            for (pid, _) in missing_ids {
                                added.extend(place.install(What::Mod, &pid, None, None, tick)?);
                            }
                            Ok(added)
                        },
                        |a, _| {
                            a.manage.issues = None;
                            a.reload_items();
                        },
                    );
                    self.jobs.works_on("install deps", &i.id);
                }
            }
            top_y += bh + 8.0;
        }
        let view = r(v.x, top_y, v.w, (v.y + v.h - top_y).max(60.0));
        if self.items.is_empty() {
            let s = if i.loader == Loader::Vanilla { "Nothing added yet. Resource packs work as it is; the first mod you choose also sets up a mod loader." } else { "Nothing added yet. Choose Add to find mods, packs and shaders." };
            u.block(s, view.x + 12.0, view.y + 12.0, view.w - 24.0, 15.0, false, t.soft);
            return;
        }
        const ROW: f32 = 62.0;
        let horizon = i.loader == Loader::Horizon;
        // Headings take a row of their own.
        let mut rows: Vec<Option<Item>> = vec![];
        let mut heads = vec![];
        for k in [What::Mod, What::ResourcePack, What::Shader, What::DataPack] {
            let these: Vec<Item> = self.items.iter().filter(|i| i.kind == k).cloned().collect();
            if !these.is_empty() {
                heads.push((rows.len(), format!("{}, {}", k.plural(), these.len())));
                rows.push(None);
                rows.extend(these.into_iter().map(Some));
            }
        }
        let off = u.scroll("managed", view, rows.len() as f32 * ROW);
        u.clip_to(Some(view));
        for (n, i) in rows.iter().enumerate().skip((off / ROW) as usize).take((view.h / ROW) as usize + 2) {
            let b = r(view.x, view.y + n as f32 * ROW - off, view.w - 10.0, ROW);
            let Some(i) = i else {
                let h = &heads.iter().find(|h| h.0 == n).unwrap().1;
                u.text(h, b.x + 12.0, b.y + 32.0, b.w - 24.0, 15.0, true, t.ink);
                continue;
            };
            let outer = u.alpha;
            if i.off {
                u.alpha *= 0.55;
            }
            self.picture(u, i.icon.as_deref().unwrap_or(""), 96, r(b.x + 12.0, b.y + 9.0, 44.0, 44.0), 11.0);
            let tw = b.w - if i.newer.is_some() { 296.0 } else { 250.0 };
            u.text(&i.title, b.x + 70.0, b.y + 12.0, tw, 15.0, true, t.ink);
            let line = if !i.withdrawn.is_empty() { format!("{} {}", if i.off { "Switched off." } else { "Withdrawn." }, i.withdrawn) } else { match (&i.newer, i.number.is_empty()) { (Some(v), _) => tf!("{0} can become {1}", i.number, v.version_number), (_, true) => "Added by hand".into(), _ => i.number.clone() } };
            let lw = u.measure(&line, 13.0, false);
            u.text(&line, b.x + 70.0, b.y + 34.0, tw, 13.0, false, if !i.withdrawn.is_empty() { t.bad } else if i.newer.is_some() { t.leaf_ink } else { t.soft });
            u.alpha = outer;
            self.mod_label(u, i, b.x + 70.0 + lw.min(tw) + 10.0, b.y + 34.0);
            let mut x = b.x + b.w - 50.0;
            if u.button(&format!("bin {}", i.file), r(x, b.y + 10.0, 42.0, 42.0), Kind::Ghost, Some("trash"), "", &tf!("Remove {0}", i.title), true) {
                let of = self.current().cloned();
                if let Some(e) = of.and_then(|o| self.place(&o).remove(i).err()) {
                    self.say(e);
                }
                self.reload_items();
            }
            if i.newer.is_some() {
                x -= 46.0;
                if u.button(&format!("new {}", i.file), r(x, b.y + 10.0, 42.0, 42.0), Kind::Ghost, Some("sync"), "", &tf!("Update {0}", i.title), !self.busy(&i.project)) {
                    self.update(vec![i.clone()]);
                }
            }
            if i.newer.is_some() && !horizon && u.button(&format!("news {}", i.file), r(b.x + b.w - 212.0, b.y + 10.0, 42.0, 42.0), Kind::Ghost, Some("news"), "", &tf!("What's new in {0}", i.title), true) {
                self.show_changes(i);
            }
            if u.switch(&format!("on {}", i.file), r(b.x + b.w - 170.0 + if i.newer.is_some() { 0.0 } else { 46.0 }, b.y + 9.0, 70.0, 44.0), "", "", !i.off) && !self.ask_before_on(i) {
                let of = self.current().cloned();
                if let Some(e) = of.and_then(|o| self.place(&o).toggle(i).err()) {
                    self.say(e);
                }
                self.reload_items();
            }
            u.named(id(&format!("on {}", i.file)), &tf!("{0} is on", i.title));
        }
        u.clip_to(None);
    }

    fn worlds(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let Some((worlds, backups)) = self.manage.worlds.take() else {
            u.text("Reading your worlds", v.x + 12.0, v.y + 12.0, v.w, 15.0, false, t.soft);
            return;
        };
        let game = self.store.game_dir(&i.id);
        let (bw, mw, kw) = (u.button_width("Back up", false, false), u.button_width("Map", false, false), u.button_width("Check", false, false));
        // With long words the buttons leave the name no room, so they go under it.
        let narrow = v.w - 10.0 - bw - mw - kw - 136.0 < 170.0;
        let row = if narrow { 110.0 } else { 66.0 };
        // Even on their own row they may need to be smaller.
        let fit = ((v.w - 134.0) / (bw + mw + kw)).min(1.0);
        let (bw, mw, kw) = (bw * fit, mw * fit, kw * fit);
        let here: Vec<String> = worlds.iter().map(|w| w.folder.clone()).collect();
        // With no world at all, the words above need their room first.
        let gap = if worlds.is_empty() && backups.is_empty() { 60.0 } else { 0.0 };
        // Their names and what they are for, before the list.
        const GUIDE: f32 = 150.0;
        let extra = gap + self.shared_rows(u, v, 0.0, i, &here, false);
        let off = u.scroll("managed", v, worlds.len() as f32 * row + extra + GUIDE + super::timeline::height(&backups));
        u.clip_to(Some(v));
        let mut y = v.y - off;
        let cw = u.button_width("Cloud folder", false, false);
        let tw = v.w - cw - 44.0;
        for (n, (name, words)) in [
            ("Host in turns", "Share a world with friends: press the friends button beside it."),
            ("World doctor", "Finds and repairs damage: press Check beside a world."),
            ("Cloud backups", "Copies each new backup to OneDrive, Dropbox or any folder."),
        ].into_iter().enumerate() {
            let line = y + n as f32 * 48.0;
            u.text(name, v.x + 12.0, line + 6.0, tw, 15.0, true, t.ink);
            u.text(words, v.x + 12.0, line + 27.0, if n == 2 { tw } else { v.w - 24.0 }, 13.0, false, t.soft);
        }
        if u.button("worlds cloud", r(v.x + v.w - 18.0 - cw, y + 101.0, cw, 40.0), Kind::Quiet, None, "Cloud folder", "", true) {
            self.part = super::settings::Part::Overgrove;
            self.open(Sheet::Settings);
            u.scroll_to("settings part", 0.0);
            u.mark = Some(Mark { words: "Copy world backups to a cloud folder", left: 2.0 });
        }
        y += GUIDE;
        if gap > 0.0 {
            u.block("No worlds yet. Those you make in Minecraft appear here, and you can back them up.", v.x + 12.0, y + 8.0, v.w - 24.0, 15.0, false, t.soft);
        }
        for w in &worlds {
            let b = r(v.x, y, v.w - 10.0, row);
            y += row;
            let room = if narrow { b.w - 24.0 } else { b.w - bw - mw - kw - 136.0 };
            let by = b.y + if narrow { 60.0 } else { 12.0 };
            u.text(&w.folder, b.x + 12.0, b.y + 13.0, room, 16.0, true, t.ink);
            u.text(&format!("{}, {}", w.played.map_or_else(|| crate::lang::t("Never saved").into_owned(), when), megabytes(w.size)), b.x + 12.0, b.y + 37.0, room, 13.0, false, t.soft);
            if u.button(&format!("world {}", w.folder), r(b.x + b.w - 50.0, by, 42.0, 42.0), Kind::Ghost, Some("folder"), "", "Open folder", true) {
                win::open(&game.join("saves").join(&w.folder));
            }
            if u.button(&format!("check {}", w.folder), r(b.x + b.w - 120.0 - bw - mw - kw, by, kw, 42.0), Kind::Quiet, None, "Check", "Look for damage in this world", !self.busy(&format!("doctor {}", w.folder))) {
                self.check_world(i, &w.folder);
            }
            if u.button(&format!("map {}", w.folder), r(b.x + b.w - 112.0 - bw - mw, by, mw, 42.0), Kind::Quiet, None, "Map", "", true) {
                self.open_map(&w.folder);
            }
            if u.button(&format!("turns {}", w.folder), r(b.x + b.w - 96.0, by, 42.0, 42.0), Kind::Ghost, Some("friends"), "", "Host in turns with friends", true) {
                self.open_shared(&i.id, &w.folder);
            }
            let key = format!("back up {}", w.folder);
            if u.button(&key, r(b.x + b.w - 104.0 - bw, by, bw, 42.0), Kind::Quiet, None, "Back up", "", !self.busy(&key)) {
                let to = super::timeline::free_name(&self.store.root.join("backups").join(&i.id).join(&w.folder), &super::timeline::stamp());
                let from = game.join("saves").join(&w.folder);
                let name = w.folder.clone();
                let root = self.store.root.clone();
                self.job(&key, &tf!("Backing up {0}", name), move |tick| back_up(&from, &to, tick).map(|()| {
                    super::timeline::picture(&from, &to);
                    overgrove_core::cloud::made(&root, &to);
                }), move |a, _| {
                    a.read_worlds();
                    a.say(tf!("{0} is backed up.", name));
                });
            }
        }
        self.shared_rows(u, v, y + gap, i, &here, true);
        y += extra;
        self.timeline(u, v, y, i, &backups);
        u.clip_to(None);
        self.manage.worlds = Some((worlds, backups));
    }

    fn pictures(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let game = self.store.game_dir(&i.id);
        let rw = u.button_width("Refresh", true, false);
        let ow = u.button_width("Open folder", true, false);
        if u.button("refresh shots", r(v.x + v.w - 8.0 - rw, v.y, rw, 36.0), Kind::Quiet, Some("sync"), "Refresh", "", true) {
            self.tab(Tab::Pictures);
        }
        if u.button("open shots dir", r(v.x + v.w - 14.0 - rw - ow, v.y, ow, 36.0), Kind::Quiet, Some("folder"), "Open folder", "", true) {
            let dir = game.join("screenshots");
            let _ = fs::create_dir_all(&dir);
            win::open(&dir);
        }
        let pw = u.button_width("Take photo", false, false);
        if u.button("open photo", r(v.x + v.w - 20.0 - rw - ow - pw, v.y, pw, 36.0), Kind::Quiet, None, "Take photo", "Take a picture of your player", true) {
            self.open_photo();
        }
        let Some(shots) = self.manage.shots.clone() else {
            u.text("Looking for screenshots", v.x + 12.0, v.y + 46.0, v.w, 15.0, false, t.soft);
            return;
        };
        let count_text = match shots.len() {
            0 => "No screenshots yet".into(),
            n => count(n as u64, "screenshot").to_string(),
        };
        u.text(&count_text, v.x + 12.0, v.y + 10.0, v.w - rw - ow - pw - 42.0, 14.0, false, t.soft);
        let view = r(v.x, v.y + 46.0, v.w, (v.h - 46.0).max(60.0));
        if shots.is_empty() {
            u.block("Press F2 while you play and your screenshots appear here.", view.x + 12.0, view.y + 12.0, view.w - 24.0, 15.0, false, t.soft);
            return;
        }
        let cols = (view.w / 230.0).floor().max(2.0);
        let gw = (view.w - 22.0 - (cols - 1.0) * 10.0) / cols;
        let gh = gw * 9.0 / 16.0;
        let off = u.scroll("managed", view, (shots.len() as f32 / cols).ceil() * (gh + 10.0));
        u.clip_to(Some(view));
        for (n, s) in shots.iter().enumerate() {
            let b = r(view.x + 6.0 + (n as f32 % cols) * (gw + 10.0), view.y + (n as f32 / cols).floor() * (gh + 10.0) - off, gw, gh);
            if b.y + gh < view.y || b.y > view.y + view.h {
                continue;
            }
            let key = s.to_string_lossy();
            self.picture(u, &key, 420, b, 13.0);
            let k = id(&key);
            let (hover, _, chosen) = u.hit(k, b);
            let name = s.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            u.named(k, &tf!("Screenshot {0}", name));
            u.focus_ring(k, b, 13.0);
            let copy_r = r(b.x + b.w - 40.0, b.y + 8.0, 32.0, 32.0);
            let open_r = r(b.x + b.w - 76.0, b.y + 8.0, 32.0, 32.0);
            if hover || copy_r.has(u.mouse) || open_r.has(u.mouse) {
                u.fill(r(b.x, b.y + b.h - 28.0, b.w, 28.0), 10.0, [t.panel[0], t.panel[1], t.panel[2], 0.85]);
                u.text(&name, b.x + 10.0, b.y + b.h - 22.0, b.w - 20.0, 12.0, true, t.ink);
                if u.button(&format!("copy shot {n}"), copy_r, Kind::Quiet, Some("copy"), "", "Copy image to clipboard", true) {
                    let ok = win::copy_image(s);
                    self.say(if ok { tf!("Copied {0} to clipboard.", name) } else { "Could not copy image to clipboard.".into() });
                } else if u.button(&format!("open shot {n}"), open_r, Kind::Quiet, Some("folder"), "", "Open file", true) {
                    win::open(s);
                }
            } else if chosen {
                win::open(s);
            }
        }
        u.clip_to(None);
    }

    pub(super) fn repair(&mut self, i: &Instance) {
        if self.in_use(&i.id) {
            return;
        }
        let of = i.clone();
            let root = self.store.root.clone();
            self.job("option repair", &tf!("Repairing {0}", i.name), move |tick| repair(&root, &of, tick), |a, r| a.say(if r.fixed == 0 { tf!("All {0} files are fine.", r.checked) } else { tf!("Repaired {0} of {1} files. Your worlds and mods were not touched.", r.fixed, r.checked) }));
    }
    fn log(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let Some(lines) = self.manage.log.take() else {
            u.text("Reading the log", v.x + 12.0, v.y + 12.0, v.w, 15.0, false, t.soft);
            return;
        };
        let mut x = v.x + v.w - 8.0;
        for (key, label, icon) in [("open log", "Open", "folder"), ("share log", "Share", "import"), ("copy log", "Copy", "copy"), ("read log", "Refresh", "sync")] {
            let bw = u.button_width(label, true, false);
            x -= bw;
            if u.button(key, r(x, v.y, bw, 42.0), Kind::Quiet, Some(icon), label, "", (!lines.is_empty() && !self.busy(key)) || key == "read log") {
                match key {
                    "open log" => {
                        let own = self.store.game_dir(&i.id).join("logs").join("latest.log");
                        win::open(&if own.exists() { own } else { self.store.log_path(&i.id) });
                    }
                    "share log" => {
                        let cleaned = crate::report::clean(&lines.join("\n"));
                        self.later(
                            move || -> Result<String, String> {
                                let v: serde_json::Value = crate::net::post_form("https://api.mclo.gs/1/log", &[("content", &cleaned)])?;
                                if v["success"].as_bool() == Some(true) {
                                    v["url"].as_str().map(String::from).ok_or_else(|| "No URL returned from mclo.gs.".into())
                                } else {
                                    Err(v["error"].as_str().unwrap_or("mclo.gs rejected the log.").into())
                                }
                            },
                            |a, r| match r {
                                Ok(url) => {
                                    let _ = win::copy(&url);
                                    a.say(tf!("Log link copied: {0}", url));
                                }
                                Err(e) => a.say(e),
                            },
                        );
                    }
                    "copy log" => {
                        let ok = win::copy(&crate::report::clean(&lines.join("\r\n")));
                        self.say(if ok { "Copied, without your Windows user name." } else { "Another program is using the clipboard. Try again." });
                    }
                    _ => self.tab(Tab::Log),
                }
            }
            x -= 6.0;
        }
        if i.loader != Loader::Vanilla {
            let (w, bw) = (x - v.x - 6.0, u.button_width("Find the broken mod", true, false));
            let (words, bw) = if bw > w { ("", 42.0) } else { ("Find the broken mod", bw) };
            if u.button("find broken", r(v.x + 4.0, v.y, bw, 42.0), Kind::Quiet, Some("search"), words, "For a game that keeps crashing", true) {
                self.open(Sheet::Hunt);
            }
        }
        let mut top = v.y + 54.0;
        let crashes = self.manage.crashes.clone().unwrap_or_default();
        let crash_sessions = i.sessions.iter().filter(|s| s.crashed).count();
        let total_crashes = crashes.len().max(crash_sessions);
        let stats_h = 54.0 + (crashes.len().min(3) as f32) * 36.0;
        u.fill(r(v.x + 4.0, top, v.w - 12.0, stats_h), 15.0, t.sunk);
        let rw = u.button_width("Repair", true, false);
        if u.button("option repair", r(v.x + v.w - 18.0 - rw, top + 7.0, rw, 40.0), Kind::Quiet, Some("sync"), "Repair", "Check every game file and fetch the broken ones again", !self.busy("option repair")) {
            self.repair(i);
        }
        u.text(
            &tf!("Playtime: {0}  ·  {1}  ·  {2} sessions  ·  {3} crashes", format_playtime(i.total_seconds), ago(i.last_played), i.sessions.len(), total_crashes),
            v.x + 18.0,
            top + 17.0,
            v.w - 60.0 - rw,
            13.5,
            true,
            if total_crashes > 0 { t.ink } else { t.soft },
        );
        for (idx, (path, time)) in crashes.iter().take(3).enumerate() {
            let cy = top + 46.0 + idx as f32 * 36.0;
            let cname = path.file_name().unwrap_or_default().to_string_lossy();
            let sw = u.button_width("Share", false, false);
            let ow = u.button_width("Open", false, false);
            u.text(&format!("{cname} · {}", when(*time)), v.x + 18.0, cy + 7.0, v.w - sw - ow - 60.0, 12.5, false, t.bad);
            if u.button(&format!("open crash {idx}"), r(v.x + v.w - 20.0 - ow, cy, ow, 28.0), Kind::Quiet, None, "Open", "", true) {
                win::open(path);
            }
            if u.button(&format!("share crash {idx}"), r(v.x + v.w - 26.0 - ow - sw, cy, sw, 28.0), Kind::Quiet, None, "Share", "", true) {
                let p = path.clone();
                self.later(
                    move || -> Result<String, String> {
                        let raw = fs::read_to_string(&p).map_err(|e| tf!("Couldn't read crash report: {0}", e))?;
                        let cleaned = crate::report::clean(&raw);
                        let v: serde_json::Value = crate::net::post_form("https://api.mclo.gs/1/log", &[("content", &cleaned)])?;
                        if v["success"].as_bool() == Some(true) {
                            v["url"].as_str().map(String::from).ok_or_else(|| "No URL returned from mclo.gs.".into())
                        } else {
                            Err(v["error"].as_str().unwrap_or("mclo.gs rejected the crash report.").into())
                        }
                    },
                    |a, r| match r {
                        Ok(url) => {
                            let _ = win::copy(&url);
                            a.say(tf!("Crash link copied: {0}", url));
                        }
                        Err(e) => a.say(e),
                    },
                );
            }
        }
        top += stats_h + 10.0;
        let all = lines.join("\n");
        if let Some(d) = diagnose(&all) {
            let bh = u.block_height(d, v.w - 60.0, 15.0, true) + 28.0;
            u.fill(r(v.x + 4.0, top, v.w - 12.0, bh), 15.0, t.sunk);
            u.block(d, v.x + 20.0, top + 14.0, v.w - 60.0, 15.0, true, t.bad);
            top += bh + 10.0;
        }
        let view = r(v.x + 4.0, top, v.w - 12.0, v.y + v.h - top);
        if lines.is_empty() {
            u.text("Nothing yet. The log fills when you play.", v.x + 12.0, top, v.w - 24.0, 15.0, false, t.soft);
        } else {
            u.fill(view, 15.0, t.sunk);
            let inner = r(view.x + 14.0, view.y + 10.0, view.w - 20.0, view.h - 20.0);
            const ROW: f32 = 19.0;
            // Opens at the end, where the news is.
            if u.last_height("log") != lines.len() as f32 {
                u.set_height("log", lines.len() as f32);
                u.scroll_to("log lines", (lines.len() as f32 * ROW - inner.h).max(0.0));
            }
            let off = u.scroll("log lines", inner, lines.len() as f32 * ROW);
            u.clip_to(Some(inner));
            for (n, l) in lines.iter().enumerate().skip((off / ROW) as usize).take((inner.h / ROW) as usize + 2) {
                let bad = l.contains("ERROR") || l.contains("FATAL") || l.contains("Exception") || l.starts_with("Caused by");
                u.text(l, inner.x, inner.y + n as f32 * ROW - off, inner.w - 12.0, 13.0, false, if bad { t.bad } else { t.ink });
            }
            u.clip_to(None);
        }
        self.manage.log = Some(lines);
    }

    fn options(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        let t = u.theme;
        let tall = u.last_height("options");
        let off = u.scroll("managed", v, tall);
        u.clip_to(Some(v));
        let top = v.y - off;
        let (x, iw) = (v.x + 10.0, v.w - 30.0);
        let half = (iw - 10.0) / 2.0;
        let mut y = top + 4.0;
        let mut m = std::mem::take(&mut self.manage);
        let mut new = i.clone();
        if !m.java_page {
        u.text("Settings of this instance", x, y, iw, 13.0, false, t.soft);
        y += 20.0;
        let mut bx = x;
        for (key, label, icon) in [("option copyto", "Copy to another instance", "copy"), ("option copyfrom", "Copy from another instance", "import"), ("option compare", "Compare settings", "swap")] {
            let bw = u.button_width(label, true, false);
            if bx + bw > x + iw {
                (bx, y) = (x, y + 46.0);
            }
            if u.button(key, r(bx, y, bw, 40.0), Kind::Quiet, Some(icon), label, "", true) {
                match key {
                    "option copyto" => self.open_copy(&i.id),
                    "option copyfrom" => self.open_copy_from(&i.id),
                    _ => self.open_compare(&i.id, None),
                }
            }
            bx += bw + 8.0;
        }
        y += 56.0;
        u.text("Name", x, y, half, 13.0, false, t.soft);
        u.text("Group", x + half + 10.0, y, half, 13.0, false, t.soft);
        u.field("option name", r(x, y + 22.0, half, 44.0), &mut m.name, "Name", None);
        u.field("option group", r(x + half + 10.0, y + 22.0, half, 44.0), &mut m.group, "e.g. Survival, Modpacks", None);
        if !m.name.text.trim().is_empty() {
            new.name = m.name.text.trim().into();
        }
        new.group = m.group.text.trim().into();
        y += 82.0;

        u.text("Minecraft version", x, y, half, 13.0, false, t.soft);
        u.text("Mod loader", x + half + 10.0, y, half, 13.0, false, t.soft);
        let at = r(x, y + 22.0, half, 44.0);
        if i.loader == Loader::Horizon {
            let mut all = self.horizon_list().and_then(|l| l.ok()).unwrap_or_default();
            if !all.contains(&i.version) {
                all.insert(0, i.version.clone());
            }
            let now = all.iter().position(|v| *v == i.version).unwrap_or(0);
            if let Some(n) = self.dropdown(u, "option version", at, "Minecraft version", &all, now).filter(|n| all[*n] != i.version) {
                self.open(Sheet::Version(all[n].clone()));
            }
        } else if self.opens(u, "option version", at, "Minecraft version", &i.version) {
            self.open(Sheet::Versions);
        }
        let names: Vec<String> = Loader::ALL.iter().map(|l| if *l == Loader::Vanilla { "None".into() } else { l.label().to_string() }).collect();
        let at = Loader::ALL.iter().position(|l| *l == i.loader).unwrap_or(0);
        if let Some(n) = self.dropdown(u, "option loader", r(x + half + 10.0, y + 22.0, half, 44.0), "Mod loader", &names, at) {
            (new.loader, new.loader_version) = (Loader::ALL[n], None);
            if new.loader == Loader::Horizon {
                new.version = overgrove_core::horizon_fit(&new.version);
            }
        }
        y += 82.0;
        if i.loader != Loader::Vanilla {
            let key = (i.version.clone(), i.loader);
            if !m.loaders.contains_key(&key) && m.asked.as_ref() != Some(&key) {
                m.asked = Some(key.clone());
                let root = self.store.root.clone();
                self.later(
                    move || {
                        let v = loader_versions(&root, key.1, &key.0);
                        (key, v)
                    },
                    |a, (k, v)| {
                        a.manage.loaders.insert(k, v);
                    },
                );
            }
            let list = m.loaders.get(&(i.version.clone(), i.loader));
            u.text(&tf!("{0} version", i.loader.label()), x, y, iw, 13.0, false, t.soft);
            match list {
                None => u.text("Asking which versions there are", x, y + 34.0, iw, 15.0, false, t.soft),
                Some(Err(e)) => {
                    u.text(&e.clone(), x, y + 34.0, iw, 15.0, false, t.bad);
                }
                Some(Ok(l)) if l.is_empty() => u.text(&tf!("{0} doesn't support Minecraft {1}.", i.loader.label(), i.version), x, y + 34.0, iw, 15.0, false, t.bad),
                Some(Ok(l)) => {
                    let n = new::loader_names(i.loader, l);
                    let ids: Vec<String> = l.iter().map(|v| v.id.clone()).collect();
                    let at = i.loader_version.as_ref().and_then(|v| ids.iter().position(|l| l == v)).map_or(0, |p| p + 1);
                    if let Some(p) = self.dropdown(u, "option loader version", r(x, y + 22.0, iw, 44.0), "Loader version", &n, at) {
                        new.loader_version = (p > 0).then(|| ids[p - 1].clone());
                    }
                }
            }
            y += 82.0;
        }

        let own = i.memory_mb.is_some();
        if u.switch("own memory", r(x - 12.0, y, iw + 24.0, 56.0), "Its own amount of memory", &if own { "Only for this instance".to_string() } else { tf!("Uses the {0} GB from Settings", format_args!("{:.1}", self.store.settings.memory_mb as f32 / 1024.0)) }, own) {
            new.memory_mb = if own { None } else { Some(self.store.settings.memory_mb) };
        }
        y += 60.0;
        if let Some(mb) = i.memory_mb {
            let most = win::memory().saturating_sub(2048).max(2048);
            if u.button("option less", r(x, y, 42.0, 42.0), Kind::Quiet, Some("minus"), "", "Less memory", mb > 1024) {
                new.memory_mb = Some(mb - 512);
            }
            u.centred(&format!("{:.1} GB", mb as f32 / 1024.0), r(x + 42.0, y, 88.0, 42.0), 15.0, true, t.ink);
            if u.button("option more", r(x + 130.0, y, 42.0, 42.0), Kind::Quiet, Some("plus"), "", "More memory", mb + 512 <= most) {
                new.memory_mb = Some(mb + 512);
            }
            y += 54.0;
        }
        if u.switch("option fullscreen", r(x - 12.0, y, iw + 24.0, 44.0), "Start in full screen", "", i.fullscreen) {
            new.fullscreen ^= true;
        }
        y += 50.0;
        if u.switch("option auto backup", r(x - 12.0, y, iw + 24.0, 56.0), "Auto-backup latest world before launch", "Keeps the last 3 automatic backups", i.auto_backup) {
            new.auto_backup ^= true;
        }
        y += 60.0;
        if crate::client::fits(i) {
            let game = self.place(i).game;
            let on = crate::client::is_on(&game);
            if u.switch("option overgrove client", r(x - 12.0, y, iw + 24.0, 56.0), "Overgrove client", "FPS, keys, coordinates, zoom, waypoints and friends in the game. Press Right Shift to change it.", on) && !self.in_use(&i.id) {
                self.switch_client(&i.id, !on);
            }
            y += 60.0;
        }
        u.text("Window size, if you want a fixed one", x, y, iw, 13.0, false, t.soft);
        u.field("option width", r(x, y + 22.0, half, 44.0), &mut m.width, "Width", None);
        u.field("option height", r(x + half + 10.0, y + 22.0, half, 44.0), &mut m.height, "Height", None);
        new.window = match (m.width.text.trim().parse::<u32>(), m.height.text.trim().parse::<u32>()) { (Ok(w), Ok(h)) if (320..=16000).contains(&w) && (240..=16000).contains(&h) => Some([w, h]), _ => None };
        y += 82.0;
        } else {
        u.text("Java runtime. Leave Auto and Overgrove picks the right one", x, y, iw, 13.0, false, t.soft);
        let javas = m.javas.clone().unwrap_or_default();
        let mut java_opts = vec!["Auto (Mojang recommended)".to_string()];
        for j in &javas {
            java_opts.push(j.label.clone());
        }
        java_opts.push("Custom path".to_string());
        let current_java = m.java.text.trim().to_string();
        let java_at = if current_java.is_empty() {
            0
        } else if let Some(pos) = javas.iter().position(|j| j.path.to_string_lossy().eq_ignore_ascii_case(&current_java)) {
            pos + 1
        } else {
            java_opts.len() - 1
        };
        if let Some(n) = self.dropdown(u, "option java pick", r(x, y + 22.0, iw, 44.0), "Java runtime", &java_opts, java_at) {
            if n == 0 {
                m.java.set("");
            } else if n <= javas.len() {
                m.java.set(&javas[n - 1].path.to_string_lossy());
            }
        }
        y += 76.0;
        let cw = u.button_width("Choose", false, false);
        let rw = u.button_width("Rescan", false, false);
        u.field("option java", r(x, y, iw - cw - rw - 16.0, 44.0), &mut m.java, "Path to javaw.exe", None);
        if u.button("choose java", r(x + iw - cw - rw - 8.0, y, cw, 44.0), Kind::Quiet, None, "Choose", "", true) {
            if let Some(p) = win::pick(self.hwnd, "Choose Java", "Java (javaw.exe)|javaw.exe|Programs (*.exe)|*.exe") {
                m.java.set(&p.to_string_lossy());
            }
        }
        if u.button("rescan java", r(x + iw - rw, y, rw, 44.0), Kind::Quiet, None, "Rescan", "", true) {
            let root = self.store.root.clone();
            self.later(move || detect_javas(&root), |a, j| {
                let count = j.len();
                a.manage.javas = Some(j);
                a.say(tf!("Found {0} Java runtime(s).", count));
            });
        }
        y += 52.0;
        let mut jx = x;
        for major in [21u32, 17, 8] {
            let label = tf!("Install JDK {0}", major);
            let bw = u.button_width(&label, false, false);
            let key = format!("install jdk {major}");
            if u.button(&key, r(jx, y, bw, 36.0), Kind::Quiet, None, &label, "", !self.busy(&key)) {
                let root = self.store.root.clone();
                let inst_id = i.id.clone();
                self.job(
                    &key,
                    &tf!("Installing Java {0}", major),
                    move |tick| install_adoptium(&root, major, tick),
                    move |a, p| {
                        let p_str = p.to_string_lossy().into_owned();
                        if a.current().is_some_and(|c| c.id == inst_id) {
                            a.manage.java.set(&p_str);
                            a.record(|inst| inst.java = Some(p_str.clone()));
                        }
                        let root = a.store.root.clone();
                        a.later(move || detect_javas(&root), |a, j| a.manage.javas = Some(j));
                        a.say(tf!("Java {0} installed and selected.", major));
                    },
                );
            }
            jx += bw + 8.0;
        }
        new.java = Some(m.java.text.trim().to_string()).filter(|j| !j.is_empty());
        y += 52.0;
        u.text("Extra Java arguments, for people who know what they need", x, y, iw, 13.0, false, t.soft);
        u.field("option args", r(x, y + 22.0, iw, 44.0), &mut m.args, "None", None);
        new.jvm_args = m.args.text.trim().into();
        y += 90.0;
        }

        let mut bx = x;
        for (key, label, icon) in [("option copy", "Duplicate", "copy"), ("option desk", "Desktop shortcut", "play"), ("option code", "Copy share code", "copy"), ("option share", "Export .mrpack", "import"), ("option move", "Export .zip bundle", "folder"), ("option delete", "Delete", "trash")].into_iter().filter(|_| !m.java_page) {
            let bw = u.button_width(label, true, false);
            if bx + bw > x + iw {
                bx = x;
                y += 50.0;
            }
            if u.button(key, r(bx, y, bw, 42.0), Kind::Quiet, Some(icon), label, "", !self.busy(key)) {
                let of = i.clone();
                match key {
                    "option copy" => {
                        let biome = self.free_biome();
                        self.job(key, &tf!("Copying {0}", i.name), move |tick| {
                            let mut s = Store::open();
                            let mut n = duplicate(&mut s, &of.id, &format!("{} copy", of.name), tick)?;
                            n.biome = biome;
                            s.save_instance(&n)?;
                            Ok(n)
                        }, |a, i| a.welcome_in(i));
                        self.jobs.makes_instance(key);
                    }
                    "option desk" => {
                        let r = crate::desktop::on_desktop(&i.name, &crate::desktop::Ask { id: i.id.clone(), join: None });
                        self.say(r.map_or_else(|e| e, |()| tf!("{0} is on your desktop. It goes straight into the game.", i.name)));
                    }
                    "option code" => self.share_code(i),
                    "option share" | "option move" => {
                        let (ext, what, filter) = if key == "option share" { ("mrpack", Export::Modrinth, "Modrinth modpack (*.mrpack)|*.mrpack") } else { ("zip", Export::Everything, "Overgrove instance (*.zip)|*.zip") };
                        if let Some(to) = win::save_as(self.hwnd, label, filter, &format!("{}.{ext}", i.name)) {
                            self.job(key, &tf!("Saving {0}", i.name), move |tick| {
                                export(&Store::open(), &of.id, &to, what, tick)?;
                                Ok(to)
                            }, |a, to| a.say(tf!("Saved to {0}.", to.display())));
                        }
                    }
                    "option delete" if self.in_use(&i.id) => {}
                    _ => self.open(Sheet::Remove(i.id.clone())),
                }
            }
            bx += bw + 8.0;
        }
        y += 60.0;
        u.clip_to(None);
        u.set_height("options", y - top);
        // What a job or another page put there meanwhile stays.
        let since = std::mem::replace(&mut self.manage, m);
        self.manage.loaders.extend(since.loaders);
        if new.version != i.version || new.loader != i.loader || new.name != i.name || new.group != i.group || new.loader_version != i.loader_version || new.memory_mb != i.memory_mb || new.java != i.java || new.jvm_args != i.jvm_args || new.window != i.window || new.fullscreen != i.fullscreen || new.auto_backup != i.auto_backup {
            self.record(|i| *i = new);
        }
    }
}
