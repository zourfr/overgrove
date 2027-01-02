//! Modrinth: search, details, installing with everything a project needs, updates.
use crate::{lang::tf, net};
use overgrove_core::{Instance, Loader};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

const API: &str = "https://api.modrinth.com/v2";
const IRIS: &str = "YL57xq9U";
/// Words in the errors of `install` that mean the thing itself doesn't fit, not that something went wrong.
pub const NOT_FOR: &str = "{0} has no version for {1} {2}.";
pub const CLASH: &str = "{0} doesn't work together with {1}, which this instance has.";
/// Whether a message is this one, in the language it was made in: its longest stretch of fixed words is in it.
pub fn says(message: &str, template: &str) -> bool {
    let shown = crate::lang::t(template);
    let fixed = shown.split(['{', '}']).step_by(2).max_by_key(|s| s.trim().len()).unwrap_or_default().trim();
    !fixed.is_empty() && message.contains(fixed)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mod,
    ResourcePack,
    Shader,
    DataPack,
    ModPack,
}
impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Mod, Kind::ResourcePack, Kind::Shader, Kind::DataPack, Kind::ModPack];
    pub fn plural(self) -> &'static str {
        ["Mods", "Resource packs", "Shaders", "Data packs", "Modpacks"][self as usize]
    }
    /// Filter groups, as Modrinth has them.
    pub fn filters(self) -> &'static [(&'static str, &'static [&'static str])] {
        const MOD: &[&str] = &["adventure", "cursed", "decoration", "economy", "equipment", "food", "game-mechanics", "library", "magic", "management", "minigame", "mobs", "optimization", "social", "storage", "technology", "transportation", "utility", "worldgen"];
        match self {
            Kind::Mod | Kind::DataPack => &[("Category", MOD)],
            Kind::ModPack => &[("Category", &["adventure", "challenging", "combat", "kitchen-sink", "lightweight", "magic", "multiplayer", "optimization", "quests", "technology"])],
            Kind::Shader => &[
                ("Style", &["cartoon", "cursed", "fantasy", "realistic", "semi-realistic", "vanilla-like"]),
                ("Effects", &["atmosphere", "bloom", "colored-lighting", "foliage", "path-tracing", "pbr", "reflections", "shadows"]),
                ("Needs", &["potato", "low", "medium", "high", "screenshot"]),
            ],
            Kind::ResourcePack => &[
                ("Style", &["combat", "cursed", "decoration", "modded", "realistic", "simplistic", "themed", "tweaks", "utility", "vanilla-like"]),
                ("Changes", &["audio", "blocks", "core-shaders", "entities", "environment", "equipment", "fonts", "gui", "items", "locale", "models"]),
                ("Resolution", &["8x-", "16x", "32x", "48x", "64x", "128x", "256x", "512x+"]),
            ],
        }
    }
    fn folder(self) -> &'static str {
        ["mods", "resourcepacks", "shaderpacks", "datapacks", ""][self as usize]
    }
}
pub const SORTS: [(&str, &str); 5] = [("relevance", "Best match"), ("downloads", "Most downloaded"), ("follows", "Most followed"), ("newest", "Newest"), ("updated", "Recently updated")];

