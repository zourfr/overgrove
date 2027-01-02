//! Preparing the files, starting Java and watching the game.

use crate::{
    dress::{self, Dress},
    account::Proof,
    meta::{self, Env, Version, arguments, parse, safe_rel, substitute},
    net::{self, CANCELLED, Job, lock},
    ping::parse_address,
    store::{self, Instance, check_id},
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{BufRead, BufReader, Read, Seek, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub(crate) mod horizon;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        System::SystemInformation::OSVERSIONINFOW,
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

const JAVA_ALL: &str = "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const ASSETS: &str = "https://resources.download.minecraft.net";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Preparing,
    /// Files are missing and on their way.
    Installing,
    /// The process started, no window yet.
    Starting,
    /// The game window is visible.
    Playing,
    Finished,
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub phase: Phase,
    pub text: String,
    /// 0..1, never goes back: 0..0.9 files, 0.9..1 while the game starts.
    pub progress: f32,
}

#[derive(Clone)]
pub enum Player {
    /// Mojang's official demo mode.
    Demo,
    Account { name: String, uuid: String, token: String, xuid: String, proof: Proof },
    /// Offline play, for someone who owns the game.
    Offline { name: String, uuid: String, proof: Proof },
}

/// Written by hand so the token can't end up in a log.
impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Player::Demo => f.write_str("Demo"),
            Player::Account { name, .. } => write!(f, "Account({name})"),
            Player::Offline { name, .. } => write!(f, "Offline({name})"),
        }
    }
}

/// What has been done so far, one line for each step. Whoever shows it may outlive the work.
pub type Steps = Arc<Mutex<Vec<String>>>;

/// Notes a step. The same step further along ("Downloading Java, 3 of 40 MB") takes the place of its last line.
pub fn step(to: &Steps, text: &str) {
    let name = |t: &str| t.split(", ").next().map(str::to_owned);
    let mut all = lock(to);
    match all.last_mut() {
        Some(last) if name(last) == name(text) => text.clone_into(last),
        _ => all.push(text.into()),
    }
}

struct Shared {
    status: Mutex<Status>,
    steps: Steps,
    cancel: AtomicBool,
    playing_since: Mutex<Option<Instant>>,
    played: AtomicU64,
    pid: AtomicU32,
}

impl Shared {
    fn set(&self, phase: Phase, text: impl Into<String>, progress: f32) {
        let mut s = lock(&self.status);
        if matches!(s.phase, Phase::Finished | Phase::Failed(_) | Phase::Cancelled) {
            return;
        }
        s.phase = phase;
        s.text = text.into();
        step(&self.steps, &s.text);
        s.progress = s.progress.max(progress.clamp(0.0, 1.0));
    }

    fn check(&self) -> Result<(), String> {
        if self.cancel.load(Relaxed) { Err(CANCELLED.into()) } else { Ok(()) }
    }

    fn note(&self, text: &str) -> Result<(), String> {
        self.check()?;
        self.set(Phase::Preparing, text, 0.0);
        Ok(())
    }
}

/// A running (or finished) launch. Cloning shares it; dropping it leaves the game running.
#[derive(Clone)]
pub struct Launch {
    shared: Arc<Shared>,
}

impl Launch {
    pub fn start(root: PathBuf, instance: Instance, memory_mb: u32, who: impl FnOnce(&dyn Fn(&str)) -> Result<Player, String> + Send + 'static, join: Option<String>, dress: Option<Dress>) -> Launch {
        let shared = Arc::new(Shared {
            status: Mutex::new(Status { phase: Phase::Preparing, text: "Getting ready".into(), progress: 0.0 }),
            steps: Steps::default(),
            cancel: AtomicBool::new(false),
            playing_since: Mutex::new(None),
            played: AtomicU64::new(0),
            pid: AtomicU32::new(0),
        });
        let s = shared.clone();
        let spawned = thread::Builder::new().name("overgrove-launch".into()).spawn(move || {
            let root: PathBuf = std::path::absolute(&root).unwrap_or(root).components().collect();
            let run = || {
                if instance.loader == crate::store::Loader::Bedrock {
                    let world = join.as_deref().and_then(|j| j.strip_prefix("world:"));
                    let done = crate::bedrock::play(instance.version == "Preview", instance.loader_version.is_some(), world, &s.cancel, &|phase, text, pid| {
                        s.pid.store(pid.unwrap_or(0), Relaxed);
                        if phase == Phase::Playing {
                            *lock(&s.playing_since) = Some(Instant::now());
                        }
                        let at = if phase == Phase::Playing { 1.0 } else { 0.9 };
                        s.set(phase, text, at);
                    });
                    let since = lock(&s.playing_since).take();
                    s.played.store(since.map_or(0, |t| t.elapsed().as_secs()), Relaxed);
                    s.pid.store(0, Relaxed);
                    return done;
                }
                if instance.auto_backup {
                    let _ = auto_backup_latest_world(&s, &root, &instance.id);
                }
                // Renewing a sign-in may take a moment, so it happens here and not in the window.
                let who = who(&|t| s.set(Phase::Preparing, t, 0.02))?;
                let ready = if instance.loader == crate::store::Loader::Horizon {
                    prepare_horizon(&s, &root, &instance, &who, join.as_deref())?
                } else {
                    let r = prepare(&s, &root, &instance, memory_mb, &who, join.as_deref())?;
                    dress::put_on(&meta::jar_path(&root, &instance.version), &instance.version, &r.game_dir, dress.as_ref());
                    r
                };
                play(&s, ready, &who)
            };
            // A bug must still end the launch rather than leave it spinning.
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
                .unwrap_or_else(|_| Err("Overgrove hit an internal error while launching. Please report it.".into()));
            match result {
                _ if s.cancel.load(Relaxed) => s.set(Phase::Cancelled, "Cancelled", 0.0),
                Ok(()) => s.set(Phase::Finished, "Minecraft closed", 1.0),
                // Stopped on purpose, with its own message.
                Err(e) if e.is_empty() => s.set(Phase::Cancelled, "Cancelled", 0.0),
                Err(e) => s.set(Phase::Failed(e.clone()), e, 0.0),
            }
        });
        if let Err(e) = spawned {
            let msg = format!("Windows couldn't start the launch: {e}");
            shared.set(Phase::Failed(msg.clone()), msg, 0.0);
        }
        Launch { shared }
    }

    pub fn status(&self) -> Status {
        lock(&self.shared.status).clone()
    }

    pub fn steps(&self) -> Steps {
        self.shared.steps.clone()
    }

    pub fn cancel(&self) {
        self.shared.cancel.store(true, Relaxed);
        // With a game running, Cancelled is reported once it has actually closed.
        let mut s = lock(&self.shared.status);
        if matches!(s.phase, Phase::Preparing | Phase::Installing) {
            (s.phase, s.text) = (Phase::Cancelled, "Cancelled".into());
            step(&self.shared.steps, "Cancelled");
        }
    }

    pub fn seconds_played(&self) -> u64 {
        let since = *lock(&self.shared.playing_since);
        since.map_or_else(|| self.shared.played.load(Relaxed), |t| t.elapsed().as_secs())
    }

    pub fn pid(&self) -> Option<u32> {
        let p = self.shared.pid.load(Relaxed);
        (p != 0).then_some(p)
    }

    pub fn memory_mb(&self) -> Option<u64> {
        let pid = self.pid()?;
        process_memory_mb(pid)
    }

    pub fn cpu_time_ms(&self) -> Option<u64> {
        let pid = self.pid()?;
        process_cpu_time_ms(pid)
    }
}

