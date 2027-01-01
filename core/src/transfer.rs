//! Copying, finding, importing and exporting profiles. Originals are only ever read, and a
//! failed or cancelled operation removes nothing but the folder it created itself.

use crate::{
    loaders,
    meta::{self, safe_rel},
    net::{self, CANCELLED, Job},
    store::{Instance, Loader, Store},
    sys,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Text and 0..1; returning false cancels.
pub type Progress<'a> = &'a (dyn Fn(&str, f32) -> bool + Sync);

/// A profile another launcher has on this PC.
#[derive(Clone, Debug)]
pub struct Found {
    pub launcher: String,
    pub name: String,
    pub version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    /// Its .minecraft folder.
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Export {
    /// A .mrpack: mods and settings, no worlds.
    Modrinth,
    /// An Overgrove .zip with worlds and settings, to move to another PC.
    Everything,
}

/// What an import takes from another launcher's game folder.
const COPIED: [&str; 8] = ["saves", "mods", "resourcepacks", "shaderpacks", "config", "screenshots", "options.txt", "servers.dat"];
/// Where a .mrpack is allowed to download from.
const HOSTS: [&str; 4] = ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];
/// Logs and caches that never leave this PC.
const LEFT_BEHIND: [&str; 10] =
    ["logs", "crash-reports", "cache", ".cache", ".fabric", ".quilt", ".mixin.out", "debug", "downloads", "server-resource-packs"];

struct Meter<'a> {
    progress: Progress<'a>,
    text: &'a str,
    done: u64,
    total: u64,
}

impl Meter<'_> {
    fn add(&mut self, bytes: u64) -> Result<(), String> {
        self.done += bytes;
        let at = (self.done as f32 / self.total.max(1) as f32).min(1.0);
        if (self.progress)(self.text, at) { Ok(()) } else { Err(CANCELLED.into()) }
    }

    /// Copies in pieces, so big worlds show progress and can be cancelled.
    fn pipe(&mut self, from: &mut dyn Read, to: &mut dyn Write, what: &str) -> Result<(), String> {
        let mut buf = vec![0; 128 * 1024];
        loop {
            let n = from.read(&mut buf).map_err(|e| format!("Couldn't read {what}: {e}"))?;
            if n == 0 {
                return Ok(());
            }
            to.write_all(&buf[..n]).map_err(|e| format!("Couldn't write {what}: {e}. Check free disk space."))?;
            self.add(n as u64)?;
        }
    }
}

struct File {
    /// Relative, with forward slashes.
    rel: String,
    path: PathBuf,
    size: u64,
}

/// Every file under `path`. Links and junctions are left alone, so nothing outside is reached.
fn walk(path: &Path, rel: &str, out: &mut Vec<File>) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't read {}: {e}", path.display());
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(fail(e)),
    };
    if meta.is_file() {
        out.push(File { rel: rel.into(), path: path.into(), size: meta.len() });
    } else if meta.is_dir() {
        for entry in fs::read_dir(path).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            walk(&entry.path(), &rel, out)?;
        }
    }
    Ok(())
}

fn copy_all(files: &[File], to: &Path, progress: Progress) -> Result<(), String> {
    let total = files.iter().map(|f| f.size).sum();
    let mut meter = Meter { progress, text: "Copying", done: 0, total };
    meter.add(0)?;
    for file in files {
        let dest = to.join(&file.rel);
        let fail = |e: std::io::Error| format!("Couldn't copy {}: {e}", file.rel);
        dest.parent().map_or(Ok(()), fs::create_dir_all).map_err(fail)?;
        let mut from = fs::File::open(&file.path).map_err(fail)?;
        // create_new: never writes over anything.
        let mut out = fs::File::create_new(&dest).map_err(fail)?;
        meter.pipe(&mut from, &mut out, &file.rel)?;
    }
    Ok(())
}

/// Makes a new instance and lets `fill` put files in it; on failure the new folder goes again.
fn build(
    store: &mut Store,
    name: &str,
    version: &str,
    loader: Loader,
    fill: impl FnOnce(&mut Instance, &Path) -> Result<(), String>,
) -> Result<Instance, String> {
    let mut i = store.create(name, version, loader)?;
    let dir = store.root.join("instances").join(&i.id);
    let done = fill(&mut i, &dir).and_then(|()| store.save_instance(&i));
    let at = store.instances.iter().position(|x| x.id == i.id);
    match (done, at) {
        (Ok(()), Some(at)) => {
            store.instances[at] = i.clone();
            Ok(i)
        }
        (done, at) => {
            // Only ever the folder create() just made.
            let _ = fs::remove_dir_all(&dir);
            if let Some(at) = at {
                store.instances.remove(at);
            }
            Err(done.err().unwrap_or_else(|| "The new instance disappeared.".into()))
        }
    }
}

