//! Making an instance, or bringing one in from a file or another launcher.
use crate::lang::tf;
use super::*;

#[derive(Default)]
pub struct New {
    pub(super) kind: usize,
    pub(super) find: Field,
    /// Which loader versions belong to what is chosen, and which of them.
    of: Option<(String, Loader)>,
    loaders: HashMap<(String, Loader), Result<Vec<LoaderVersion>, String>>,
    at: usize,
    /// The Minecraft versions Horizon has builds of, and which of them.
    horizon: Option<Result<Vec<String>, String>>,
    horizon_asked: bool,
    bedrock_asked: bool,
    horizon_at: usize,
    /// "Overgrove client" was chosen.
    client: bool,
    /// The instance whose settings the new one takes.
    pub(super) from: Option<String>,
    found: Option<Vec<Found>>,
}
impl New {
    /// Opens on the kind of version `id` is.
    pub(super) fn show(&mut self, id: &str, all: &Option<Result<Vec<VersionInfo>, String>>) {
        let kind = all.iter().flatten().flatten().find(|v| v.id == id).map_or("release", |v| v.kind);
        self.kind = KINDS.iter().position(|k| k.0 == kind).unwrap_or(0);
    }
}
pub(super) fn loader_names(loader: Loader, all: &[LoaderVersion]) -> Vec<String> {
    let first = if loader == Loader::Horizon { "Newest build" } else { "Newest stable" };
    let name = |v: &LoaderVersion| match &*v.id {
        "nightly" => "nightly, made again every night".to_string(),
        id if v.stable => id.to_string(),
        id => tf!("{0} (test version)", id),
    };
    std::iter::once(first.to_string()).chain(all.iter().map(name)).collect()
}