#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}
#[repr(C)]
#[derive(Default)]
struct FileTime {
    low: u32,
    high: u32,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
    fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
    fn GetProcessTimes(process: *mut std::ffi::c_void, create: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
}

fn process_memory_mb(pid: u32) -> Option<u64> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut c = std::mem::zeroed::<ProcessMemoryCounters>();
        c.cb = size_of::<ProcessMemoryCounters>() as u32;
        let ok = K32GetProcessMemoryInfo(h, &mut c, c.cb) != 0;
        CloseHandle(h);
        ok.then_some((c.working_set_size as u64) >> 20)
    }
}

fn process_cpu_time_ms(pid: u32) -> Option<u64> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut cr, mut ex, mut ke, mut us) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        let ok = GetProcessTimes(h, &mut cr, &mut ex, &mut ke, &mut us) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let k = ((ke.high as u64) << 32) | ke.low as u64;
        let u = ((us.high as u64) << 32) | us.low as u64;
        Some((k + u) / 10_000)
    }
}

fn collect_world_files(root: &Path, at: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(at) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_world_files(root, &p, out);
        } else if p.is_file() && e.file_name() != "session.lock" {
            out.push(p.strip_prefix(root).unwrap_or(&p).to_path_buf());
        }
    }
}

/// Set by the launcher: draws the small map kept beside a backup.
pub static BACKUP_PICTURE: std::sync::OnceLock<fn(&Path, &Path)> = std::sync::OnceLock::new();

fn auto_backup_latest_world(s: &Shared, root: &Path, instance_id: &str) -> Result<(), String> {
    let saves = store::game_dir(root, instance_id).join("saves");
    let mut latest: Option<(SystemTime, PathBuf, String)> = None;
    for e in fs::read_dir(&saves).into_iter().flatten().flatten() {
        let p = e.path();
        let dat = p.join("level.dat");
        if dat.is_file() {
            if let Ok(m) = dat.metadata().and_then(|m| m.modified()) {
                if latest.as_ref().is_none_or(|(t, _, _)| m > *t) {
                    latest = Some((m, p, e.file_name().to_string_lossy().into_owned()));
                }
            }
        }
    }
    let Some((_, world_dir, world_name)) = latest else { return Ok(()) };
    s.set(Phase::Preparing, format!("Backing up {world_name}"), 0.02);
    let backup_dir = root.join("backups").join(instance_id).join(&world_name);
    fs::create_dir_all(&backup_dir).map_err(|e| format!("Couldn't create backup folder: {e}"))?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dest = backup_dir.join(format!("auto-{stamp}.zip"));
    let part = dest.with_extension("part");
    let mut list = Vec::new();
    collect_world_files(&world_dir, &world_dir, &mut list);
    let res = (|| -> Result<(), String> {
        let mut z = zip::ZipWriter::new(std::io::BufWriter::new(fs::File::create(&part).map_err(|e| e.to_string())?));
        let o = zip::write::SimpleFileOptions::default().large_file(true);
        for f in &list {
            s.check()?;
            z.start_file(f.to_string_lossy().replace('\\', "/"), o).map_err(|e| e.to_string())?;
            let mut from = fs::File::open(world_dir.join(f)).map_err(|e| e.to_string())?;
            std::io::copy(&mut from, &mut z).map_err(|e| e.to_string())?;
        }
        let out = z.finish().map_err(|e| e.to_string())?.into_inner().map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&part, &dest).map_err(|e| e.to_string())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&part);
        return res;
    }
    if let Some(picture) = BACKUP_PICTURE.get() {
        picture(&world_dir, &dest);
    }
    crate::cloud::made(root, &dest);
    let mut autos: Vec<(SystemTime, PathBuf)> = fs::read_dir(&backup_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("auto-") && name.ends_with(".zip") {
                let m = e.metadata().ok()?.modified().ok()?;
                Some((m, e.path()))
            } else {
                None
            }
        })
        .collect();
    autos.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, old) in autos.into_iter().skip(3) {
        let _ = fs::remove_file(old.with_extension("png"));
        let _ = fs::remove_file(old);
    }
    Ok(())
}

struct Ready {
    java: PathBuf,
    args: Vec<String>,
    env: Vec<(String, String)>,
    /// Handed to the game on its standard input.
    stdin: Option<String>,
    /// Handed over in this file instead, for games that can't read it there.
    session_file: Option<PathBuf>,
    game_dir: PathBuf,
    log: PathBuf,
}

#[derive(Deserialize)]
pub(crate) struct Assets {
    objects: HashMap<String, Object>,
    #[serde(default, rename = "virtual")]
    is_virtual: bool,
    #[serde(default)]
    map_to_resources: bool,
}
#[derive(Deserialize)]
struct Object {
    hash: String,
    size: u64,
}

#[derive(Deserialize)]
struct JavaEntry {
    manifest: meta::Artifact,
}
#[derive(Deserialize)]
struct JavaFiles {
    files: BTreeMap<String, JavaFile>,
}
#[derive(Deserialize)]
struct JavaFile {
    #[serde(rename = "type")]
    kind: String,
    downloads: Option<HashMap<String, meta::Artifact>>,
}

pub(crate) fn java_files(root: &Path, component: &str) -> Result<(PathBuf, Vec<Job>), String> {
    check_id(component)?;
    let path = root.join("meta/java-all.json");
    let mut all: HashMap<String, HashMap<String, Vec<JavaEntry>>> = parse(&net::cached(JAVA_ALL, &path, None)?, &path)?;
    let entry = all
        .get_mut("windows-x64")
        .and_then(|p| p.remove(component))
        .and_then(|v| v.into_iter().next())
        .ok_or_else(|| format!("Mojang has no Java \"{component}\" for this PC."))?;
    let path = root.join(format!("meta/java/{component}.json"));
    let manifest = net::cached(&entry.manifest.url, &path, entry.manifest.sha1.as_deref())?;
    let dir = root.join("java").join(component);
    let mut jobs = Vec::new();
    for (name, file) in parse::<JavaFiles>(&manifest, &path)?.files {
        let Some(raw) = file.downloads.and_then(|mut d| d.remove("raw")).filter(|_| file.kind == "file") else { continue };
        jobs.push(Job { url: raw.url, path: dir.join(safe_rel(&name)?), sha1: raw.sha1, size: raw.size });
    }
    Ok((dir.join("bin/javaw.exe"), jobs))
}

pub(crate) fn read_assets(path: &Path) -> Result<Assets, String> {
    let bytes = fs::read(path).map_err(|e| format!("Couldn't read the list of game assets: {e}"))?;
    parse(&bytes, path)
}

/// Very old versions want assets under their real names.
/// With `verify`, copies are compared by checksum instead of by size only.
pub(crate) fn copy_named_assets(assets: &Assets, objects: &Path, to: &Path, verify: bool) -> Result<(), String> {
    for (name, o) in &assets.objects {
        let dest = to.join(safe_rel(name)?);
        if fs::metadata(&dest).is_ok_and(|m| m.len() == o.size) && (!verify || net::matches_sha1(&dest, &o.hash)) {
            continue;
        }
        let from = objects.join(o.hash.get(..2).unwrap_or_default()).join(&o.hash);
        dest.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::copy(from, &dest))
            .map_err(|e| format!("Couldn't copy the game asset {name}: {e}"))?;
    }
    Ok(())
}