pub fn duplicate(store: &mut Store, id: &str, name: &str, progress: Progress) -> Result<Instance, String> {
    let old = store.instances.iter().find(|i| i.id == id).cloned().ok_or("That instance doesn't exist any more.")?;
    let from = store.root.join("instances").join(&old.id);
    let mut files = Vec::new();
    walk(&from, "", &mut files)?;
    let skip = ["instance.json", "server/", "latest.log", "setups/", "hunt.json", "minecraft/logs/", "minecraft/crash-reports/"];
    files.retain(|f| !skip.iter().any(|s| f.rel.starts_with(s)) && !f.rel.ends_with("session.lock"));
    build(store, name, &old.version, old.loader, |i, dir| {
        let new = Instance { id: i.id.clone(), name: i.name.clone(), last_played: 0, total_seconds: 0, sessions: vec![], days: Default::default(), ..old.clone() };
        *i = new;
        copy_all(&files, dir, progress)
    })
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn str_of(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// The loader in a name like "forge-47.2.0" or "fabric-0.15.11-1.21.1".
fn named_loader(name: &str) -> (Loader, Option<String>) {
    let (kind, rest) = name.split_once('-').unwrap_or((name, ""));
    let loader = Loader::ALL.into_iter().skip(1).find(|l| l.slug().eq_ignore_ascii_case(kind)).unwrap_or(Loader::Vanilla);
    let version = match loader {
        Loader::Vanilla => None,
        Loader::Fabric | Loader::Quilt => rest.rsplit_once('-').map(|(v, _)| v).or(Some(rest)),
        _ => Some(rest),
    };
    (loader, version.filter(|v| !v.is_empty()).map(String::from))
}

/// The official launcher's version ids: the loader, its version and (when written) Minecraft's.
fn version_id(id: &str) -> (Loader, Option<String>, Option<String>) {
    for loader in [Loader::Fabric, Loader::Quilt] {
        if let Some((lv, mc)) = id.strip_prefix(&format!("{}-loader-", loader.slug())).and_then(|r| r.rsplit_once('-')) {
            return (loader, Some(lv.into()), Some(mc.into()));
        }
    }
    if let Some(lv) = id.strip_prefix("neoforge-") {
        return (Loader::NeoForge, Some(lv.into()), None);
    }
    if let Some((mc, rest)) = id.split_once("-forge-") {
        return (Loader::Forge, Some(rest.into()), Some(mc.into()));
    }
    if let Some((mc, rest)) = id.split_once("-Forge") {
        return (Loader::Forge, rest.split('-').next().map(String::from), Some(mc.into()));
    }
    (Loader::Vanilla, None, Some(id.into()))
}

/// Prism / MultiMC / PolyMC's mmc-pack.json.
fn mmc_pack(pack: &Value) -> (Option<String>, Loader, Option<String>) {
    let (mut mc, mut loader, mut lv) = (None, Loader::Vanilla, None);
    for c in pack["components"].as_array().into_iter().flatten() {
        let found = match c["uid"].as_str() {
            Some("net.minecraft") => {
                mc = str_of(&c["version"]);
                continue;
            }
            Some("net.fabricmc.fabric-loader") => Loader::Fabric,
            Some("org.quiltmc.quilt-loader") => Loader::Quilt,
            Some("net.minecraftforge") => Loader::Forge,
            Some("net.neoforged") => Loader::NeoForge,
            _ => continue,
        };
        (loader, lv) = (found, str_of(&c["version"]));
    }
    (mc, loader, lv)
}

fn found(launcher: &str, name: String, mc: Option<String>, loader: (Loader, Option<String>), path: PathBuf) -> Option<Found> {
    let mut files = Vec::new();
    for item in COPIED {
        // An unreadable folder only makes the size smaller here; importing reports it.
        let _ = walk(&path.join(item), item, &mut files);
    }
    let size = files.iter().map(|f| f.size).sum();
    path.is_dir().then(|| Found {
        launcher: launcher.into(),
        name,
        version: mc.unwrap_or_default(),
        loader: loader.0,
        loader_version: loader.1,
        path,
        size,
    })
}

fn folders(dir: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
}

fn official(minecraft: &Path, out: &mut Vec<Found>) {
    let Some(profiles) = read_json(&minecraft.join("launcher_profiles.json")) else {
        if minecraft.join("saves").is_dir() || minecraft.join("mods").is_dir() {
            out.extend(found("Minecraft Launcher", "Minecraft".into(), None, (Loader::Vanilla, None), minecraft.into()));
        }
        return;
    };
    let mut list: Vec<&Value> = profiles["profiles"].as_object().into_iter().flat_map(|p| p.values()).collect();
    // Profiles often share a folder; the last one played speaks for it.
    list.sort_by_key(|p| std::cmp::Reverse(p["lastUsed"].as_str().unwrap_or("")));
    let latest = read_json(&minecraft.join("versions/version_manifest_v2.json"));
    let mut seen = Vec::new();
    for p in list {
        let path = str_of(&p["gameDir"]).map_or_else(|| minecraft.to_path_buf(), PathBuf::from);
        if seen.contains(&path) {
            continue;
        }
        let mut id = str_of(&p["lastVersionId"]).unwrap_or_default();
        if let Some(kind) = id.strip_prefix("latest-") {
            id = latest.as_ref().and_then(|m| str_of(&m["latest"][kind])).unwrap_or_default();
        }
        let (loader, lv, mut mc) = version_id(&id);
        // The installed version json says which Minecraft a loader sits on.
        if loader != Loader::Vanilla && !id.contains(['/', '\\']) {
            let json = read_json(&minecraft.join("versions").join(&id).join(format!("{id}.json")));
            mc = json.and_then(|j| str_of(&j["inheritsFrom"])).or(mc);
        }
        let name = str_of(&p["name"]).unwrap_or_else(|| "Minecraft".into());
        seen.push(path.clone());
        out.extend(found("Minecraft Launcher", name, mc.filter(|m| !m.is_empty()), (loader, lv), path));
    }
}

/// `key=value` from an instance.cfg or launcher .cfg.
fn ini<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(str::trim).filter(|v| !v.is_empty())
}

fn multimc(launcher: &str, home: &Path, out: &mut Vec<Found>) {
    let cfg = fs::read_to_string(home.join(format!("{}.cfg", launcher.to_lowercase().replace(' ', "")))).unwrap_or_default();
    let instances = home.join(ini(&cfg, "InstanceDir").unwrap_or("instances"));
    for (folder, dir) in folders(&instances) {
        let Some(pack) = read_json(&dir.join("mmc-pack.json")) else { continue };
        let (mc, loader, lv) = mmc_pack(&pack);
        let cfg = fs::read_to_string(dir.join("instance.cfg")).unwrap_or_default();
        let game = if dir.join(".minecraft").is_dir() { dir.join(".minecraft") } else { dir.join("minecraft") };
        out.extend(found(launcher, ini(&cfg, "name").unwrap_or(&folder).into(), mc, (loader, lv), game));
    }
}

/// The Modrinth App keeps this in a database we can't read, but the game's log says it.
fn from_log(game: &Path) -> (Option<String>, Loader, Option<String>) {
    let mut head = Vec::new();
    if let Ok(f) = fs::File::open(game.join("logs/latest.log")) {
        let _ = f.take(64 * 1024).read_to_end(&mut head);
    }
    let log = String::from_utf8_lossy(&head);
    let word_after = |key: &str| {
        let rest = log.split_once(key)?.1.trim_start_matches([' ', ',']);
        rest.split(|c: char| c.is_whitespace() || c == ',' || c == ']').next().filter(|w| !w.is_empty()).map(String::from)
    };
    for (loader, key) in [(Loader::Fabric, "with Fabric Loader "), (Loader::Quilt, "with Quilt Loader ")] {
        if let Some(lv) = word_after(key) {
            return (word_after("Loading Minecraft "), loader, Some(lv));
        }
    }
    for (loader, key) in [(Loader::NeoForge, "--fml.neoForgeVersion"), (Loader::Forge, "--fml.forgeVersion")] {
        if let Some(lv) = word_after(key) {
            return (word_after("--fml.mcVersion"), loader, Some(lv));
        }
    }
    (None, Loader::Vanilla, None)
}

/// Looks only in the launchers' standard places.
fn find_in(appdata: &Path, home: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    // Windows keeps the official game in APPDATA; Linux puts it beside the player's own folder.
    #[cfg(windows)]
    official(&appdata.join(".minecraft"), &mut out);
    #[cfg(not(windows))]
    official(&home.join(".minecraft"), &mut out);
    for (launcher, folder) in [("Prism Launcher", "PrismLauncher"), ("MultiMC", "MultiMC"), ("PolyMC", "PolyMC")] {
        multimc(launcher, &appdata.join(folder), &mut out);
    }
    for (folder, dir) in folders(&home.join("curseforge/minecraft/Instances")) {
        let Some(j) = read_json(&dir.join("minecraftinstance.json")) else { continue };
        let loader = named_loader(j["baseModLoader"]["name"].as_str().unwrap_or(""));
        out.extend(found("CurseForge", str_of(&j["name"]).unwrap_or(folder), str_of(&j["gameVersion"]), loader, dir));
    }
    for app in ["ModrinthApp", "com.modrinth.theseus"] {
        for (folder, dir) in folders(&appdata.join(app).join("profiles")) {
            let old = read_json(&dir.join("profile.json"));
            let (mc, loader, lv) = match old.as_ref().map(|j| &j["metadata"]) {
                Some(m) if m["game_version"].is_string() => {
                    let loader = named_loader(m["loader"].as_str().unwrap_or("")).0;
                    (str_of(&m["game_version"]), loader, str_of(&m["loader_version"]["id"]))
                }
                _ => from_log(&dir),
            };
            out.extend(found("Modrinth App", folder, mc, (loader, lv), dir));
        }
    }
    for (folder, dir) in folders(&appdata.join("ATLauncher/instances")) {
        let Some(j) = read_json(&dir.join("instance.json")) else { continue };
        let chosen = &j["launcher"]["loaderVersion"];
        let loader = named_loader(&chosen["type"].as_str().unwrap_or("").to_lowercase()).0;
        let name = str_of(&j["launcher"]["name"]).unwrap_or(folder);
        out.extend(found("ATLauncher", name, str_of(&j["id"]), (loader, str_of(&chosen["version"])), dir));
    }
    for (folder, dir) in folders(&appdata.join("gdlauncher_next/instances")) {
        let Some(j) = read_json(&dir.join("config.json")) else { continue };
        let l = &j["loader"];
        let loader = named_loader(l["loaderType"].as_str().unwrap_or("")).0;
        let mc = str_of(&l["mcVersion"]);
        // Forge is written "1.20.1-47.2.0" there.
        let lv = str_of(&l["loaderVersion"]).map(|v| match &mc {
            Some(mc) => v.strip_prefix(&format!("{mc}-")).unwrap_or(&v).to_string(),
            None => v,
        });
        out.extend(found("GDLauncher", folder, mc, (loader, lv), dir));
    }
    out
}

pub fn find_profiles() -> Vec<Found> {
    let (appdata, home) = sys::profile_roots();
    // Never search relative to wherever we happen to be running.
    if !appdata.is_absolute() || !home.is_absolute() {
        return Vec::new();
    }
    find_in(&appdata, &home)
}

pub fn import_found(store: &mut Store, f: &Found, progress: Progress) -> Result<Instance, String> {
    if !f.path.is_dir() {
        return Err(format!("{} isn't there any more.", f.path.display()));
    }
    let version = match f.version.as_str() {
        "" => {
            let all = meta::versions(&store.root)?;
            all.into_iter().find(|v| v.release).ok_or("Couldn't tell which Minecraft version to use.")?.id
        }
        v => v.to_string(),
    };
    let mut files = Vec::new();
    for item in COPIED {
        walk(&f.path.join(item), item, &mut files)?;
    }
    files.retain(|f| !f.rel.ends_with("session.lock"));
    build(store, &f.name, &version, f.loader, |i, dir| {
        i.loader_version = f.loader_version.clone();
        copy_all(&files, &dir.join("minecraft"), progress)
    })
}

#[derive(Deserialize, Serialize)]
struct Index {
    #[serde(rename = "formatVersion")]
    format: u32,
    game: String,
    #[serde(rename = "versionId", default)]
    version_id: String,
    name: String,
    files: Vec<IndexFile>,
    dependencies: std::collections::BTreeMap<String, String>,
}
#[derive(Deserialize, Serialize)]
struct IndexFile {
    path: String,
    hashes: Hashes,
    #[serde(default, skip_serializing)]
    env: Option<Env>,
    downloads: Vec<String>,
    #[serde(rename = "fileSize", default)]
    size: u64,
}
#[derive(Deserialize, Serialize)]
struct Hashes {
    sha1: String,
    #[serde(default)]
    sha512: String,
}
#[derive(Deserialize)]
struct Env {
    client: Option<String>,
}

fn allowed_url(url: &str) -> bool {
    url.strip_prefix("https://").and_then(|r| r.split_once('/')).is_some_and(|(host, _)| HOSTS.contains(&host))
}

/// The loader's name in a .mrpack's dependencies.
fn dependency(loader: Loader) -> String {
    match loader {
        Loader::Fabric | Loader::Quilt => format!("{}-loader", loader.slug()),
        _ => loader.slug().into(),
    }
}

/// The files a .mrpack wants on a client, with safe paths and allowed addresses.
fn pack_files(index: &Index) -> Result<Vec<(&IndexFile, &str, &str)>, String> {
    if index.format != 1 || index.game != "minecraft" {
        return Err("This pack is in a format Overgrove doesn't know.".into());
    }
    let wanted = index.files.iter().filter(|f| f.env.as_ref().and_then(|e| e.client.as_deref()) != Some("unsupported"));
    wanted
        .map(|f| {
            let path = safe_rel(&f.path)?;
            let url = f.downloads.iter().find(|u| allowed_url(u));
            let url = url.ok_or_else(|| format!("{path} would be downloaded from a place packs aren't allowed to use."))?;
            if f.hashes.sha1.len() != 40 {
                return Err(format!("{path} has no checksum, so the pack can't be trusted."));
            }
            Ok((f, path, url.as_str()))
        })
        .collect()
}

/// The content.json entry for a file that came from Modrinth.
fn content_entry(file: &IndexFile, path: &str, url: &str) -> Option<Value> {
    let (project, rest) = url.strip_prefix("https://cdn.modrinth.com/data/")?.split_once("/versions/")?;
    let kind = match path.split_once('/')?.0 {
        "mods" => "mod",
        "resourcepacks" => "resourcepack",
        "shaderpacks" => "shader",
        "datapacks" => "datapack",
        _ => return None,
    };
    let title = path.rsplit('/').next()?;
    Some(json!({
        "kind": kind, "project": project, "version": rest.split('/').next()?, "title": title, "file": path, "url": url,
        "sha1": file.hashes.sha1, "sha512": file.hashes.sha512, "size": file.size, "number": "", "icon": null,
    }))
}

type Zip = ZipArchive<fs::File>;

fn entry_names(zip: &Zip) -> Vec<String> {
    zip.file_names().flatten().map(|n| n.to_string()).collect()
}

fn entry_text(zip: &mut Zip, name: &str) -> Result<String, String> {
    let mut s = String::new();
    zip.by_name(name)
        .map_err(|e| e.to_string())
        .and_then(|f| f.take(16 << 20).read_to_string(&mut s).map_err(|e| e.to_string()))
        .map_err(|e| format!("Couldn't read {name} in that file: {e}"))?;
    Ok(s)
}

/// Unpacks everything under `prefix` into `to`, refusing paths that would leave it.
fn unpack(zip: &mut Zip, prefix: &str, to: &Path, skip: &[&str], progress: Progress) -> Result<(), String> {
    let names: Vec<String> = entry_names(zip).into_iter().filter(|n| n.starts_with(prefix) && !n.ends_with('/')).collect();
    let mut total = 0;
    for name in &names {
        total += zip.by_name(name).map_or(0, |e| e.size());
    }
    let mut meter = Meter { progress, text: "Unpacking", done: 0, total };
    for name in &names {
        let rel = safe_rel(&name[prefix.len()..])?;
        if rel.is_empty() || skip.iter().any(|s| rel.starts_with(s)) {
            continue;
        }
        let mut entry = zip.by_name(name).map_err(|e| format!("That file is damaged at {name}: {e}"))?;
        if entry.is_symlink() {
            continue;
        }
        let dest = to.join(rel);
        let fail = |e: std::io::Error| format!("Couldn't unpack {rel}: {e}");
        dest.parent().map_or(Ok(()), fs::create_dir_all).map_err(fail)?;
        let mut out = fs::File::create(&dest).map_err(fail)?;
        meter.pipe(&mut entry, &mut out, rel)?;
    }
    Ok(())
}

fn import_mrpack(store: &mut Store, zip: &mut Zip, progress: Progress) -> Result<Instance, String> {
    let index: Index = serde_json::from_str(&entry_text(zip, "modrinth.index.json")?).map_err(|e| format!("This pack's list of files is damaged: {e}"))?;
    let files = pack_files(&index)?;
    let mc = index.dependencies.get("minecraft").ok_or("This pack doesn't say which Minecraft it needs.")?;
    let loader = Loader::ALL.into_iter().skip(1).find(|l| index.dependencies.contains_key(&dependency(*l))).unwrap_or(Loader::Vanilla);
    build(store, &index.name, mc, loader, |i, dir| {
        i.loader_version = index.dependencies.get(&dependency(loader)).cloned();
        let game = dir.join("minecraft");
        let jobs: Vec<Job> = files
            .iter()
            .map(|(f, path, url)| Job { url: url.to_string(), path: game.join(path), sha1: Some(f.hashes.sha1.clone()), size: f.size })
            .collect();
        let total: u64 = jobs.iter().map(|j| j.size).sum();
        let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
        let report = |n: i64| {
            let all = done.fetch_add(n as u64, Relaxed).wrapping_add(n as u64);
            // Downloads are the slow part: most of the bar.
            if !progress(&format!("Downloading the pack's files{}", net::amount(all, total)), 0.9 * (all as f32 / total.max(1) as f32).min(1.0)) {
                cancel.store(true, Relaxed);
            }
        };
        report(0);
        net::download_all(&net::missing(jobs), &cancel, &report)?;
        for (f, path, _) in &files {
            if !f.hashes.sha512.is_empty() {
                let data = fs::read(game.join(path)).map_err(|e| format!("Couldn't read {path}: {e}"))?;
                let hash = net::data_hash::<64>(net::SHA512, &data);
                if hash.is_some_and(|h| !net::hex(&h).eq_ignore_ascii_case(&f.hashes.sha512)) {
                    return Err(format!("{path} doesn't match the pack's checksum, so nothing was installed."));
                }
            }
        }
        let rest = |text: &str, at: f32| progress(text, 0.9 + 0.1 * at);
        unpack(zip, "overrides/", &game, &[], &rest)?;
        unpack(zip, "client-overrides/", &game, &[], &rest)?;
        let bundled_island = game.join("overgrove-island.json");
        if bundled_island.is_file() {
            let _ = fs::rename(&bundled_island, dir.join("island.json"));
        }
        let content: Vec<Value> = files.iter().filter_map(|(f, path, url)| content_entry(f, path, url)).collect();
        fs::write(dir.join("content.json"), json!(content).to_string()).map_err(|e| format!("Couldn't save the list of mods: {e}"))
    })
}

fn import_overgrove(store: &mut Store, zip: &mut Zip, progress: Progress) -> Result<Instance, String> {
    let saved: Value = serde_json::from_str(&entry_text(zip, "overgrove.json")?).map_err(|_| "That Overgrove export is damaged.")?;
    let old: Instance = serde_json::from_value(saved["instance"].clone()).map_err(|_| "That Overgrove export is damaged.")?;
    if old.loader == Loader::Bedrock {
        return Err("That file is for Bedrock, which needs no export: its worlds stay in the game.".into());
    }
    let content = entry_names(zip).iter().any(|n| n == "content.json").then(|| entry_text(zip, "content.json")).transpose()?;
    let island = entry_names(zip).iter().any(|n| n == "island.json").then(|| entry_text(zip, "island.json")).transpose()?;
    build(store, &old.name, &old.version, old.loader, |i, dir| {
        // Java's options can run programs, and this file may come from a stranger.
        *i = Instance { id: i.id.clone(), java: None, jvm_args: String::new(), ..old.clone() };
        unpack(zip, "minecraft/", &dir.join("minecraft"), &[], progress)?;
        if let Some(island) = &island {
            fs::write(dir.join("island.json"), island).map_err(|e| format!("Couldn't save the custom island: {e}"))?;
        }
        content.map_or(Ok(()), |c| fs::write(dir.join("content.json"), c).map_err(|e| format!("Couldn't save the list of mods: {e}")))
    })
}

/// A Prism or MultiMC export; `top` is the folder inside the zip, if any.
fn import_mmc(store: &mut Store, zip: &mut Zip, top: &str, file: &Path, progress: Progress) -> Result<Instance, String> {
    let pack: Value = serde_json::from_str(&entry_text(zip, &format!("{top}mmc-pack.json"))?).map_err(|_| "That instance export is damaged.")?;
    let (mc, loader, lv) = mmc_pack(&pack);
    let mc = mc.ok_or("That export doesn't say which Minecraft it needs.")?;
    let cfg = entry_text(zip, &format!("{top}instance.cfg")).unwrap_or_default();
    let stem = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let names = entry_names(zip);
    let game = [".minecraft/", "minecraft/"].into_iter().map(|g| format!("{top}{g}")).find(|g| names.iter().any(|n| n.starts_with(g)));
    build(store, ini(&cfg, "name").unwrap_or(&stem), &mc, loader, |i, dir| {
        i.loader_version = lv;
        let on = |key: &str| ini(&cfg, key) == Some("true");
        let number = |key: &str| ini(&cfg, key).and_then(|v| v.parse().ok());
        if on("OverrideMemory") {
            i.memory_mb = number("MaxMemAlloc");
        }
        if on("OverrideWindow") {
            i.window = number("MinecraftWinWidth").zip(number("MinecraftWinHeight")).map(|(w, h)| [w, h]);
            i.fullscreen = on("LaunchMaximized");
        }
        let left: Vec<&str> = LEFT_BEHIND.to_vec();
        match &game {
            Some(game) => unpack(zip, game, &dir.join("minecraft"), &left, progress),
            None => Ok(()),
        }
    })
}

pub fn import_file(store: &mut Store, file: &Path, progress: Progress) -> Result<Instance, String> {
    let bad = |e: &dyn std::fmt::Display| format!("Couldn't open {}: {e}", file.display());
    let mut zip = ZipArchive::new(fs::File::open(file).map_err(|e| bad(&e))?).map_err(|e| bad(&e))?;
    let names = entry_names(&zip);
    let has = |n: &str| names.iter().any(|x| x == n);
    if has("modrinth.index.json") {
        return import_mrpack(store, &mut zip, progress);
    }
    if has("overgrove.json") {
        return import_overgrove(store, &mut zip, progress);
    }
    let top = names.iter().filter_map(|n| n.strip_suffix("mmc-pack.json")).find(|top| top.matches('/').count() <= 1);
    match top.map(String::from) {
        Some(top) => import_mmc(store, &mut zip, &top, file, progress),
        None => Err("That isn't a Modrinth pack, a Prism or MultiMC export, or an Overgrove export.".into()),
    }
}

/// Whether a file in the game folder may go into an export.
fn may_leave(rel: &str) -> bool {
    let top = rel.split('/').next().unwrap_or("");
    let name = rel.rsplit('/').next().unwrap_or("").to_lowercase();
    if LEFT_BEHIND.contains(&top) || name == "session.lock" || name.starts_with("launcher_") || name.starts_with("usercache") || name.starts_with("usernamecache") {
        return false;
    }
    // Some mods keep sign-ins in their config.
    let players = ["mods", "saves", "resourcepacks", "shaderpacks", "screenshots"].contains(&top);
    players || !["token", "account", "credential", "password", "session"].iter().any(|w| name.contains(w))
}

pub fn export(store: &Store, id: &str, to: &Path, what: Export, progress: Progress) -> Result<(), String> {
    let instance = store.instances.iter().find(|i| i.id == id).ok_or("That instance doesn't exist any more.")?;
    let exists = || format!("There is already a file at {}. Pick another name.", to.display());
    if to.exists() {
        return Err(exists());
    }
    let dir = store.root.join("instances").join(&instance.id);
    let game = dir.join("minecraft");
    let mut files = Vec::new();
    walk(&game, "", &mut files)?;
    files.retain(|f| may_leave(&f.rel));

    let mut texts: Vec<(&str, String)> = Vec::new();
    let prefix = match what {
        Export::Everything => {
            let mut saved = instance.clone();
            saved.java = None; // a path on this PC
            if ["token", "password", "secret"].iter().any(|w| saved.jvm_args.to_lowercase().contains(w)) {
                saved.jvm_args.clear();
            }
            texts.push(("overgrove.json", json!({"format": 1, "instance": saved}).to_string()));
            if let Ok(content) = fs::read_to_string(dir.join("content.json")) {
                texts.push(("content.json", content));
            }
            if let Ok(island) = fs::read_to_string(dir.join("island.json")) {
                texts.push(("island.json", island));
            }
            "minecraft/"
        }
        Export::Modrinth => {
            files.retain(|f| ["mods/", "config/", "resourcepacks/", "shaderpacks/"].iter().any(|d| f.rel.starts_with(d)));
            let content = read_json(&dir.join("content.json")).unwrap_or_default();
            let listed = content.as_array().map(Vec::as_slice).unwrap_or_default();
            let mut downloads = Vec::new();
            for item in listed {
                let text = |k: &str| item[k].as_str().unwrap_or("").to_string();
                let (path, url, sha1, sha512) = (text("file"), text("url"), text("sha1"), text("sha512"));
                // Only a file that is still exactly what was downloaded can be listed by address.
                let same = safe_rel(&path).is_ok() && !path.starts_with("saves/") && net::matches_sha1(&game.join(&path), &sha1);
                if same && allowed_url(&url) && sha512.len() == 128 {
                    let size = fs::metadata(game.join(&path)).map_or(0, |m| m.len());
                    files.retain(|f| f.rel != path);
                    downloads.push(IndexFile { path, hashes: Hashes { sha1, sha512 }, env: None, downloads: vec![url], size });
                }
            }
            let mut dependencies = std::collections::BTreeMap::from([("minecraft".to_string(), instance.version.clone())]);
            if instance.loader != Loader::Vanilla {
                let lv = match &instance.loader_version {
                    Some(v) => v.clone(),
                    None => loaders::recommended(&store.root, instance.loader, &instance.version)?.remove(0),
                };
                dependencies.insert(dependency(instance.loader), lv);
            }
            let index = Index { format: 1, game: "minecraft".into(), version_id: "1.0.0".into(), name: instance.name.clone(), files: downloads, dependencies };
            texts.push(("modrinth.index.json", serde_json::to_string_pretty(&index).map_err(|e| e.to_string())?));
            if let Ok(island) = fs::read_to_string(dir.join("island.json")) {
                texts.push(("overrides/overgrove-island.json", island));
            }
            "overrides/"
        }
    };

    let mut part = to.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = PathBuf::from(part);
    let fail = |e: &dyn std::fmt::Display| format!("Couldn't write {}: {e}. Check free disk space.", to.display());
    let out = fs::File::create_new(&part).map_err(|e| fail(&e))?;
    let written = (|| {
        let mut zip = ZipWriter::new(out);
        let options = |name: &str| {
            // Already compressed; squeezing it again only takes time.
            let packed = [".jar", ".zip", ".png", ".ogg", ".mca", ".gz"].iter().any(|e| name.ends_with(e));
            let method = if packed { CompressionMethod::Stored } else { CompressionMethod::Deflated };
            SimpleFileOptions::default().compression_method(method).large_file(true)
        };
        for (name, text) in &texts {
            zip.start_file(*name, options(name)).map_err(|e| fail(&e))?;
            zip.write_all(text.as_bytes()).map_err(|e| fail(&e))?;
        }
        let total = files.iter().map(|f| f.size).sum();
        let mut meter = Meter { progress, text: "Packing", done: 0, total };
        meter.add(0)?;
        for f in &files {
            let mut from = fs::File::open(&f.path).map_err(|e| format!("Couldn't read {}: {e}. Close the game and try again.", f.rel))?;
            zip.start_file(format!("{prefix}{}", f.rel), options(&f.rel)).map_err(|e| fail(&e))?;
            meter.pipe(&mut from, &mut zip, &f.rel)?;
        }
        zip.finish().map_err(|e| fail(&e))?;
        if to.exists() {
            return Err(exists());
        }
        fs::rename(&part, to).map_err(|e| fail(&e))
    })();
    if written.is_err() {
        let _ = fs::remove_file(&part); // ours: created above
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("overgrove-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn version_ids_and_loader_names() {
        let is = |id, l, lv: &str, mc: &str| assert_eq!(version_id(id), (l, Some(lv.into()), Some(mc.into())), "{id}");
        is("fabric-loader-0.15.0-1.20.1", Loader::Fabric, "0.15.0", "1.20.1");
        is("quilt-loader-0.20.0-beta.9-1.20.1", Loader::Quilt, "0.20.0-beta.9", "1.20.1");
        is("1.20.1-forge-47.2.0", Loader::Forge, "47.2.0", "1.20.1");
        is("1.7.10-Forge10.13.4.1614-1.7.10", Loader::Forge, "10.13.4.1614", "1.7.10");
        assert_eq!(version_id("neoforge-21.1.77"), (Loader::NeoForge, Some("21.1.77".into()), None));
        assert_eq!(version_id("1.21.1"), (Loader::Vanilla, None, Some("1.21.1".into())));
        assert_eq!(named_loader("forge-47.2.0"), (Loader::Forge, Some("47.2.0".into())));
        assert_eq!(named_loader("fabric-0.15.11-1.21.1"), (Loader::Fabric, Some("0.15.11".into())));
        assert_eq!(named_loader(""), (Loader::Vanilla, None));
    }

    #[test]
    fn pack_rules() {
        let index = |path: &str, url: &str, client: &str| -> Index {
            serde_json::from_value(json!({"formatVersion":1,"game":"minecraft","name":"p","dependencies":{},
                "files":[{"path":path,"env":{"client":client},"downloads":[url],"hashes":{"sha1":"0".repeat(40)}}]})).unwrap()
        };
        let ok = "https://cdn.modrinth.com/data/AAAA/versions/BBBB/x.jar";
        assert_eq!(pack_files(&index("mods/x.jar", ok, "required")).unwrap().len(), 1);
        assert!(pack_files(&index("mods/x.jar", ok, "unsupported")).unwrap().is_empty());
        assert!(pack_files(&index("../x.jar", ok, "required")).is_err());
        assert!(pack_files(&index("C:/x.jar", ok, "required")).is_err());
        for bad in ["http://cdn.modrinth.com/x", "https://evil.example/x", "https://github.com.evil.example/x", "https://github.com@evil.example/x"] {
            assert!(pack_files(&index("mods/x.jar", bad, "required")).is_err(), "{bad}");
        }
        let file = &index("mods/x.jar", ok, "required").files[0];
        let entry = content_entry(file, "mods/x.jar", ok).unwrap();
        assert_eq!((entry["project"].as_str(), entry["version"].as_str(), entry["kind"].as_str()), (Some("AAAA"), Some("BBBB"), Some("mod")));
        assert!(net::hex(&net::data_hash::<64>(net::SHA512, b"abc").unwrap()).starts_with("ddaf35a193617aba"));
        assert!(may_leave("saves/w/level.dat") && !may_leave("logs/latest.log") && !may_leave("config/x_token.json"));
    }

    #[test]
    fn finds_other_launchers_and_round_trips() {
        let root = temp("transfer");
        let (appdata, home) = (root.join("appdata"), root.join("home"));
        // The official launcher keeps its profiles in the app data on Windows, in the home folder on Linux.
        #[cfg(windows)]
        let official = &appdata;
        #[cfg(not(windows))]
        let official = &home;
        put(&official.join(".minecraft/launcher_profiles.json"), r#"{"profiles":{"a":{"name":"Main","lastVersionId":"1.20.1","lastUsed":"2"},"b":{"name":"Old","lastVersionId":"1.8.9","lastUsed":"1"}}}"#);
        put(&appdata.join("PrismLauncher/instances/p/mmc-pack.json"), r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.neoforged","version":"21.1.5"}]}"#);
        put(&appdata.join("PrismLauncher/instances/p/instance.cfg"), "[General]\nname=Prism One\n");
        put(&appdata.join("PrismLauncher/instances/p/.minecraft/saves/w/level.dat"), "world");
        put(&appdata.join("PrismLauncher/instances/p/.minecraft/logs/latest.log"), "log");
        put(&appdata.join("PrismLauncher/instances/p/accounts.json"), "secret");
        let all = find_in(&appdata, &home);
        assert_eq!(all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Main", "Prism One"]);
        let prism = &all[1];
        assert_eq!((prism.loader, prism.version.as_str(), prism.size), (Loader::NeoForge, "1.21.1", 5));

        let mut store = Store { root: root.join("store"), instances: vec![], settings: Default::default() };
        let yes: Progress = &|_, _| true;
        let i = import_found(&mut store, prism, yes).unwrap();
        let game = store.game_dir(&i.id);
        assert!(game.join("saves/w/level.dat").is_file() && !game.join("logs").exists());
        put(&game.join("logs/latest.log"), "log");
        put(&game.join("config/a.txt"), "setting");

        let copy = duplicate(&mut store, &i.id, "Copy", yes).unwrap();
        assert!(store.game_dir(&copy.id).join("config/a.txt").is_file());
        assert!(duplicate(&mut store, &i.id, "Stop", &|_, _| false).is_err());
        assert!(store.instances.len() == 2 && !store.root.join("instances/stop").exists());

        let zip = root.join("all.zip");
        export(&store, &i.id, &zip, Export::Everything, yes).unwrap();
        assert!(export(&store, &i.id, &zip, Export::Everything, yes).is_err(), "never overwrites");
        let back = import_file(&mut store, &zip, yes).unwrap();
        assert_eq!((back.loader, back.version.as_str()), (Loader::NeoForge, "1.21.1"));
        let game = store.game_dir(&back.id);
        assert_eq!(fs::read_to_string(game.join("saves/w/level.dat")).unwrap(), "world");
        assert!(game.join("config/a.txt").is_file() && !game.join("logs").exists());
        let _ = fs::remove_dir_all(&root);
    }
}