/// What the search is locked to. An empty version, or Vanilla, leaves that part open.
#[derive(Clone, PartialEq, Debug)]
pub struct Lock {
    pub mc: String,
    pub loader: Loader,
}
impl Lock {
    pub fn of(i: &Instance) -> Lock {
        Lock { mc: i.version.clone(), loader: i.loader }
    }
    fn loaders(&self, k: Kind) -> Vec<&'static str> {
        match k {
            // Quilt runs Fabric mods.
            Kind::Mod | Kind::ModPack if self.loader == Loader::Quilt => vec!["quilt", "fabric"],
            Kind::Mod | Kind::ModPack if self.loader != Loader::Vanilla => vec![self.loader.slug()],
            Kind::DataPack => vec!["datapack"],
            Kind::Shader if self.loader != Loader::Vanilla => vec!["iris"],
            _ => vec![],
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    pub kind: Kind,
    pub text: String,
    /// Category, and whether it must be there or must not.
    pub tags: Vec<(&'static str, bool)>,
    pub sort: usize,
    pub open_source: bool,
    pub client: bool,
    pub server: bool,
    pub lock: Option<Lock>,
    pub offset: u32,
}
impl Default for Query {
    fn default() -> Self {
        Query { kind: Kind::Mod, text: String::new(), tags: vec![], sort: 0, open_source: false, client: false, server: false, lock: None, offset: 0 }
    }
}
impl Query {
    fn facets(&self) -> String {
        let mut f: Vec<Vec<String>> = vec![vec![match self.kind {
            Kind::Mod => "project_type:mod",
            Kind::ResourcePack => "project_type:resourcepack",
            Kind::Shader => "project_type:shader",
            Kind::DataPack => "project_type:datapack",
            Kind::ModPack => "project_type:modpack",
        }
        .into()]];
        if let Some(l) = &self.lock {
            if !l.mc.is_empty() {
                f.push(vec![format!("versions:{}", l.mc)]);
            }
            let ls = l.loaders(self.kind);
            if !ls.is_empty() && self.kind != Kind::DataPack {
                f.push(ls.iter().map(|l| format!("categories:{l}")).collect());
            }
        }
        // Resolutions and hardware needs are alternatives; everything else narrows.
        let either = |t: &str| t.contains('x') && t.starts_with(|c: char| c.is_ascii_digit()) || ["potato", "low", "medium", "high", "screenshot"].contains(&t);
        let any: Vec<String> = self.tags.iter().filter(|t| t.1 && either(t.0)).map(|t| format!("categories:{}", t.0)).collect();
        if !any.is_empty() {
            f.push(any);
        }
        for (t, wanted) in self.tags.iter().filter(|t| !t.1 || !either(t.0)) {
            f.push(vec![format!("categories{}{t}", if *wanted { ":" } else { "!=" })]);
        }
        if self.open_source {
            f.push(vec!["open_source:true".into()]);
        }
        for (on, side) in [(self.client, "client_side"), (self.server, "server_side")] {
            if on {
                f.push(vec![format!("{side}:optional"), format!("{side}:required")]);
            }
        }
        serde_json::to_string(&f).unwrap_or_default()
    }
}
#[derive(Clone, Deserialize, Debug)]
pub struct Hit {
    pub project_id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub downloads: u64,
    pub icon_url: Option<String>,
}
#[derive(Deserialize)]
pub struct Page {
    pub hits: Vec<Hit>,
    pub total_hits: u32,
}
pub const PAGE: u32 = 20;
pub fn search(q: &Query) -> Result<Page, String> {
    net::json(&format!("{API}/search?limit={PAGE}&offset={}&index={}&query={}&facets={}", q.offset, SORTS[q.sort].0, net::escape(q.text.trim()), net::escape(&q.facets())))
}

#[derive(Clone, Deserialize, Debug)]
pub struct Shot {
    pub url: String,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Licence {
    #[serde(default)]
    pub name: String,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Project {
    pub id: String,
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub followers: u64,
    pub icon_url: Option<String>,
    #[serde(default)]
    pub gallery: Vec<Shot>,
    pub license: Option<Licence>,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Hashes {
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
}
#[derive(Clone, Deserialize, Debug)]
pub struct File {
    pub url: String,
    pub filename: String,
    pub primary: bool,
    pub size: u64,
    pub hashes: Hashes,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Need {
    pub project_id: Option<String>,
    pub version_id: Option<String>,
    pub dependency_type: String,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    pub version_type: String,
    #[serde(default)]
    pub date_published: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub loaders: Vec<String>,
    #[serde(default)]
    pub files: Vec<File>,
    #[serde(default)]
    pub dependencies: Vec<Need>,
    #[serde(default)]
    pub changelog: Option<String>,
}
impl Version {
    pub fn file(&self) -> Result<&File, String> {
        let f = self.files.iter().find(|f| f.primary).or(self.files.first()).ok_or("That version has no file.")?;
        let ok = f.url.starts_with("https://cdn.modrinth.com/") && !f.filename.is_empty() && !f.filename.contains(['/', '\\', ':']) && !f.filename.starts_with('.');
        if ok { Ok(f) } else { Err("That version's file has an address or name Overgrove won't trust.".into()) }
    }
}
pub fn project(id: &str) -> Result<Project, String> {
    net::json(&format!("{API}/project/{}", net::escape(id)))
}
pub fn versions(id: &str, k: Kind, lock: Option<&Lock>) -> Result<Vec<Version>, String> {
    let mut u = format!("{API}/project/{}/version?include_changelog=false", net::escape(id));
    if let Some(l) = lock {
        let ls = l.loaders(k);
        if !ls.is_empty() {
            u += &format!("&loaders={}", net::escape(&json!(ls).to_string()));
        }
        if !l.mc.is_empty() {
            u += &format!("&game_versions={}", net::escape(&json!([l.mc]).to_string()));
        }
    }
    net::json(&u)
}

/// Versions by their ids, in any order. Those Modrinth no longer has are left out.
pub fn by_ids(ids: &[&str], with_changelog: bool) -> Result<Vec<Version>, String> {
    let mut all = vec![];
    for some in ids.chunks(100) {
        all.extend(net::json::<Vec<Version>>(&format!("{API}/versions?include_changelog={with_changelog}&ids={}", net::escape(&json!(some).to_string())))?);
    }
    Ok(all)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IssueKind {
    MissingRequired,
    Incompatible,
}
#[derive(Clone, Debug)]
pub struct ModIssue {
    pub kind: IssueKind,
    pub source_title: String,
    pub target_id: String,
    pub target_title: String,
}

/* ---------- what an instance has ---------- */
/// One line of instances/<id>/content.json.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Item {
    pub kind: Kind,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub version: String,
    pub title: String,
    /// Relative to the minecraft folder, with forward slashes.
    pub file: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub sha512: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(skip)]
    pub off: bool,
    /// Modrinth has it for the version that was asked about.
    #[serde(skip)]
    pub fits: bool,
    #[serde(skip)]
    pub newer: Option<Box<Version>>,
    /// Why Horizon's library took it back.
    #[serde(skip)]
    pub withdrawn: String,
}
const OFF: &str = ".disabled";
pub struct Place {
    pub game: PathBuf,
    pub list: PathBuf,
    pub lock: Lock,
}
impl Place {
    fn read(&self) -> Vec<Item> {
        fs::read(&self.list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn write(&self, items: &[Item]) -> Result<(), String> {
        let e = |e: std::io::Error| format!("Couldn't save the list of mods: {e}");
        let t = self.list.with_extension("tmp");
        fs::write(&t, serde_json::to_vec_pretty(items).unwrap_or_default()).map_err(e)?;
        fs::rename(&t, &self.list).map_err(e)
    }
    pub(crate) fn change(&self, f: impl FnOnce(&mut Vec<Item>)) -> Result<(), String> {
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = self.read();
        f(&mut l);
        self.write(&l)
    }
    pub(crate) fn path(&self, i: &Item) -> PathBuf {
        let p = self.game.join(&i.file);
        let mut o = p.clone().into_os_string();
        o.push(OFF);
        if !p.exists() && Path::new(&o).exists() { o.into() } else { p }
    }
    /// Everything in the folders, whoever put it there.
    pub fn items(&self) -> Vec<Item> {
        let known = self.read();
        let mut out: Vec<Item> = vec![];
        let horizon = self.lock.loader == Loader::Horizon;
        let mut folders: Vec<(Kind, String)> = [Kind::Mod, Kind::ResourcePack, Kind::Shader].map(|k| (k, if horizon && k == Kind::Mod { "horizon-mods" } else { k.folder() }.to_string())).into();
        folders.extend(self.worlds().into_iter().map(|w| (Kind::DataPack, format!("saves/{w}/datapacks"))));
        for (kind, folder) in folders {
            for f in fs::read_dir(self.game.join(&folder)).into_iter().flatten().flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                let (plain, off) = name.strip_suffix(OFF).map_or((name.as_str(), false), |n| (n, true));
                let ours = match kind {
                    Kind::Mod => plain.ends_with(if horizon { ".hmod" } else { ".jar" }),
                    Kind::Shader if horizon && plain.ends_with(".hshader") => true,
                    _ => plain.ends_with(".zip"),
                };
                if !ours {
                    continue;
                }
                let file = format!("{folder}/{plain}");
                // Horizon keeps its own list of what is on.
                let off = if horizon && kind == Kind::Mod { !crate::horizon_mods::is_on(self, plain.trim_end_matches(".hmod")) } else { off };
                let mut i = known.iter().find(|i| i.file == file).cloned().unwrap_or(Item { kind, project: String::new(), version: String::new(), title: plain.rsplit_once('.').map_or(plain, |n| n.0).into(), file, url: String::new(), sha1: String::new(), sha512: String::new(), size: 0, number: String::new(), icon: None, off, fits: false, newer: None, withdrawn: String::new() });
                i.off = off;
                out.push(i);
            }
        }
        out.sort_by_key(|i| (i.kind as u8, i.title.to_lowercase()));
        out
    }
    pub fn worlds(&self) -> Vec<String> {
        let mut w: Vec<_> = fs::read_dir(self.game.join("saves")).into_iter().flatten().flatten().filter(|d| d.path().join("level.dat").exists()).map(|d| (std::cmp::Reverse(d.path().join("level.dat").metadata().and_then(|m| m.modified()).ok()), d.file_name().to_string_lossy().into_owned())).collect();
        w.sort();
        w.into_iter().map(|w| w.1).collect()
    }
    pub fn toggle(&self, i: &Item) -> Result<(), String> {
        if let (Loader::Horizon, Some(id)) = (self.lock.loader, i.file.strip_prefix("horizon-mods/").and_then(|f| f.strip_suffix(".hmod"))) {
            return crate::horizon_mods::switch(self, id, i.off);
        }
        let (on, mut off) = (self.game.join(&i.file), self.game.join(&i.file).into_os_string());
        off.push(OFF);
        let (from, to) = if i.off { (PathBuf::from(off), on) } else { (on, PathBuf::from(off)) };
        if to.exists() {
            return Err(tf!("{0} is in the folder twice. Remove one of them first.", i.title));
        }
        fs::rename(from, to).map_err(|_| tf!("Couldn't change {0}. Close the game first.", i.title))
    }
    /// Overgrove's own folder, from instances/<id>/content.json.
    pub fn root(&self) -> &Path {
        self.list.ancestors().nth(3).unwrap_or(&self.list)
    }
    /// To the recycle bin.
    pub fn remove(&self, i: &Item) -> Result<(), String> {
        crate::win::recycle(&self.path(i)).map_err(|_| tf!("Couldn't remove {0}. Close the game first.", i.title))?;
        self.change(|l| l.retain(|k| k.file != i.file))
    }
    /// Names the files Overgrove didn't put there, and looks for newer versions of all of them.
    pub fn check(&self) -> Result<Vec<Item>, String> {
        #[derive(Deserialize)]
        struct Named {
            id: String,
            title: String,
            icon_url: Option<String>,
        }
        type Found = std::collections::HashMap<String, Version>;
        let mut items = self.items();
        for i in items.iter_mut() {
            if let Some(h) = net::sha1_of(&self.path(i)) {
                // A file that changed since it was named is not that project's file, until Modrinth says so.
                if !i.sha1.is_empty() && i.sha1 != h {
                    i.project.clear();
                }
                i.sha1 = h;
            }
        }
        let of = |f: &dyn Fn(&Item) -> bool| items.iter().filter(|i| f(i) && !i.sha1.is_empty()).map(|i| i.sha1.clone()).collect::<Vec<_>>();
        let strange = of(&|i| i.project.is_empty());
        if !strange.is_empty() {
            let found: Found = net::post(&format!("{API}/version_files"), &json!({"hashes": strange, "algorithm": "sha1"}))?;
            let ids: Vec<&str> = found.values().map(|v| v.project_id.as_str()).collect();
            let names: Vec<Named> = if ids.is_empty() { vec![] } else { net::json(&format!("{API}/projects?ids={}", net::escape(&json!(ids).to_string())))? };
            for i in items.iter_mut() {
                let Some(v) = found.get(&i.sha1).filter(|_| i.project.is_empty()) else { continue };
                (i.project, i.version, i.number) = (v.project_id.clone(), v.id.clone(), v.version_number.clone());
                if let Some(n) = names.iter().find(|n| n.id == v.project_id) {
                    (i.title, i.icon) = (n.title.clone(), n.icon_url.clone());
                }
                if let Ok(f) = v.file() {
                    (i.url, i.size, i.sha512) = (f.url.clone(), f.size, f.hashes.sha512.clone());
                }
            }
            let known: Vec<Item> = items.iter().filter(|i| !i.project.is_empty()).cloned().collect();
            self.change(|l| *l = known)?;
        }
        for k in [Kind::Mod, Kind::ResourcePack, Kind::Shader, Kind::DataPack] {
            let hashes: Vec<String> = items.iter().filter(|i| i.kind == k && !i.project.is_empty()).map(|i| i.sha1.clone()).collect();
            if hashes.is_empty() {
                continue;
            }
            let ls = match k { Kind::ResourcePack => vec!["minecraft"], Kind::Shader => vec!["iris", "optifine", "vanilla", "canvas"], _ => self.lock.loaders(k) };
            let new: Found = net::post(&format!("{API}/version_files/update"), &json!({"hashes": hashes, "algorithm": "sha1", "loaders": ls, "game_versions": [self.lock.mc]}))?;
            for i in items.iter_mut().filter(|i| i.kind == k) {
                i.fits = new.contains_key(&i.sha1);
                i.newer = new.get(&i.sha1).filter(|v| v.id != i.version && !v.files.iter().any(|f| f.hashes.sha1 == i.sha1)).map(|v| Box::new(Version { changelog: None, ..v.clone() }));
            }
        }
        Ok(items)
    }

    pub fn check_issues(&self) -> Result<Vec<ModIssue>, String> {
        #[derive(Deserialize)]
        struct Named {
            id: String,
            title: String,
        }
        let items = self.items();
        let enabled: Vec<&Item> = items.iter().filter(|i| !i.off && !i.version.is_empty()).collect();
        if enabled.is_empty() {
            return Ok(Vec::new());
        }
        let ver_ids: Vec<&str> = enabled.iter().map(|i| i.version.as_str()).collect();
        let versions = by_ids(&ver_ids, false)?;
        let enabled_projects: std::collections::HashSet<&str> = enabled.iter().filter(|i| !i.project.is_empty()).map(|i| i.project.as_str()).collect();

        let mut raw: Vec<(IssueKind, String, String)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for v in &versions {
            let src_title = enabled.iter().find(|i| i.version == v.id).map_or_else(|| v.project_id.clone(), |i| i.title.clone());
            for dep in &v.dependencies {
                let Some(target) = dep.project_id.as_deref().filter(|id| !id.is_empty()) else { continue };
                let kind = match dep.dependency_type.as_str() {
                    "required" if !enabled_projects.contains(target) => IssueKind::MissingRequired,
                    "incompatible" if enabled_projects.contains(target) => IssueKind::Incompatible,
                    _ => continue,
                };
                if seen.insert((kind as u8, target.to_string())) {
                    raw.push((kind, src_title.clone(), target.to_string()));
                }
            }
        }
        if raw.is_empty() {
            return Ok(Vec::new());
        }
        let target_ids: Vec<&str> = raw.iter().map(|(_, _, t)| t.as_str()).collect();
        let names: Vec<Named> = net::json(&format!("{API}/projects?ids={}", net::escape(&json!(target_ids).to_string()))).unwrap_or_default();
        Ok(raw
            .into_iter()
            .map(|(kind, source_title, target_id)| {
                let target_title = names.iter().find(|n| n.id == target_id).map_or_else(|| target_id.clone(), |n| n.title.clone());
                ModIssue { kind, source_title, target_id, target_title }
            })
            .collect())
    }

    /// Installs a project and everything it needs. Gives back the titles that were added.
    pub fn install(&self, k: Kind, id: &str, version: Option<Version>, world: Option<&str>, tick: &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> {
        self.put_in(k, id, version, world, false, tick)
    }
    /// A mod for a pack: what it needs comes only from stable releases too.
    pub fn install_releases(&self, id: &str, version: Version, tick: &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> {
        self.put_in(Kind::Mod, id, Some(version), None, true, tick)
    }
    fn put_in(&self, k: Kind, id: &str, version: Option<Version>, world: Option<&str>, stable: bool, tick: &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> {
        let mut have = self.read();
        have.retain(|i| self.path(i).exists());
        let mut queue = vec![(k, id.to_string(), version, false)];
        if k == Kind::Shader && matches!(self.lock.loader, Loader::Fabric | Loader::Quilt | Loader::NeoForge) {
            queue.push((Kind::Mod, IRIS.into(), None, true)); // shaders do nothing without it
        }
        let (mut at, mut added) = (0, vec![]);
        while at < queue.len() {
            let (k, id, version, needed) = queue[at].clone();
            at += 1;
            if needed && have.iter().any(|i| i.project == id) {
                continue;
            }
            let p = project(&id)?;
            if !tick(&tf!("Getting {0}", p.title), 0.0) {
                return Err(net::CANCELLED.into());
            }
            let v = match version {
                Some(v) => v,
                None => {
                    let all = versions(&id, k, Some(&self.lock))?;
                    let release = all.iter().position(|v| v.version_type == "release");
                    let best = release.unwrap_or(if stable { all.len() } else { 0 });
                    all.into_iter().nth(best).ok_or_else(|| tf!("{0} has no version for {1} {2}.", p.title, self.lock.loader.label(), self.lock.mc))?
                }
            };
            for n in &v.dependencies {
                let id = match (&n.project_id, &n.version_id) {
                    (Some(p), _) => p.clone(),
                    (None, Some(v)) => net::json::<Version>(&format!("{API}/version/{}", net::escape(v)))?.project_id,
                    _ => continue,
                };
                if n.dependency_type == "incompatible" {
                    if let Some(i) = have.iter().find(|i| i.project == id) {
                        return Err(tf!("{0} doesn't work together with {1}, which this instance has.", p.title, i.title));
                    }
                } else if n.dependency_type == "required" && !queue.iter().any(|q| q.1 == id) {
                    queue.push((Kind::Mod, id, None, true));
                }
            }
            let f = v.file()?;
            let folder = match (k, world) {
                (Kind::DataPack, Some(w)) if !w.contains(['/', '\\']) && w != ".." => format!("saves/{w}/datapacks"),
                (Kind::DataPack, _) => return Err("Choose a world for the data pack first.".into()),
                _ => k.folder().to_string(),
            };
            let file = format!("{folder}/{}", f.filename);
            let to = self.game.join(&file);
            let old: Vec<Item> = have.iter().filter(|i| i.project == id && i.file.starts_with(&folder)).cloned().collect();
            if to.exists() && !old.iter().any(|o| o.file == file) && net::sha1_of(&to).as_deref() != Some(&f.hashes.sha1) {
                return Err(tf!("A different file called {0} is already there. Remove it first.", f.filename));
            }
            // Where the old one lies now, before the new one can take its name. What was off stays off.
            let lay: Vec<PathBuf> = old.iter().map(|o| self.path(o)).collect();
            let was_off = !lay.is_empty() && lay.iter().all(|p| p.extension().is_some_and(|e| e == &OFF[1..]));
            net::download(&f.url, &to, &f.hashes.sha1, &|n| tick(&tf!("Getting {0}{1}", p.title, overgrove_core::amount(n, f.size)), n as f32 / f.size.max(1) as f32))?;
            for o in lay.iter().filter(|o| **o != to) {
                let _ = crate::win::recycle(o);
            }
            if was_off {
                let mut off = to.clone().into_os_string();
                off.push(OFF);
                fs::rename(&to, off).map_err(|e| tf!("Couldn't keep {0} switched off: {1}", p.title, e))?;
            }
            have.retain(|i| !old.iter().any(|o| o.file == i.file) && i.file != file);
            have.push(Item { kind: k, project: id, version: v.id.clone(), title: p.title.clone(), file, url: f.url.clone(), sha1: f.hashes.sha1.clone(), sha512: f.hashes.sha512.clone(), size: f.size, number: v.version_number.clone(), icon: p.icon_url.clone(), off: false, fits: false, newer: None, withdrawn: String::new() });
            // Saved after every file, so a broken connection loses nothing. Read again first: the player may have changed the list meanwhile.
            let new = have.last().cloned().unwrap();
            self.change(|l| {
                l.retain(|i| !old.iter().any(|o| o.file == i.file) && i.file != new.file);
                l.push(new.clone());
            })?;
            added.push(p.title);
        }
        Ok(added)
    }
}

/* ---------- descriptions ---------- */
#[derive(Clone, PartialEq, Debug)]
pub enum Block {
    Title(String),
    Text(String),
    Point(String),
}
/// Project pages are Markdown mixed with HTML. This keeps the words and their structure.
pub fn plain(body: &str) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    let (mut para, mut code) = (String::new(), false);
    let flush = |p: &mut String, out: &mut Vec<Block>| {
        let t = inline(p);
        if t.chars().any(char::is_alphanumeric) {
            out.push(Block::Text(t));
        }
        p.clear();
    };
    for l in body.lines().map(str::trim) {
        if l.starts_with("```") {
            code = !code;
            continue;
        }
        if out.len() > 160 {
            break;
        }
        let heading = l.starts_with('#') || l.to_lowercase().starts_with("<h");
        let point = l.strip_prefix("- ").or(l.strip_prefix("* ")).or(l.strip_prefix("+ ")).or(l.strip_prefix("<li>"));
        if l.is_empty() || heading || point.is_some() || l.starts_with("---") || l.starts_with('|') {
            flush(&mut para, &mut out);
        }
        if heading {
            let t = inline(l.trim_start_matches('#'));
            if !t.is_empty() {
                out.push(Block::Title(t));
            }
        } else if let Some(p) = point {
            let t = inline(p);
            if !t.is_empty() {
                out.push(Block::Point(t));
            }
        } else if !l.starts_with("---") && !l.starts_with('|') {
            para.push_str(l);
            para.push(if code { '\n' } else { ' ' });
        }
    }
    flush(&mut para, &mut out);
    out
}
fn inline(s: &str) -> String {
    let mut o = String::new();
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let find = |from: usize, what: char| c[from..].iter().position(|x| *x == what).map(|p| p + from);
    while i < c.len() {
        match c[i] {
            '<' if c.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || "/!".contains(*n)) => match find(i, '>') {
                Some(e) => i = e + 1,
                None => break,
            },
            // A picture leaves nothing; a link leaves its words. Links may hold pictures.
            '!' if c.get(i + 1) == Some(&'[') => {
                i = find(i, ']').filter(|e| c.get(e + 1) == Some(&'(')).and_then(|e| find(e, ')')).map_or(i + 2, |e| e + 1);
            }
            '[' => i += 1,
            ']' if c.get(i + 1) == Some(&'(') => i = find(i, ')').map_or(i + 2, |e| e + 1),
            ']' | '`' => i += 1,
            '*' | '_' if c.get(i + 1) == Some(&c[i]) || o.is_empty() || o.ends_with(' ') || c.get(i + 1).is_none_or(|n| !n.is_alphanumeric()) => i += 1,
            '\\' => i += 1,
            x => {
                o.push(x);
                i += 1;
            }
        }
    }
    for (a, b) in [("&nbsp;", " "), ("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'")] {
        o = o.replace(a, b);
    }
    // Emoji pictures and bare badges aside, single spaces only.
    o.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptions() {
        let b = plain("# **Hello** world\n![x](http://a/b.png)\n[![b](u)](v)\nIt *is* a [link](http://x) for snake_case <b>now</b>.\n\n- one\n- `two`\n");
        assert_eq!(b, [Block::Title("Hello world".into()), Block::Text("It is a link for snake_case now.".into()), Block::Point("one".into()), Block::Point("two".into())]);
    }
    #[test]
    fn facets_follow_the_instance() {
        let q = Query { lock: Some(Lock { mc: "1.21.8".into(), loader: Loader::Quilt }), tags: vec![("magic", true), ("cursed", false)], ..Default::default() };
        assert_eq!(q.facets(), r#"[["project_type:mod"],["versions:1.21.8"],["categories:quilt","categories:fabric"],["categories:magic"],["categories!=cursed"]]"#);
    }
}

#[cfg(test)]
mod says_tests {
    #[test]
    fn a_message_is_known_by_its_template() {
        assert!(super::says("Sodium is not for Minecraft 1.8.9", "{0} is not for Minecraft {1}"));
        assert!(!super::says("Sodium is ready", "{0} is not for Minecraft {1}"));
    }
}