pub(crate) fn extract_natives(jar: &Path, exclude: &[String], to: &Path, again: bool) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("Couldn't unpack {}: {e}. Delete that file and try again.", jar.display());
    let mut zip = zip::ZipArchive::new(fs::File::open(jar).map_err(|e| fail(&e))?).map_err(|e| fail(&e))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| fail(&e))?;
        // enclosed_name rejects paths that would escape the folder (zip-slip).
        let Some(rel) = entry.enclosed_name() else { continue };
        if entry.is_dir() || entry.name().is_ok_and(|n| exclude.iter().any(|x| n.starts_with(x.as_str()))) {
            continue;
        }
        let dest = to.join(rel);
        if !again && fs::metadata(&dest).is_ok_and(|m| m.len() == entry.size()) {
            continue;
        }
        dest.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::File::create(&dest))
            .and_then(|mut f| std::io::copy(&mut entry, &mut f))
            .map_err(|e| fail(&e))?;
    }
    Ok(())
}

pub(crate) fn windows_version() -> Vec<u32> {
    // GetVersionEx lies to programs without a manifest; this one doesn't.
    windows::core::link!("ntdll.dll" "system" fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32);
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    if unsafe { RtlGetVersion(&mut v) } != 0 {
        return vec![10, 0, 19045];
    }
    vec![v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber]
}

fn supports_quick_play(v: &Version) -> bool {
    v.arguments.as_ref().is_some_and(|a| a.game.iter().any(|g| g.to_string().contains("is_quick_play_multiplayer")))
}

/// A Java chosen by the player: javaw.exe, java.exe, or the folder they're in.
fn own_java(chosen: &str) -> Result<PathBuf, String> {
    let p = Path::new(chosen);
    let found = if p.is_file() {
        // javaw has no console window.
        let quiet = p.with_file_name("javaw.exe");
        Some(if quiet.is_file() { quiet } else { p.into() })
    } else {
        [p.join("javaw.exe"), p.join("bin/javaw.exe")].into_iter().find(|p| p.is_file())
    };
    found.ok_or_else(|| format!("There's no Java at {chosen}. Change or clear the Java path for this instance."))
}

/// The version a Java the player chose says it is, or 0.
fn java_major(java: &Path) -> u32 {
    let release = java.parent().and_then(Path::parent).map(|home| fs::read_to_string(home.join("release")).unwrap_or_default()).unwrap_or_default();
    let version = release.lines().find_map(|l| l.strip_prefix("JAVA_VERSION=\"")).unwrap_or_default();
    version.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
}

/// Distant Horizons, which the "Far view" mod pack brings, stutters with the usual garbage collector.
/// With that pack on, Java 21 or newer uses ZGC, unless the player chose a collector.
fn smooth_collector(args: &mut Vec<String>, own: &[String], major: u32, packs: &Path) {
    let collector = |a: &String| (a.starts_with("-XX:+Use") || a.starts_with("-XX:-Use")) && a.ends_with("GC");
    if major < 21 || own.iter().any(collector) {
        return;
    }
    let Ok(state) = fs::read(packs).map(|b| serde_json::from_slice::<serde_json::Value>(&b).unwrap_or_default()) else { return };
    let listed = |key: &str, what: &str| state[key].as_array().is_some_and(|a| a.iter().any(|v| v == what));
    // The pack is on, and its mod was not switched off alone.
    if listed("on", "far") && !listed("alone", "uCdwusMi") {
        // Two collectors at once stop Java, so Mojang's choice goes.
        args.retain(|a| !collector(a));
        args.push("-XX:+UseZGC".into());
    }
}

/// Splits extra Java arguments like a command line. Only options are allowed: anything
/// else would replace the game's starting point and could drop --demo.
fn java_options(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let (mut word, mut quoted, mut any) = (String::new(), false, false);
    for c in line.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if std::mem::take(&mut any) {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(word);
    }
    const TAKES_VALUE: [&str; 6] = ["--add-opens", "--add-exports", "--add-reads", "--add-modules", "--enable-native-access", "--patch-module"];
    let mut value = false;
    for w in &words {
        let banned = ["--", "-jar", "-m", "-cp", "-classpath"].contains(&w.as_str()) || w.starts_with("--module=") || w.starts_with("--class-path");
        if banned || !value && !w.starts_with('-') {
            return Err(format!("\"{w}\" can't be used in this instance's Java arguments. Only options starting with - are allowed."));
        }
        value = !value && TAKES_VALUE.contains(&w.as_str());
    }
    Ok(words)
}

/// Forge expects the game jar under its own version name.
pub(crate) fn named_jar(root: &Path, jar: &Path, id: &str) -> Result<PathBuf, String> {
    check_id(id)?;
    let named = meta::jar_path(root, id);
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    if size(&named) != size(jar) {
        let _ = named.parent().map_or(Ok(()), fs::create_dir_all);
        fs::copy(jar, &named).map_err(|e| format!("Couldn't copy the game file to {}: {e}", named.display()))?;
    }
    Ok(named)
}

/// The logging config: its Java argument and the file.
pub(crate) fn log_config(root: &Path, version: &Version) -> Result<Option<(String, Job)>, String> {
    let Some(config) = version.logging.as_ref().and_then(|l| l.client.as_ref()) else { return Ok(None) };
    let Some(id) = config.file.id.as_deref() else { return Ok(None) };
    check_id(id)?;
    let path = root.join("assets/log_configs").join(id);
    let job = Job { url: config.file.url.clone(), path, sha1: config.file.sha1.clone(), size: config.file.size };
    Ok(Some((config.argument.clone(), job)))
}

pub(crate) struct AssetList {
    pub id: String,
    /// The index file on disk.
    pub path: PathBuf,
    pub jobs: Vec<Job>,
    /// Very old versions also want the assets copied out under their real names.
    pub named: bool,
    /// Those copies go into the game folder.
    pub in_game: bool,
}

/// Fetches the asset index and lists every object in it.
pub(crate) fn asset_list(root: &Path, version: &Version, mc: &str) -> Result<AssetList, String> {
    let index = version.asset_index.as_ref().ok_or_else(|| format!("Minecraft {mc} has no asset list."))?;
    check_id(&index.id)?;
    let path = root.join("assets/indexes").join(format!("{}.json", index.id));
    net::cached(&index.url, &path, Some(&index.sha1))?;
    let objects = root.join("assets/objects");
    // Parsed only long enough to list the files.
    let assets = read_assets(&path)?;
    let mut jobs = Vec::with_capacity(assets.objects.len());
    for o in assets.objects.values() {
        let Some(prefix) = o.hash.get(..2).filter(|_| o.hash.bytes().all(|b| b.is_ascii_hexdigit())) else {
            return Err("The list of game assets is damaged.".into());
        };
        let url = format!("{ASSETS}/{prefix}/{}", o.hash);
        jobs.push(Job { url, path: objects.join(prefix).join(&o.hash), sha1: Some(o.hash.clone()), size: o.size });
    }
    let named = assets.is_virtual || assets.map_to_resources;
    Ok(AssetList { id: index.id.clone(), path, jobs, named, in_game: assets.map_to_resources })
}

fn find_horizon_exe(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("horizon.exe");
    if direct.is_file() {
        return Some(direct);
    }
    let client = dir.join("horizon-client.exe");
    if client.is_file() {
        return Some(client);
    }
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(found) = find_horizon_exe(&p) {
                return Some(found);
            }
        }
    }
    None
}