impl App {
    pub(super) fn ask_versions(&mut self) {
        if !matches!(self.versions, Some(Ok(_))) {
            self.versions = None;
            let root = self.store.root.clone();
            self.background(move || News::Versions(versions(&root)));
        }
    }
    /// The Minecraft versions Horizon can be, asked for the first time they are needed.
    pub(super) fn horizon_list(&mut self) -> Option<Result<Vec<String>, String>> {
        if !std::mem::replace(&mut self.fresh.horizon_asked, true) {
            let root = self.store.root.clone();
            self.later(move || overgrove_core::horizon_versions(&root), |a, l| a.fresh.horizon = Some(l));
        }
        self.fresh.horizon.clone()
    }
    /// Which version of the loader goes with this Minecraft. False when there is none.
    fn loader_box(&mut self, u: &mut Ui, b: Rect, mc: String) -> bool {
        let t = u.theme;
        let key = (mc, self.loader);
        if self.fresh.of.as_ref() != Some(&key) {
            (self.fresh.of, self.fresh.at) = (Some(key.clone()), 0);
            if !self.fresh.loaders.contains_key(&key) {
                let root = self.store.root.clone();
                self.later(move || { let v = loader_versions(&root, key.1, &key.0); (key, v) }, |a, (k, v)| { a.fresh.loaders.insert(k, v); });
            }
        }
        let got = self.fresh.of.as_ref().and_then(|k| self.fresh.loaders.get(k)).cloned();
        if let Some(Ok(l)) = got.as_ref().filter(|l| l.as_ref().is_ok_and(|l| !l.is_empty())) {
            if let Some(n) = self.dropdown(u, "loader version", b, "Loader version", &loader_names(self.loader, l), self.fresh.at) {
                self.fresh.at = n;
            }
            return true;
        }
        let none = matches!(got, Some(Ok(_)));
        let name = self.loader.label();
        u.fill(b, 13.0, t.sunk);
        let words = match got { None => tf!("Checking {0}'s versions", name), Some(Err(_)) => tf!("Couldn't check {0}'s versions", name), _ => tf!("{0} isn't made for this version", name) };
        u.text(&words, b.x + 14.0, b.y + 12.0, b.w - 20.0, 15.0, false, if none { t.bad } else { t.soft });
        !none
    }
    /// Every version of Minecraft, by kind or by name, down to `bottom`. Answers with the one that was clicked.
    pub(super) fn version_list(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, bottom: f32, now: Option<&str>) -> Option<String> {
        let t = u.theme;
        let mut picked = None;
        let half = (iw - 8.0) / 2.0;
        let kinds: Vec<String> = KINDS.iter().map(|k| k.1.to_string()).collect();
        if let Some(n) = self.dropdown(u, "version kind", r(x, y, half, 42.0), "Kind of version", &kinds, self.fresh.kind) {
            self.fresh.kind = n;
            self.fresh.find.set("");
            u.scroll_to("versions", 0.0);
        }
        let was = self.fresh.find.text.clone();
        u.field("find version", r(x + half + 8.0, y, half, 42.0), &mut self.fresh.find, "Search all versions", Some("search"));
        if self.fresh.find.text != was {
            u.scroll_to("versions", 0.0);
        }
        let view = r(x - 6.0, y + 52.0, iw + 12.0, bottom - y - 52.0);
        match &self.versions {
            None => u.text("Asking Mojang for the list of versions", x, view.y + 8.0, iw, 15.0, false, t.soft),
            Some(Err(e)) => {
                let e = e.clone();
                let eh = u.block(&e, x, view.y + 8.0, iw, 15.0, false, t.bad);
                if u.button("again", r(x, view.y + 20.0 + eh, 104.0, 42.0), Kind::Quiet, None, "Try again", "", true) {
                    self.ask_versions();
                }
            }
            Some(Ok(all)) => {
                let find = self.fresh.find.text.trim().to_lowercase();
                let v: Vec<&VersionInfo> = all.iter().filter(|v| if find.is_empty() { v.kind == KINDS[self.fresh.kind].0 } else { v.id.to_lowercase().contains(&find) }).collect();
                if v.is_empty() {
                    u.text("No version has that in its name.", x, view.y + 8.0, iw, 15.0, false, t.soft);
                }
                let off = u.scroll("versions", view, v.len() as f32 * 42.0);
                u.clip_to(Some(view));
                for (n, v) in v.iter().enumerate().skip((off / 42.0).max(0.0) as usize).take((view.h / 42.0) as usize + 2) {
                    let b = r(view.x, view.y + n as f32 * 42.0 - off, view.w - 10.0, 42.0);
                    let k = id(&v.id) ^ 21;
                    let (hover, _, chosen) = u.hit(k, b);
                    let on = now == Some(&*v.id);
                    if on || hover {
                        u.fill(b, 13.0, t.sunk);
                    }
                    u.text(&v.id, b.x + 14.0, b.y + 12.0, b.w - 180.0, 15.0, on, t.ink);
                    // While searching, the kinds are mixed.
                    if !find.is_empty() {
                        let kind = KINDS.iter().find(|k| k.0 == v.kind).map_or("", |k| k.1);
                        let kw = u.measure(kind, 13.0, false);
                        u.text(kind, b.x + b.w - 44.0 - kw, b.y + 13.0, 120.0, 13.0, false, t.soft);
                    }
                    if on {
                        u.icon("check", b.x + b.w - 34.0, b.y + 12.0, 18.0, t.leaf_ink);
                    }
                    u.state(k, on);
                    u.focus_ring(k, b.grow(-3.0), 10.0);
                    if chosen {
                        picked = Some(v.id.clone());
                    }
                }
                u.clip_to(None);
            }
        }
        picked
    }
    /// "Copy settings from", under the name. Returns the room it took.
    fn copy_from_row(&mut self, u: &mut Ui, x: f32, top: f32, iw: f32) -> f32 {
        let all = self.settings_instances();
        if all.is_empty() {
            return 0.0;
        }
        let t = u.theme;
        let at = self.fresh.from.as_ref().and_then(|f| all.iter().position(|a| a.0 == *f)).map_or(0, |p| p + 1);
        let lw = u.measure("Copy settings from", 14.0, true).min(iw * 0.45);
        u.text("Copy settings from", x, top + 12.0, lw + 2.0, 14.0, true, t.ink);
        let names: Vec<String> = std::iter::once(crate::lang::t("None").into_owned()).chain(all.iter().map(|a| a.1.clone())).collect();
        if let Some(n) = self.dropdown(u, "new from", r(x + lw + 14.0, top, iw - lw - 14.0, 42.0), "Copy settings from", &names, at) {
            self.fresh.from = n.checked_sub(1).map(|n| all[n].0.clone());
        }
        if at > 0 {
            return 54.0 + u.block("Keys, video, sound, language, servers and window. Overgrove fits them to the version you choose.", x, top + 46.0, iw, 12.5, false, t.soft);
        }
        50.0
    }
    pub(super) fn new_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let bw = u.button_width("Bring one in", true, false);
        u.field("name", r(x, y + 4.0, iw - bw - 8.0, 44.0), &mut self.name, "Name (optional)", None);
        if u.button("bring in", r(x + iw - bw, y + 4.0, bw, 44.0), Kind::Quiet, Some("import"), "Bring one in", "", true) {
            self.open(Sheet::Import);
        }
        let mut by = y + 58.0;
        if self.loader != Loader::Bedrock {
            by += self.copy_from_row(u, x, by, iw);
        }
        let mut bx = x - 2.0;
        // All in one line: the room inside each one gives way before a second line does.
        let words: f32 = Loader::ALL.iter().map(|l| u.measure(if *l == Loader::Vanilla { "No mods" } else { l.label() }, 15.0, true)).sum::<f32>() + u.measure("Bedrock", 15.0, true);
        let pad = ((iw + 4.0 - words - 12.0) / 7.0).clamp(8.0, 24.0).floor();
        for l in Loader::ALL {
            let n = if l == Loader::Vanilla { "No mods" } else { l.label() };
            let bw = u.measure(n, 15.0, true) + pad;
            if bx + bw > x + iw + 2.0 {
                bx = x - 2.0;
                by += 44.0;
            }
            if self.choice(u, n, r(bx, by, bw, 38.0), self.loader == l) {
                self.loader = l;
            }
            bx += bw + 2.0;
        }
        let bw = u.measure("Bedrock", 15.0, true) + pad;
        if bx + bw > x + iw + 2.0 {
            bx = x - 2.0;
            by += 44.0;
        }
        if self.choice(u, "Bedrock", r(bx, by, bw, 38.0), self.loader == Loader::Bedrock) {
            self.loader = Loader::Bedrock;
        }
        let mut y = by + 48.0;
        if self.loader == Loader::Bedrock {
            let fresh = !std::mem::replace(&mut self.fresh.bedrock_asked, true);
            return self.bedrock_new(u, x, y, iw, foot, fresh);
        }
        if self.loader == Loader::Horizon {
            y += u.block("Horizon is Minecraft: Java Edition written again in Rust, open source (LGPL-3.0). Overgrove gets its official Windows builds from github.com/horizon-rust/horizon. The newest build also joins servers from 1.20.2 on.", x, y + 4.0, iw, 14.0, false, t.soft) + 18.0;
            let half = (iw - 8.0) / 2.0;
            u.text("Minecraft version", x, y, half, 13.0, false, t.soft);
            u.text("Build", x + half + 8.0, y, half, 13.0, false, t.soft);
            let all = match self.horizon_list() {
                None => { u.text("Asking which versions there are", x, y + 34.0, iw, 15.0, false, t.soft); vec![] }
                Some(Err(e)) => { u.block(&e, x, y + 30.0, iw, 15.0, false, t.bad); vec![] }
                Some(Ok(all)) => all,
            };
            let mc = all.get(self.fresh.horizon_at).cloned();
            if let Some(mc) = &mc {
                if let Some(n) = self.dropdown(u, "horizon version", r(x, y + 22.0, half, 44.0), "Minecraft version", &all, self.fresh.horizon_at) {
                    self.fresh.horizon_at = n;
                }
                self.loader_box(u, r(x + half + 8.0, y + 22.0, half, 44.0), mc.clone());
                if self.fresh.horizon_at > 0 {
                    u.block("Builds of an older Minecraft prepare its files on the first start. That takes one or two minutes, once.", x, y + 80.0, iw, 14.0, false, t.soft);
                }
            }
            let label = mc.as_ref().map_or("Create Horizon".into(), |v| tf!("Create Horizon {0}", v));
            if u.button("create", r(x, foot, iw, 48.0), Kind::Primary, None, &label, "", mc.is_some()) {
                self.create();
            }
            return;
        }
        let mut fits = true;
        if let (true, Some(mc)) = (self.loader != Loader::Vanilla, self.version.clone()) {
            // The client shares the line, which leaves the versions their room.
            let client = self.loader == Loader::Fabric && mc == "26.4.1";
            let half = (iw - 8.0) / 2.0;
            fits = self.loader_box(u, r(x, y, if client { half } else { iw }, 42.0), mc);
            if client && u.switch("new client", r(x + half + 8.0, y - 1.0, half + 12.0, 44.0), "Overgrove client", "", self.fresh.client) {
                self.fresh.client ^= true;
            }
            y += 50.0;
        }
        let now = self.version.clone();
        if let Some(v) = self.version_list(u, x, y, iw, foot - 10.0, now.as_deref()) {
            self.version = Some(v);
        }
        let ready = matches!(self.versions, Some(Ok(_))) && self.version.is_some() && fits;
        let label = self.version.as_ref().map_or("Create".into(), |v| tf!("Create {0}", v));
        if u.button("create", r(x, foot, iw, 48.0), Kind::Primary, None, &label, "", ready) {
            self.create();
        }
    }
    pub(super) fn create(&mut self) {
        let mc = if self.loader == Loader::Horizon {
            self.fresh.horizon.as_ref().and_then(|l| l.as_ref().ok()).and_then(|l| l.get(self.fresh.horizon_at)).cloned()
        } else {
            self.version.clone()
        };
        let Some(v) = mc else { return };
        let typed = self.name.text.trim().to_string();
        let biome = self.free_biome();
        let name = if !typed.is_empty() {
            typed
        } else if self.loader == Loader::Horizon {
            "Horizon".into()
        } else if self.loader == Loader::Vanilla {
            v.clone()
        } else {
            format!("{} {v}", self.loader.label())
        };
        // Asked before anything is made: a running game's files are still changing.
        let from = self.fresh.from.take().filter(|f| self.store.instances.iter().any(|i| i.id == *f)).filter(|f| !self.in_use(&f.clone()));
        match self.store.create(&name, &v, self.loader) {
            Ok(mut i) => {
                i.biome = biome;
                if self.fresh.at > 0 && self.fresh.of == Some((v, self.loader)) {
                    i.loader_version = self.fresh.of.as_ref().and_then(|k| self.fresh.loaders.get(k)).and_then(|l| l.as_ref().ok()).and_then(|l| l.get(self.fresh.at - 1)).map(|l| l.id.clone());
                }
                let of = from.as_ref().and_then(|f| self.store.instances.iter().find(|o| o.id == *f));
                if let Some(of) = of {
                    // Not Java or its arguments, which can stop another version from starting.
                    (i.memory_mb, i.window, i.fullscreen) = (of.memory_mb, of.window, of.fullscreen);
                }
                if let Err(e) = self.store.save_instance(&i) {
                    self.say(e);
                }
                if let Some(o) = self.store.instances.iter_mut().find(|o| o.id == i.id) {
                    *o = i.clone();
                }
                self.sheet = None;
                self.select(&i.id);
                if std::mem::take(&mut self.fresh.client) && crate::client::fits(&i) {
                    self.switch_client(&i.id, true);
                }
                if let Some(from) = from {
                    let what = CopyWhat { keys: true, video: true, sound: true, other: true, servers: true, ..Default::default() };
                    self.copy_job(&from, &i.id, &i.name, what);
                }
            }
            Err(e) => self.say(e),
        }
    }

    pub(super) fn look_for_profiles(&mut self) {
        self.fresh.found = None;
        self.later(find_profiles, |a, f| a.fresh.found = Some(f));
    }
    pub(super) fn import_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        u.block("Copies an instance from another launcher on this PC. The original stays as it is.", x, y, iw, 15.0, false, t.soft);
        let v = r(x - 12.0, y + 50.0, iw + 24.0, foot - y - 66.0);
        match self.fresh.found.clone() {
            None => u.text("Looking for other launchers", x, v.y + 10.0, iw, 15.0, false, t.soft),
            Some(f) if f.is_empty() => {
                u.block("No other launcher's instances found. Overgrove looks for Minecraft Launcher, Prism, MultiMC, the Modrinth App, CurseForge, ATLauncher and GDLauncher.", x, v.y + 10.0, iw, 15.0, false, t.soft);
            }
            Some(f) => {
                const ROW: f32 = 64.0;
                let off = u.scroll("found", v, f.len() as f32 * ROW);
                u.clip_to(Some(v));
                for (n, p) in f.iter().enumerate().skip((off / ROW) as usize).take((v.h / ROW) as usize + 2) {
                    let b = r(v.x, v.y + n as f32 * ROW - off, v.w - 8.0, ROW);
                    let bw = u.button_width("Copy", false, false);
                    u.text(&p.name, b.x + 12.0, b.y + 12.0, b.w - bw - 40.0, 16.0, true, t.ink);
                    let version = if p.version.is_empty() { "newest release" } else { &p.version };
                    u.text(&format!("{}, {} {version}, {}", p.launcher, p.loader.label(), manage::megabytes(p.size)), b.x + 12.0, b.y + 35.0, b.w - bw - 40.0, 13.0, false, t.soft);
                    let key = p.path.to_string_lossy().into_owned();
                    if u.button(&key, r(b.x + b.w - bw - 10.0, b.y + 11.0, bw, 42.0), Kind::Quiet, None, "Copy", "", !self.busy(&key)) {
                        let (p, biome) = (p.clone(), self.free_biome());
                        self.sheet = None;
                        self.job(&key, &tf!("Copying {0}", p.name), move |tick| {
                            let mut s = Store::open();
                            let mut i = import_found(&mut s, &p, tick)?;
                            i.biome = biome;
                            s.save_instance(&i)?;
                            Ok(i)
                        }, |a, i| a.welcome_in(i));
                        self.jobs.makes_instance(&key);
                    }
                }
                u.clip_to(None);
            }
        }
        let half = (iw - 8.0) / 2.0;
        if u.button("import code", r(x, foot, half, 48.0), Kind::Quiet, Some("copy"), "Paste a code", "From a friend who chose Copy share code in Options", !self.busy("from code")) {
            self.build_from_code();
            return;
        }
        if u.button("import file", r(x + half + 8.0, foot, half, 48.0), Kind::Primary, Some("folder"), "Open a file", "A modpack or an instance", true) {
            if let Some(f) = win::pick(self.hwnd, "Open a modpack or instance", "Modpacks and instances (*.mrpack, *.zip)|*.mrpack;*.zip") {
                self.sheet = None;
                self.bring(f);
            }
        }
    }
    pub(super) fn bring(&mut self, f: PathBuf) {
        let biome = self.free_biome();
        let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let key = f.to_string_lossy().into_owned();
        self.job(&key, &tf!("Opening {0}", name), move |tick| {
            let mut s = Store::open();
            let mut i = import_file(&mut s, &f, tick)?;
            i.biome = biome;
            s.save_instance(&i)?;
            Ok(i)
        }, |a, i| a.welcome_in(i));
        self.jobs.makes_instance(&key);
    }
}