/// The newest build here that is this Minecraft.
fn latest_cached_horizon(base: &Path, mc: &str) -> Option<PathBuf> {
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && e.path().extension().is_none_or(|x| x != "part" && x != "old"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    dirs.into_iter().filter_map(|(_, d)| find_horizon_exe(&d)).find(|e| horizon::built_for(e).as_deref() == Some(mc))
}
fn cached_horizon(base: &Path, i: &Instance) -> Option<PathBuf> {
    match i.loader_version.as_deref().filter(|t| *t != horizon::NIGHTLY && check_id(t).is_ok()) {
        Some(tag) => find_horizon_exe(&base.join(tag)),
        None => latest_cached_horizon(base, &i.version),
    }
}

/// The mod and shader APIs this instance's Horizon takes, from its own mouth. Before the first download, today's, which the old ones take too.
pub fn horizon_apis(root: &Path, i: Option<&Instance>) -> [Vec<String>; 2] {
    let client = i.and_then(|i| cached_horizon(&root.join("horizon"), i)).filter(|e| !horizon::is_old(e)).map(|e| e.with_file_name("horizon-client.exe")).filter(|e| e.is_file());
    let said = client.and_then(|e| Command::new(e).arg("--launch-api").stdin(Stdio::null()).creation_flags(CREATE_NO_WINDOW).output().ok()).and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
    ["mod", "shader"].map(|kind| {
        let list: Vec<String> = said.iter().flat_map(|v| v["content"][kind]["api"].as_array()).flatten().filter_map(|a| a.as_str().map(String::from)).collect();
        if list.is_empty() { vec!["0.2".into()] } else { list }
    })
}
/// Removes builds of Horizon that a newer one has replaced: 300 MB each. The one before it stays as a spare,
/// and so does every build an instance has chosen.
fn tidy_horizon(base: &Path, runs: &Path) {
    let mut old: Vec<PathBuf> = fs::read_dir(base).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !runs.starts_with(p) && p.file_name().is_some_and(|n| n != "resources")).collect();
    // The chosen ones are named after their tag, the nightly ones after the time they were made.
    let tagged = |p: &PathBuf| p.extension().is_none_or(|x| x != "old" && x != "part") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(['v', 'n']));
    old.retain(|p| !tagged(p) || base.parent().is_some_and(|root| !horizon::chosen(root, p)));
    old.sort();
    let spare = old.iter().rposition(|p| !tagged(p) && p.extension().is_none() && find_horizon_exe(p).is_some());
    for (n, p) in old.iter().enumerate() {
        if Some(n) == spare || p.extension().is_some_and(|x| x == "part") {
            continue;
        }
        // A folder with a running game in it can't be renamed, so it is left whole.
        let gone = p.with_extension("old");
        if *p == gone || fs::rename(p, &gone).is_ok() {
            let _ = fs::remove_dir_all(gone);
        }
    }
}

/// The sign-in as Horizon reads it from standard input, so the token never touches the disk.
/// Builds before its launch API want it in a file: see `Ready::session_file`.
fn horizon_session(who: &Player) -> Option<String> {
    let Player::Account { name, uuid, token, .. } = who else { return None };
    Some(serde_json::json!({"name": name, "uuid": uuid, "access_token": token, "user_type": "msa"}).to_string())
}

fn prepare_horizon(s: &Shared, root: &Path, instance: &Instance, who: &Player, join: Option<&str>) -> Result<Ready, String> {
    check_id(&instance.id)?;
    // Horizon has no demo: without a session it plays the whole game. So only an owner's own account starts it.
    if !matches!(who, Player::Account { .. }) {
        return Err("Horizon needs a Microsoft account that owns Minecraft, and has no demo. Sign in and choose that account to play it.".into());
    }
    s.note("Checking Horizon client")?;
    let horizon_base = root.join("horizon");
    fs::create_dir_all(&horizon_base).map_err(|e| format!("Couldn't create Horizon folder: {e}"))?;

    #[derive(Deserialize)]
    struct GhAsset {
        name: String,
        browser_download_url: String,
        #[serde(default)]
        size: u64,
        /// "sha256:…", which GitHub works out itself.
        digest: Option<String>,
        #[serde(default)]
        updated_at: String,
    }
    #[derive(Deserialize)]
    struct GhRelease {
        #[serde(default)]
        assets: Vec<GhAsset>,
    }

    let have = cached_horizon(&horizon_base, instance);
    let tag = match instance.loader_version.clone() {
        Some(tag) => Ok(tag),
        None => horizon::builds(root).and_then(|all| {
            all.into_iter().find(|b| b.1 == instance.version).map(|b| b.0).ok_or_else(|| format!("Horizon has no build for Minecraft {}. Choose another version in Options.", instance.version))
        }),
    };
    // Only the nightly build changes, so any other is asked for once.
    let fixed = tag.as_ref().ok().filter(|t| *t != horizon::NIGHTLY).cloned();
    if let Some(t) = &fixed {
        check_id(t)?;
    }
    let here = fixed.as_ref().and_then(|t| find_horizon_exe(&horizon_base.join(t)));
    let asked = || {
        let body = net::text(&format!("https://api.github.com/repos/horizon-rust/horizon/releases/tags/{}", tag?))?;
        serde_json::from_str::<GhRelease>(&body).map_err(|e| e.to_string())
    };
    let exe = match here.map_or_else(|| asked().map(Err), |e| Ok(Ok(e))) {
        Ok(Ok(exe)) => exe,
        Ok(Err(rel)) => {
            let asset = rel
                .assets
                .into_iter()
                .find(|a| a.name.eq_ignore_ascii_case("horizon-windows-x64.zip"))
                .ok_or("Horizon release has no Windows x64 download.")?;
            let tag_key: String = asset
                .updated_at
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let tag_dir = horizon_base.join(fixed.unwrap_or(if tag_key.is_empty() { "nightly".into() } else { tag_key }));
            if let Some(found) = find_horizon_exe(&tag_dir) {
                found
            } else {
                // Without a checksum, or from anywhere else, it is not run.
                let sha256 = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).ok_or("GitHub gave no checksum for Horizon, so it wasn't installed. Try again later.")?;
                if !asset.browser_download_url.starts_with("https://github.com/horizon-rust/horizon/releases/download/") {
                    return Err("Horizon's download address isn't its own, so it wasn't installed.".into());
                }
                // Unpacked beside its place and moved in whole, so an interrupted launch leaves no half game.
                let part_dir = tag_dir.with_extension("part");
                let _ = fs::remove_dir_all(&part_dir);
                let zip_path = part_dir.join("horizon-windows-x64.zip");
                let job = net::Job { url: asset.browser_download_url, path: zip_path.clone(), sha1: None, size: asset.size };
                let got = AtomicU64::new(0);
                net::download_all(&[job], &s.cancel, &|add| {
                    let add = add.max(0) as u64;
                    let cur = got.fetch_add(add, Relaxed) + add;
                    let frac = if asset.size > 0 { (cur as f32 / asset.size as f32) * 0.85 } else { 0.4 };
                    s.set(Phase::Installing, format!("Downloading Horizon (Rust Minecraft){}", net::amount(cur, asset.size)), frac);
                })?;
                s.set(Phase::Installing, "Checking the Horizon download", 0.86);
                if !net::sha256_of(&zip_path).is_some_and(|h| h.eq_ignore_ascii_case(sha256)) {
                    let _ = fs::remove_dir_all(&part_dir);
                    return Err("Horizon didn't match its checksum, so it was thrown away. Try again later.".into());
                }
                s.set(Phase::Installing, "Extracting Horizon", 0.88);
                let mut z = zip::ZipArchive::new(fs::File::open(&zip_path).map_err(|e| format!("Couldn't open Horizon zip: {e}"))?)
                    .map_err(|e| format!("Couldn't read Horizon zip: {e}"))?;
                for idx in 0..z.len() {
                    s.check()?;
                    let mut entry = z.by_index(idx).map_err(|e| format!("Couldn't read Horizon archive: {e}"))?;
                    let Some(rel_path) = entry.enclosed_name() else { continue };
                    let dest = part_dir.join(rel_path);
                    if entry.is_dir() {
                        fs::create_dir_all(&dest).map_err(|e| format!("Couldn't create folder: {e}"))?;
                    } else {
                        if let Some(p) = dest.parent() {
                            fs::create_dir_all(p).map_err(|e| format!("Couldn't create folder: {e}"))?;
                        }
                        std::io::copy(&mut entry, &mut fs::File::create(&dest).map_err(|e| format!("Couldn't extract Horizon: {e}"))?)
                            .map_err(|e| format!("Couldn't extract Horizon: {e}"))?;
                    }
                }
                drop(z);
                let _ = fs::remove_file(&zip_path);
                // Whatever is there has no game in it: an unpacking that was cut short.
                let _ = fs::remove_dir_all(&tag_dir);
                fs::rename(&part_dir, &tag_dir).map_err(|e| format!("Couldn't put Horizon in place: {e}"))?;
                find_horizon_exe(&tag_dir).ok_or("Horizon archive did not contain horizon.exe.")?
            }
        }
        Err(err) => have.ok_or_else(|| format!("Couldn't download Horizon: {err}"))?,
    };
    let old = horizon::is_old(&exe);

    let game_dir = store::game_dir(root, &instance.id);
    fs::create_dir_all(&game_dir).map_err(|e| format!("Couldn't create instance folder: {e}"))?;
    let place = game_dir.to_string_lossy().into_owned();
    // The old ones play in the folder they are started in.
    let mut args = if old { vec![] } else { vec!["--game-dir".into(), place.clone(), "--home".into(), place] };

    if let Some(horizon_dir) = exe.parent() {
        let prepare_exe = horizon_dir.join("horizon-prepare.exe");
        if old {
            let made = horizon::prepare_old(s, root, horizon_dir, &prepare_exe)?;
            args.extend(["--resources".into(), made.to_string_lossy().into_owned()]);
        } else if prepare_exe.is_file() {
            let api_out = Command::new(&prepare_exe)
                .arg("--launch-api")
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok());
            let pinned_mc = api_out
                .as_ref()
                .and_then(|v| v["minecraft"].as_str())
                .filter(|m| !m.is_empty())
                .unwrap_or(instance.version.as_str())
                .to_string();
            let resources_dir = horizon_base.join("resources").join(&pinned_mc);
            let checked = Command::new(&prepare_exe)
                .args(["--check", "--root"])
                .arg(horizon_dir)
                .arg("--output")
                .arg(&resources_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .is_ok_and(|st| st.success());
            if !checked {
                s.set(Phase::Installing, format!("Preparing Minecraft {pinned_mc} for Horizon"), 0.10);
                let (version, _) = meta::resolve(root, &pinned_mc, crate::store::Loader::Vanilla, None, &s.cancel)?;
                let version_json = root.join("meta/versions").join(format!("{pinned_mc}.json"));
                let client = version.client_job(root, &pinned_mc)?;
                let client_jar = client.path.clone();
                let mut all_jobs = vec![client];
                let server_jar_path = root.join("versions").join(&pinned_mc).join("server.jar");
                let mut has_server_jar = server_jar_path.is_file();
                if !has_server_jar && let Some(job) = fs::read(&version_json).ok().and_then(|raw| horizon::server_job(root, &pinned_mc, &raw)) {
                    all_jobs.push(job);
                    has_server_jar = true;
                }
                all_jobs.extend(version.libraries(root, &Env { features: vec![], os_version: windows_version() })?.jobs);
                let component = version.java_version.as_ref().map_or("jre-legacy", |j| j.component.as_str());
                let (mojang_java, java_jobs) = java_files(root, component)?;
                all_jobs.extend(java_jobs);
                all_jobs.extend(asset_list(root, &version, &pinned_mc)?.jobs);
                let missing = net::missing(all_jobs);
                let total: u64 = missing.iter().map(|j| j.size).sum();
                if !missing.is_empty() {
                    let got = AtomicU64::new(0);
                    net::download_all(&missing, &s.cancel, &|add| {
                        let cur = got.fetch_add(add.max(0) as u64, Relaxed) + add.max(0) as u64;
                        let frac = if total > 0 { 0.15 + 0.45 * (cur as f32 / total as f32).min(1.0) } else { 0.35 };
                        s.set(Phase::Installing, format!("Downloading Minecraft {pinned_mc} for Horizon{}", net::amount(cur, total)), frac);
                    })?;
                }
                let java_home = mojang_java.parent().and_then(|p| p.parent()).unwrap_or(root);
                fs::create_dir_all(&resources_dir).map_err(|e| format!("Couldn't create Horizon resources folder: {e}"))?;
                let mut cmd = Command::new(&prepare_exe);
                cmd.args(["--prepare", "--complete", "--root"])
                    .arg(horizon_dir)
                    .arg("--output")
                    .arg(&resources_dir)
                    .arg("--version-json")
                    .arg(&version_json)
                    .arg("--client-jar")
                    .arg(&client_jar);
                if has_server_jar && server_jar_path.is_file() {
                    cmd.arg("--server-jar").arg(&server_jar_path);
                }
                cmd.arg("--libraries-dir")
                    .arg(root.join("libraries"))
                    .arg("--assets-dir")
                    .arg(root.join("assets"))
                    .arg("--java-home")
                    .arg(java_home)
                    .args(["--progress", "json"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .creation_flags(CREATE_NO_WINDOW);
                let mut child = cmd.spawn().map_err(|e| format!("Couldn't start horizon-prepare: {e}"))?;
                let mut last_err = String::new();
                if let Some(stdout) = child.stdout.take() {
                    let mut reader = BufReader::new(stdout);
                    let mut line = String::new();
                    while reader.read_line(&mut line).unwrap_or(0) > 0 {
                        if s.cancel.load(Relaxed) {
                            let _ = child.kill();
                            return Err(net::CANCELLED.into());
                        }
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line.trim()) {
                            if let Some(err) = v["error"].as_str() {
                                last_err = err.to_string();
                            } else {
                                let msg = v["message"].as_str().unwrap_or("Preparing Horizon resources");
                                let frac = v["fraction"].as_f64().unwrap_or(0.0) as f32;
                                s.set(Phase::Installing, msg, 0.60 + 0.35 * frac.clamp(0.0, 1.0));
                            }
                        }
                        line.clear();
                    }
                }
                let out = child.wait_with_output().map_err(|e| format!("horizon-prepare failed: {e}"))?;
                if !out.status.success() {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    let detail = if !last_err.is_empty() { last_err } else { stderr.trim().to_string() };
                    return Err(if detail.is_empty() { "Horizon resource preparation failed.".into() } else { format!("Horizon resource preparation failed: {detail}") });
                }
            }
            args.push("--resources".into());
            args.push(resources_dir.to_string_lossy().into_owned());
        }
    }

    if instance.fullscreen && !old {
        args.push("--fullscreen".into());
    } else if let Some([w, h]) = instance.window {
        args.push("--width".into());
        args.push(w.to_string());
        args.push("--height".into());
        args.push(h.to_string());
    }
    let session = horizon_session(who);
    // The old ones only read the sign-in from a file, which they delete at once. Overgrove makes sure of it.
    let session_file = old.then(|| horizon_base.join(format!("session-{}-{}.json", std::process::id(), instance.id)));
    if let Some(f) = &session_file {
        args.extend(["--session-file".into(), f.to_string_lossy().into_owned()]);
    } else if session.is_some() {
        args.push("--session-stdin".into());
    }
    if let Some(j) = join.map(str::trim).filter(|j| !j.is_empty()) {
        if let Some(world) = j.strip_prefix("world:").map(str::trim).filter(|w| !w.is_empty()) {
            args.push(if old { "--world" } else { "--quickPlaySingleplayer" }.into());
            args.push(world.into());
        } else if j.starts_with("realm:") {
            return Err("Horizon can't join Realms. Choose another instance for it.".into());
        } else {
            args.push(if old { "--server" } else { "--quickPlayMultiplayer" }.into());
            args.push(j.into());
        }
    }
    Ok(Ready {
        java: exe,
        session_file,
        args,
        env: vec![("HORIZON_HOME".into(), game_dir.to_string_lossy().into_owned())],
        stdin: session,
        game_dir,
        log: store::log_path(root, &instance.id),
    })
}

/// Downloads whatever is missing and builds the command line.
fn prepare(s: &Shared, root: &Path, instance: &Instance, memory_mb: u32, who: &Player, join: Option<&str>) -> Result<Ready, String> {
    s.note("Checking game files")?;
    let mc = instance.version.as_str();
    check_id(&instance.id)?;
    let join = join.map(str::trim).filter(|j| !j.is_empty());
    let world_join = join.and_then(|j| j.strip_prefix("world:")).map(str::trim).filter(|w| !w.is_empty());
    let realm_join = join.and_then(|j| j.strip_prefix("realm:")).filter(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()));
    let server_join = if world_join.is_some() || realm_join.is_some() { None } else { join };
    let address = server_join.map(|j| parse_address(j).ok_or_else(|| format!("\"{j}\" isn't a server address."))).transpose()?;
    let demo = matches!(who, Player::Demo);
    let (version, install) = meta::resolve(root, mc, instance.loader, instance.loader_version.as_deref(), &s.cancel)?;
    let install_done = install.as_ref().is_none_or(|i| i.done(root));
    // Downloads fill less of the bar when an installer still has work to do.
    let files = if install_done { 0.9 } else { 0.7 };
    // Versions from before mid-2013 can ignore --demo and start the full game.
    if demo && version.release_time.as_str() < "2013-06" {
        return Err(format!("Minecraft {mc} is too old for the demo. Pick 1.6.1 or newer, or sign in."));
    }
    let mut features = Vec::new();
    if demo {
        features.push("is_demo_user");
    }
    if server_join.is_some() && supports_quick_play(&version) {
        features.push("is_quick_play_multiplayer");
    }
    let env = Env { features, os_version: windows_version() };

    let libs = version.libraries(root, &env)?;
    let client = version.client_job(root, mc)?;
    let jar = client.path.clone();
    let mut game = vec![client];
    game.extend(libs.jobs);
    if let Some(install) = &install {
        game.extend(Version { libraries: install.libraries.clone(), ..Default::default() }.libraries(root, &env)?.jobs);
    }

    let log_config = log_config(root, &version)?.map(|(argument, job)| {
        let path = job.path.clone();
        game.push(job);
        (argument, path)
    });

    s.note("Checking Java")?;
    let custom = instance.java.as_deref().map(str::trim).filter(|j| !j.is_empty()).map(own_java).transpose()?;
    let component = version.java_version.as_ref().map_or("jre-legacy", |j| j.component.as_str());
    // Mojang's Java is still needed to run an installer.
    let (mojang_java, java_jobs) = if custom.is_none() || !install_done { java_files(root, component)? } else { Default::default() };

    s.note("Checking sounds and textures")?;
    let mut index = asset_list(root, &version, mc)?;
    let objects = root.join("assets/objects");

    // Game, libraries, Java and assets don't depend on each other, so they all come at once.
    let mut all = game;
    all.extend(java_jobs);
    all.append(&mut index.jobs);
    let missing = net::missing(all);
    let total: u64 = missing.iter().map(|j| j.size).sum();
    if !missing.is_empty() {
        s.check()?;
        let done = AtomicU64::new(0);
        let report = |n: i64| {
            let all = done.fetch_add(n as u64, Relaxed).wrapping_add(n as u64);
            // Some libraries don't say their size, so the sum can run over.
            let text = format!("Downloading Minecraft{}", net::amount(all, total));
            s.set(Phase::Installing, text, files * (all as f32 / total.max(1) as f32).min(1.0));
        };
        report(0);
        net::download_all(&missing, &s.cancel, &report)?;
    }

    if let Some(install) = install.as_ref().filter(|_| !install_done) {
        let label = instance.loader.label();
        install.run(root, &mojang_java.with_file_name("java.exe"), &s.cancel, &|i, n| {
            let text = format!("Setting up {label}, step {} of {n}", i + 1);
            s.set(Phase::Installing, text, files + (0.9 - files) * (i as f32 / n.max(1) as f32));
        })?;
    }
    s.check()?;
    s.set(Phase::Preparing, "Setting up the game folder", 0.9);
    let game_dir = store::game_dir(root, &instance.id);
    let natives = root.join("natives").join(mc);
    for dir in [&game_dir, &natives] {
        fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    }
    for (native, exclude) in &libs.natives {
        extract_natives(native, exclude, &natives, false)?;
    }
    let mut game_assets = root.join("assets");
    if index.named {
        let assets = read_assets(&index.path)?;
        game_assets = if assets.map_to_resources { game_dir.join("resources") } else { root.join("assets/virtual").join(&index.id) };
        copy_named_assets(&assets, &objects, &game_assets, false)?;
    }

    let mut classpath = libs.classpath;
    classpath.push(if install.is_some() { named_jar(root, &jar, &version.id)? } else { jar });
    let classpath = classpath.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join(";");

    let (name, uuid, token, xuid) = match who {
        Player::Demo => ("Player", "00000000000000000000000000000000", "0", "0"),
        Player::Account { name, uuid, token, xuid, .. } => (name.as_str(), uuid.as_str(), token.as_str(), xuid.as_str()),
        Player::Offline { name, uuid, .. } => (name.as_str(), uuid.as_str(), "0", "0"),
    };
    let path = |p: &Path| p.to_string_lossy().into_owned();
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", name.into()),
        ("auth_uuid", uuid.into()),
        ("auth_access_token", token.into()),
        ("auth_session", format!("token:{token}:{uuid}")),
        ("auth_xuid", xuid.into()),
        ("clientid", "0".into()),
        ("user_type", "msa".into()),
        ("user_properties", "{}".into()),
        ("version_name", version.id.clone()),
        ("version_type", version.kind.clone().unwrap_or_else(|| "release".into())),
        ("game_directory", path(&game_dir)),
        ("assets_root", path(&root.join("assets"))),
        ("game_assets", path(&game_assets)),
        ("assets_index_name", index.id),
        ("natives_directory", path(&natives)),
        ("library_directory", path(&root.join("libraries"))),
        ("classpath", classpath),
        ("classpath_separator", ";".into()),
        ("launcher_name", "Overgrove".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
        ("quickPlayMultiplayer", server_join.unwrap_or_default().into()),
    ]);
    let fill = |list: Vec<String>| list.iter().map(|a| substitute(a, &vars)).collect::<Vec<_>>();

    let empty = meta::Arguments::default();
    let modern = version.arguments.as_ref().unwrap_or(&empty);
    // Mojang's tuning flags only suit Mojang's Java.
    let mut args = if custom.is_none() { arguments(&modern.user_jvm, &env) } else { Vec::new() };
    args.push(format!("-Xmx{}M", instance.memory_mb.unwrap_or(memory_mb).max(512)));
    if modern.jvm.is_empty() {
        args.extend(fill(vec!["-Djava.library.path=${natives_directory}".into(), "-cp".into(), "${classpath}".into()]));
    } else {
        args.extend(fill(arguments(&modern.jvm, &env)));
    }
    if let Some((argument, file)) = log_config {
        args.push(argument.replace("${path}", &path(&file)));
    }
    let own = java_options(&instance.jvm_args)?;
    let major = match &custom {
        Some(java) => java_major(java),
        None => version.java_version.as_ref().map_or(0, |j| j.major),
    };
    smooth_collector(&mut args, &own, major, &root.join("instances").join(&instance.id).join("packs.json"));
    // After ours, so the player's choices win.
    args.extend(own);
    args.push(version.main_class.clone().ok_or("This version has no starting point.")?);
    let mut game_args = match &version.minecraft_arguments {
        Some(old) => old.split_whitespace().map(String::from).collect(),
        None => arguments(&modern.game, &env),
    };
    if demo && !game_args.iter().any(|a| a == "--demo") {
        game_args.push("--demo".into());
    }
    args.extend(fill(game_args));
    if let Some([width, height]) = instance.window {
        args.extend(["--width".into(), width.to_string(), "--height".into(), height.to_string()]);
    }
    if instance.fullscreen {
        args.push("--fullscreen".into());
    }
    if let Some(world) = world_join.filter(|_| supports_quick_play(&version)) {
        args.extend(["--quickPlaySingleplayer".into(), world.into()]);
    }
    if let Some(realm) = realm_join.filter(|_| supports_quick_play(&version)) {
        args.extend(["--quickPlayRealms".into(), realm.into()]);
    }
    // Added after filling, so nothing typed as an address is ever treated as a placeholder.
    if let Some((host, port)) = address.filter(|_| !env.features.contains(&"is_quick_play_multiplayer")) {
        args.extend(["--server".into(), host.into(), "--port".into(), port.unwrap_or(25565).to_string()]);
    }

    Ok(Ready { java: custom.unwrap_or(mojang_java), args, env: Vec::new(), stdin: None, session_file: None, game_dir, log: store::log_path(root, &instance.id) })
}

/// The visible top-level window belonging to a process.
pub(crate) fn game_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn check(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(data.0 as *mut Search);
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            let mut r = RECT::default();
            if pid == search.pid && IsWindowVisible(window).as_bool() && GetWindowRect(window, &mut r).is_ok() && r.right > r.left && r.bottom > r.top {
                search.found = Some(window);
                return false.into();
            }
            true.into()
        }
    }
    let mut search = Search { pid, found: None };
    // Returns an error when the callback stops early, which is the success case.
    let _ = unsafe { EnumWindows(Some(check), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

/// The start of the log, where the startup messages are.
fn log_head(path: &Path) -> String {
    let mut head = Vec::new();
    if let Ok(f) = fs::File::open(path) {
        let _ = f.take(64 * 1024).read_to_end(&mut head);
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// Something useful from the end of the log.
fn failure_reason(log: &str, code: Option<i32>) -> String {
    let hint = if log.contains("OutOfMemoryError") {
        Some("It ran out of memory. Give it more memory in Settings.")
    } else if log.contains("Pixel format not accelerated") || log.contains("GLFW error 65542") || log.contains("does not appear to support OpenGL") {
        Some("The graphics driver couldn't start the game. Update your graphics driver.")
    } else if log.contains("Could not reserve enough space") {
        Some("Java couldn't get that much memory. Lower the memory in Settings.")
    } else if log.contains("Incompatible mods found") || log.contains("ModResolutionException") {
        Some("Some mods don't work together or with this version. Remove the newest mod and try again.")
    } else {
        None
    };
    let code = code.map_or_else(|| "unknown".into(), |c| c.to_string());
    // A crash report says what the game was doing.
    let crash = log.split_once("---- Minecraft Crash Report ----").and_then(|(_, report)| {
        let (_, what) = report.split_once("Description: ")?;
        let mut lines = what.lines().map(str::trim).filter(|l| !l.is_empty());
        Some(format!("{}: {}", lines.next()?, lines.next().unwrap_or_default()).chars().take(200).collect())
    });
    let detail = hint.map(String::from).or(crash).or_else(|| {
        log.lines()
            .rev()
            .map(|l| {
                // The game logs XML; keep only what's inside the message tags.
                let tags = ["<![CDATA[", "]]>", "<log4j:Message>", "</log4j:Message>", "<log4j:Throwable>", "</log4j:Throwable>"];
                tags.iter().fold(l.to_string(), |l, t| l.replace(t, "")).trim().to_string()
            })
            .find(|l| !l.starts_with("at ") && !l.starts_with('<') && ["Exception", "Error", "FATAL"].iter().any(|k| l.contains(k)))
            .map(|l| l.chars().take(200).collect())
    });
    match detail {
        Some(d) => format!("Minecraft stopped unexpectedly (code {code}). {d}"),
        None => format!("Minecraft stopped unexpectedly (code {code}). The game's log may say why."),
    }
}

fn tail(path: &Path) -> String {
    let mut out = Vec::new();
    if let Ok(mut f) = fs::File::open(path) {
        let len = f.metadata().map_or(0, |m| m.len());
        let _ = f.seek(std::io::SeekFrom::Start(len.saturating_sub(32 * 1024)));
        let _ = f.read_to_end(&mut out);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Copies the game's output to the log. Old versions print the session token, so it never reaches the disk.
fn copy_log(from: impl Read, mut to: impl Write, secret: Option<&str>) {
    let mut from = BufReader::new(from);
    let mut line = Vec::new();
    while from.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        if let Some(secret) = secret {
            let text = String::from_utf8_lossy(&line);
            if text.contains(secret) {
                line = text.replace(secret, "<hidden>").into_bytes();
            }
        }
        // Keep reading even if the disk is full, or the game would stall.
        let _ = to.write_all(&line);
        line.clear();
    }
}

/// Asks the window to close, then kills the game if it hasn't after ~10 s.
fn close(child: &mut Child) {
    if let Some(window) = game_window(child.id()) {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        for _ in 0..100 {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn play(s: &Shared, ready: Ready, who: &Player) -> Result<(), String> {
    let log_fail = |e| format!("Couldn't write the game log {}: {e}. Is the game already running?", ready.log.display());
    // Checked first, so a cancelled launch can't wipe the log of the next one.
    s.check()?;
    let out = fs::File::create(&ready.log).map_err(log_fail)?;
    let (output, input) = std::io::pipe().map_err(log_fail)?;
    /// Gone whichever way this ends.
    struct Gone(Option<PathBuf>);
    impl Drop for Gone {
        fn drop(&mut self) {
            if let Some(f) = self.0.take() {
                let _ = fs::remove_file(f);
            }
        }
    }
    let session = Gone(ready.session_file.clone());
    if let (Some(f), Some(text)) = (&session.0, &ready.stdin) {
        fs::write(f, text).map_err(|e| format!("Couldn't hand Horizon the sign-in: {e}"))?;
    }
    let mut session = Some(session);
    let mut child = Command::new(&ready.java)
        .args(&ready.args)
        .envs(ready.env)
        .current_dir(&ready.game_dir)
        .stdin(if ready.stdin.is_some() && ready.session_file.is_none() { Stdio::piped() } else { Stdio::null() })
        .stdout(input.try_clone().map_err(log_fail)?)
        .stderr(input)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Couldn't start the game: {e}. Check that antivirus isn't blocking it."))?;
    s.pid.store(child.id(), Relaxed);
    if let (Some(text), Some(mut to)) = (&ready.stdin, child.stdin.take()) {
        // Should the game be gone already, its exit code says so below.
        let _ = std::io::Write::write_all(&mut to, text.as_bytes());
    }
    s.set(Phase::Starting, "Starting Minecraft", 0.9);
    let secret = match who {
        Player::Account { token, .. } => Some(token.clone()),
        Player::Demo | Player::Offline { .. } => None,
    };
    let (copying, copied) = mpsc::channel::<()>();
    // If the thread can't start the pipe just closes; the game runs on, unlogged.
    let _ = thread::Builder::new().name("overgrove-log".into()).spawn(move || {
        copy_log(output, out, secret.as_deref());
        drop(copying);
    });

    let mut playing = false;
    let status = loop {
        if s.cancel.load(Relaxed) {
            s.set(if playing { Phase::Playing } else { Phase::Starting }, "Closing Minecraft", 0.0);
            close(&mut child);
            break child.wait();
        }
        if !playing {
            if game_window(child.id()).is_some() {
                playing = true;
                session = None;
                *lock(&s.playing_since) = Some(Instant::now());
                s.set(Phase::Playing, "Playing", 1.0);
                if let Some(base) = ready.java.ancestors().find(|p| p.file_name().is_some_and(|n| n == "horizon")) {
                    tidy_horizon(base, &ready.java);
                }
            } else {
                // Real milestones from the game's own output.
                let log = log_head(&ready.log);
                let (text, at) = if log.contains("Backend library") || log.contains("LWJGL Version") {
                    ("Opening the game window", 0.97)
                } else if log.contains("Setting user") {
                    ("Loading the game", 0.95)
                } else if !log.is_empty() {
                    ("Starting Java", 0.92)
                } else {
                    ("Starting Minecraft", 0.9)
                };
                s.set(Phase::Starting, text, at);
            }
        }
        match child.try_wait() {
            Ok(None) => thread::sleep(Duration::from_millis(if playing { 500 } else { 100 })),
            Ok(Some(status)) => break Ok(status),
            Err(e) => break Err(e),
        }
    };
    {
        let mut since = lock(&s.playing_since);
        s.played.store(since.take().map_or(0, |t| t.elapsed().as_secs()), Relaxed);
    }
    s.pid.store(0, Relaxed);
    drop(session);
    // Let the last lines reach the log. Not forever: something the game started may hold the pipe.
    let _ = copied.recv_timeout(Duration::from_secs(2));
    let status = status.map_err(|e| format!("Lost track of the game: {e}"))?;
    if status.success() || s.cancel.load(Relaxed) {
        Ok(())
    } else {
        Err(failure_reason(&tail(&ready.log), status.code()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_view_gets_zgc() {
        let dir = std::env::temp_dir().join(format!("overgrove-gc-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let packs = dir.join("packs.json");
        fs::write(&packs, r#"{"on":["far"]}"#).unwrap();
        let run = |own: &[&str], major| {
            let mut args = vec!["-XX:+UseG1GC".to_string()];
            smooth_collector(&mut args, &own.iter().map(|s| s.to_string()).collect::<Vec<_>>(), major, &packs);
            args
        };
        assert_eq!(run(&[], 21), ["-XX:+UseZGC"]);
        assert_eq!(run(&[], 17), ["-XX:+UseG1GC"]);
        assert_eq!(run(&["-XX:+UseShenandoahGC"], 25), ["-XX:+UseG1GC"]);
        fs::write(&packs, r#"{"on":["fps"]}"#).unwrap();
        assert_eq!(run(&[], 21), ["-XX:+UseG1GC"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_further_along_keeps_its_line() {
        let all = Steps::default();
        for t in ["Getting ready", "Downloading Java, 1 of 40 MB", "Downloading Java, 40 of 40 MB", "Downloading sounds, 1 of 2 MB", "Cancelled"] {
            step(&all, t);
        }
        assert_eq!(*lock(&all), ["Getting ready", "Downloading Java, 40 of 40 MB", "Downloading sounds, 1 of 2 MB", "Cancelled"]);
    }
    #[test]
    fn extra_java_arguments() {
        let ok = java_options(r#" -Xss1M  "-Dname=a b" -Dx="c d" --add-opens java.base/java.lang=ALL-UNNAMED "#).unwrap();
        assert_eq!(ok, ["-Xss1M", "-Dname=a b", "-Dx=c d", "--add-opens", "java.base/java.lang=ALL-UNNAMED"]);
        assert!(java_options("").unwrap().is_empty());
        for bad in ["Main", "-Xss1M --", "-jar x.jar", "--add-opens a b"] {
            assert!(java_options(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reasons() {
        let log = "<log4j:Message><![CDATA[java.lang.IllegalStateException: boom]]></log4j:Message>\n\tat a.b(C.java)\n";
        assert!(failure_reason(log, Some(1)).contains("IllegalStateException: boom"));
        assert!(failure_reason("java.lang.OutOfMemoryError", Some(1)).contains("memory"));
        assert!(failure_reason("", None).contains("unknown"));
    }

    #[test]
    fn old_horizons_go_but_one() {
        let base = std::env::temp_dir().join(format!("overgrove-old-{}", std::process::id())).join("horizon");
        for d in ["2026-01", "2026-02", "2026-03", "2026-04", "2025-12.old"] {
            fs::create_dir_all(base.join(d).join("x")).unwrap();
            fs::write(base.join(d).join("x/horizon-client.exe"), "").unwrap();
        }
        fs::create_dir_all(base.join("resources/26.4.1")).unwrap();
        fs::create_dir_all(base.join("2026-05.part")).unwrap();
        // One an instance has chosen, and one no instance wants any more.
        for d in ["v0.2.97", "v0.2.60"] {
            fs::create_dir_all(base.join(d)).unwrap();
            fs::write(base.join(d).join("horizon-client.exe"), "").unwrap();
        }
        let mine = base.with_file_name("instances").join("h");
        fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("instance.json"), r#"{"id":"h","name":"h","version":"26.3","loader":"Horizon","loader_version":"v0.2.97"}"#).unwrap();
        // 01 is still open in another window.
        let open = fs::File::open(base.join("2026-01/x/horizon-client.exe")).unwrap();
        tidy_horizon(&base, &base.join("2026-04/x/horizon-client.exe"));
        let left = || { let mut l: Vec<_> = fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); l.sort(); l };
        assert_eq!(left(), ["2026-01", "2026-03", "2026-04", "2026-05.part", "resources", "v0.2.97"]);
        assert!(base.join("2026-01/x/horizon-client.exe").exists());
        drop(open);
        fs::remove_dir_all(base.parent().unwrap()).unwrap();
    }

    #[test]
    fn horizon_needs_an_owner() {
        let who = Player::Account { name: "Alex".into(), uuid: "u".into(), token: "t".into(), xuid: "x".into(), proof: Proof(()) };
        let v: serde_json::Value = serde_json::from_str(&horizon_session(&who).unwrap()).unwrap();
        assert_eq!((v["name"].as_str(), v["uuid"].as_str(), v["access_token"].as_str()), (Some("Alex"), Some("u"), Some("t")));
        // Refused before anything is downloaded.
        let dir = std::env::temp_dir().join(format!("overgrove-horizon-{}", std::process::id()));
        let i: Instance = serde_json::from_value(serde_json::json!({"id":"h","name":"h","version":"26.4.1","loader":"Horizon"})).unwrap();
        for offline in [false, true] {
            let who = move |_: &dyn Fn(&str)| Ok(if offline { Player::Offline { name: "Alex".into(), uuid: "u".into(), proof: Proof(()) } } else { Player::Demo });
            let l = Launch::start(dir.clone(), i.clone(), 2048, who, None, None);
            while !matches!(l.status().phase, Phase::Failed(_)) {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(matches!(l.status().phase, Phase::Failed(e) if e.contains("no demo")) && !dir.join("horizon").exists());
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn token_never_reaches_the_log() {
        let mut log = Vec::new();
        copy_log(&b"a\nSession ID is token:SECRET123456:abc\nb"[..], &mut log, Some("SECRET123456"));
        assert_eq!(log, b"a\nSession ID is token:<hidden>:abc\nb");
        let who = Player::Account { name: "n".into(), uuid: "u".into(), token: "SECRET123456".into(), xuid: "x".into(), proof: Proof(()) };
        assert!(!format!("{who:?}").contains("SECRET"));
    }
}
