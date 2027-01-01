//! Hosting for friends: Mojang's own server for an instance, in the instance's folder, never in the player's game.

use crate::{
    loaders, meta,
    net::{self, CANCELLED, Job},
    store::{Instance, Loader, check_id, game_dir},
};
use crate::sys;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream, UdpSocket},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use windows::Win32::{Foundation::{CloseHandle, HANDLE}, System::JobObjects::*};

pub const EULA_LINK: &str = "https://aka.ms/MinecraftEULA";
/// Saving a big world takes a while; only a server that has said nothing for this long is ended.
const STOP_WAIT: Duration = Duration::from_secs(90);
/// Minecraft saves every five minutes. This is what a power cut can cost instead.
const SAVE_EVERY: Duration = Duration::from_secs(120);
const LINES: usize = 400;

pub fn server_dir(root: &Path, id: &str) -> PathBuf {
    root.join("instances").join(id).join("server")
}

pub fn eula_accepted(root: &Path, id: &str) -> bool {
    fs::read_to_string(server_dir(root, id).join("eula.txt")).is_ok_and(|t| t.lines().any(|l| l.trim() == "eula=true"))
}

/// Only ever called from the player's own click on "I accept", with the licence's link beside it.
pub fn accept_eula(root: &Path, id: &str) -> Result<(), String> {
    check_id(id)?;
    let dir = server_dir(root, id);
    write(&dir.join("eula.txt"), format!("# Accepted in Overgrove by the player: {EULA_LINK}\neula=true\n").as_bytes())
}

/// This PC's address on the home network. Nothing is sent: Windows only says which of its addresses it would use.
pub fn lan_address() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then(|| ip.to_string())
}

fn disk(path: &Path, e: std::io::Error) -> String {
    format!("Couldn't write {}: {e}. Check that the disk isn't full.", path.display())
}

/// Under another name first, so a half-written file never stands in for a whole one.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(|e| disk(d, e))?;
    }
    let part = path.with_extension("part");
    fs::write(&part, bytes).and_then(|()| fs::rename(&part, path)).map_err(|e| disk(path, e))
}

/* ---------- getting a server ready ---------- */
#[derive(Clone, PartialEq, Debug)]
pub enum WorldChoice {
    /// The server's own, or a new one the first time.
    Keep,
    New,
    /// A copy of this folder in the instance's saves.
    Copy(String),
}

pub struct Ask {
    pub memory_mb: u32,
    pub world: WorldChoice,
    /// Jar names in mods/ that Modrinth says servers can't use.
    pub client_only: HashSet<String>,
}

pub struct Plan {
    program: PathBuf,
    args: Vec<String>,
    dir: PathBuf,
    pub port: u16,
    /// Mods that stayed behind because only the game on screen can use them.
    pub left_out: Vec<String>,
}

/// Downloads what is missing and lays out the server's folder. Starts nothing but a mod loader's own installer.
pub fn prepare(root: &Path, i: &Instance, ask: &Ask, tick: &(dyn Fn(&str, f32) -> bool + Sync)) -> Result<Plan, String> {
    check_id(&i.id)?;
    let cancel = AtomicBool::new(false);
    let say = |words: &str, part: f32| {
        if !tick(words, part) {
            cancel.store(true, Relaxed);
            return Err(CANCELLED.to_string());
        }
        Ok(())
    };
    say("Looking up the server", 0.0)?;
    let (base, _) = meta::resolve(root, &i.version, Loader::Vanilla, None, &cancel)?;
    // Older servers carry the log4j hole, which lets anyone who can reach them run programs on this PC.
    if base.release_time.as_str() < "2021-12-10" {
        return Err(format!("Overgrove hosts Minecraft 1.18.1 and newer. {} has a known security hole in its server.", i.version));
    }
    let dir = server_dir(root, &i.id);
    fs::create_dir_all(&dir).map_err(|e| disk(&dir, e))?;
    let server = base.downloads.as_ref().and_then(|d| d.server.clone()).ok_or_else(|| format!("Mojang has no server for Minecraft {}.", i.version))?;
    let sha1 = server.sha1.ok_or("Mojang gave no checksum for the server. Try again later.")?;
    let jar = dir.join("server.jar");
    if !net::matches_sha1(&jar, &sha1) {
        say("Downloading Mojang's server", 0.1)?;
        let job = Job { url: server.url, path: jar.clone(), sha1: Some(sha1), size: server.size };
        fetch(&[job], "Downloading Mojang's server", [0.1, 0.35], &cancel, tick)?;
    }

    say("Getting Java", 0.35)?;
    let component = base.java_version.as_ref().map_or("jre-legacy", |j| j.component.as_str());
    let (javaw, jobs) = crate::launch::java_files(root, component)?;
    fetch(&net::missing(jobs), "Getting Java", [0.35, 0.6], &cancel, tick)?;
    // The console Java prints what the server says; the quiet one has nothing to talk to.
    let java = sys::console_of(&javaw);

    let mut args = vec![format!("-Xmx{}M", ask.memory_mb.max(1024)), "-Dfile.encoding=UTF-8".into(), "-Dstdout.encoding=UTF-8".into(), "-Dstderr.encoding=UTF-8".into()];
    match i.loader {
        // Horizon is a game, not a server: friends join plain Minecraft.
        Loader::Vanilla | Loader::Horizon | Loader::Bedrock => args.extend(["-jar".into(), "server.jar".into()]),
        Loader::Fabric | Loader::Quilt => args.extend(knot(root, i, &dir, tick, &cancel)?),
        Loader::Forge | Loader::NeoForge => args.extend(forge(root, i, &dir, &java, tick, &cancel)?),
    }
    args.push("nogui".into());

    say("Copying mods", 0.85)?;
    let left_out = if matches!(i.loader, Loader::Vanilla | Loader::Horizon) { vec![] } else { sync_mods(&game_dir(root, &i.id), &dir, &ask.client_only)? };
    say("Preparing the world", 0.9)?;
    let marker = dir.join("overgrove-version.txt");
    let changed = fs::read_to_string(&marker).is_ok_and(|v| v != i.version);
    if changed && ask.world == WorldChoice::Keep {
        keep_copy(&dir)?;
    }
    world(&game_dir(root, &i.id), &dir, &ask.world)?;
    write(&marker, i.version.as_bytes())?;
    let port = free_port();
    properties(&dir, port, &i.name)?;
    Ok(Plan { program: java, args, dir, port, left_out })
}

fn fetch(jobs: &[Job], words: &str, [from, to]: [f32; 2], cancel: &AtomicBool, tick: &(dyn Fn(&str, f32) -> bool + Sync)) -> Result<(), String> {
    let total = if jobs.iter().all(|j| j.size > 0) { jobs.iter().map(|j| j.size).sum() } else { 0 };
    let got = AtomicI64::new(0);
    net::download_all(jobs, cancel, &|n| {
        let now = (got.fetch_add(n, Relaxed) + n).max(0) as u64;
        let part = from + (to - from) * (now as f32 / total.max(1) as f32).min(1.0);
        cancel.store(!tick(&format!("{words}{}", net::amount(now, total)), part), Relaxed)
    })
}

/// Fabric and Quilt list their server's libraries and main class.
fn knot(root: &Path, i: &Instance, dir: &Path, tick: &(dyn Fn(&str, f32) -> bool + Sync), cancel: &AtomicBool) -> Result<Vec<String>, String> {
    let (api, property) = if i.loader == Loader::Fabric { ("https://meta.fabricmc.net/v2", "fabric.gameJarPath") } else { ("https://meta.quiltmc.org/v3", "loader.gameJarPath") };
    let version = match &i.loader_version {
        Some(v) => v.clone(),
        None => loaders::recommended(root, i.loader, &i.version)?.first().cloned().ok_or_else(|| format!("{} has no version for Minecraft {}.", i.loader.label(), i.version))?,
    };
    check_id(&version)?;
    check_id(&i.version)?;
    let cache = dir.join(format!("{}-{}-{version}.json", i.loader.slug(), i.version));
    let profile: Value = meta::parse(&net::cached(&format!("{api}/versions/loader/{}/{version}/server/json", i.version), &cache, None)?, &cache)?;
    let main = profile["mainClass"].as_str().ok_or("The loader's server file is damaged. Try again.")?;
    let (mut jobs, mut classpath) = (vec![], vec![]);
    for l in profile["libraries"].as_array().into_iter().flatten() {
        let (Some(name), Some(url)) = (l["name"].as_str(), l["url"].as_str()) else { return Err("The loader's server file is damaged. Try again.".into()) };
        let rel = meta::maven_path(name).ok_or_else(|| format!("Unreadable library name: {name}"))?;
        let rel = meta::safe_rel(&rel)?.to_string();
        if !url.starts_with("https://") {
            return Err("The loader lists a download without a secure address.".into());
        }
        let url = format!("{}/{rel}", url.trim_end_matches('/'));
        let path = dir.join("libraries").join(&rel);
        classpath.push(format!("libraries/{rel}"));
        if path.is_file() {
            continue;
        }
        if !tick(&format!("Getting {}", i.loader.label()), 0.6) {
            return Err(CANCELLED.into());
        }
        let sha1 = match l["sha1"].as_str() {
            Some(s) => s.to_string(),
            None => net::text(&format!("{url}.sha1"))?.trim().to_string(),
        };
        jobs.push(Job { url, path, sha1: Some(sha1), size: l["size"].as_u64().unwrap_or(0) });
    }
    fetch(&jobs, &format!("Getting {}", i.loader.label()), [0.6, 0.8], cancel, tick)?;
    let mut args: Vec<String> = meta::arguments(profile["arguments"]["jvm"].as_array().map_or(&[][..], Vec::as_slice), &meta::Env::standard(&[]));
    args.extend([format!("-D{property}=server.jar"), "-cp".into(), classpath.join(sys::CLASS_SEP), main.into()]);
    Ok(args)
}

/// Forge and NeoForge build their server with their own installer, the same one a server owner would run.
fn forge(root: &Path, i: &Instance, dir: &Path, java: &Path, tick: &(dyn Fn(&str, f32) -> bool + Sync), cancel: &AtomicBool) -> Result<Vec<String>, String> {
    let (_, install) = loaders::forge(root, i.loader, &i.version, i.loader_version.as_deref(), cancel)?;
    let name = install.installer.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let marker = dir.join("overgrove-loader.txt");
    let ready = fs::read_to_string(&marker).ok().and_then(|m| m.split_once('\n').map(|(n, a)| (n.to_string(), a.to_string()))).filter(|(n, a)| *n == name && dir.join(a).is_file());
    let file = match ready {
        Some((_, a)) => a,
        None => {
            let label = i.loader.label();
            let log = dir.join("installer.log");
            let out = fs::File::create(&log).map_err(|e| disk(&log, e))?;
            let err = out.try_clone().map_err(|e| disk(&log, e))?;
            let mut child = Command::new(java);
            child.arg("-jar").arg(&install.installer).args(["--installServer", "."]).current_dir(dir).stdin(Stdio::null()).stdout(out).stderr(err);
            sys::hide(&mut child);
            let mut child = child.spawn().map_err(|e| format!("The {label} installer could not be started: {e}"))?;
            let job = JobHandle::holding(&child);
            let status = loop {
                if let Some(s) = child.try_wait().map_err(|e| format!("The {label} installer could not be watched: {e}"))? {
                    break s;
                }
                if !tick(&format!("Installing {label}'s server. This takes a few minutes."), 0.7) {
                    drop(job);
                    let _ = child.wait();
                    return Err(CANCELLED.into());
                }
                thread::sleep(Duration::from_millis(300));
            };
            let file = win_args(dir).filter(|_| status.success()).ok_or_else(|| format!("{label}'s server could not be installed. See {}", log.display()))?;
            write(&marker, format!("{name}\n{file}").as_bytes())?;
            file
        }
    };
    Ok(vec![format!("@{file}")])
}

/// The newest of the loader's own argument files below libraries/, as a path from the server's folder.
#[cfg(windows)]
const ARGS_FILE: &str = "win_args.txt";
#[cfg(not(windows))]
const ARGS_FILE: &str = "unix_args.txt";
fn win_args(dir: &Path) -> Option<String> {
    fn find(d: &Path, deep: u8, out: &mut Vec<(SystemTime, PathBuf)>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() && deep < 6 {
                find(&p, deep + 1, out);
            } else if e.file_name() == ARGS_FILE {
                out.extend(e.metadata().and_then(|m| m.modified()).ok().map(|t| (t, p)));
            }
        }
    }
    let mut all = vec![];
    for who in ["libraries/net/neoforged", "libraries/net/minecraftforge"] {
        find(&dir.join(who), 0, &mut all);
    }
    all.sort();
    let p = all.pop()?.1;
    Some(p.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/"))
}

/// Whether a jar says of itself that it only belongs in the game on screen.
pub fn jar_client_only(jar: &Path) -> bool {
    let Ok(mut zip) = fs::File::open(jar).map_err(drop).and_then(|f| zip::ZipArchive::new(f).map_err(drop)) else { return false };
    let mut read = |name: &str| {
        let mut s = String::new();
        zip.by_name(name).ok()?.take(1 << 20).read_to_string(&mut s).ok()?;
        Some(s)
    };
    let json = |s: String| serde_json::from_str::<Value>(&s).ok();
    if read("fabric.mod.json").and_then(json).is_some_and(|v| v["environment"] == "client") {
        return true;
    }
    if read("quilt.mod.json").and_then(json).is_some_and(|v| v["minecraft"]["environment"] == "client") {
        return true;
    }
    ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"].iter().any(|n| {
        read(n).is_some_and(|t| t.lines().any(|l| l.split('#').next().unwrap_or_default().replace(' ', "") == "clientSideOnly=true"))
    })
}

/// Copies the switched-on mods into the server. Only copies made here before are ever removed.
/// Returns the names of those left behind.
pub fn sync_mods(game: &Path, dir: &Path, client_only: &HashSet<String>) -> Result<Vec<String>, String> {
    let (from, to, list) = (game.join("mods"), dir.join("mods"), dir.join("overgrove-mods.json"));
    fs::create_dir_all(&to).map_err(|e| disk(&to, e))?;
    let before: Vec<String> = fs::read(&list).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for name in before.iter().filter(|n| check_id(n).is_ok()) {
        let _ = fs::remove_file(to.join(name));
    }
    let (mut copied, mut left): (Vec<String>, Vec<String>) = (vec![], vec![]);
    for e in fs::read_dir(&from).into_iter().flatten().flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        if !name.to_ascii_lowercase().ends_with(".jar") || !e.path().is_file() {
            continue;
        }
        if client_only.contains(&name) || jar_client_only(&e.path()) {
            left.push(name);
        } else if !to.join(&name).exists() {
            copied.push(name);
        }
    }
    // Noted before copying: if this is cut short, none of our copies is taken for the player's own jar later.
    write(&list, &serde_json::to_vec(&copied).unwrap_or_default())?;
    for name in &copied {
        fs::copy(from.join(name), to.join(name)).map_err(|x| disk(&to.join(name), x))?;
    }
    // A mod's settings come along once; what the server changes afterwards is its own.
    if !dir.join("config").exists() && game.join("config").is_dir() {
        copy_tree(&game.join("config"), &dir.join("config"))?;
    }
    left.sort();
    Ok(left)
}

/// Links are left out, so a copy can't reach outside the folder it came from.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| disk(to, e))?;
    for e in fs::read_dir(from).map_err(|e| format!("Couldn't read {}: {e}", from.display()))? {
        let e = e.map_err(|e| format!("Couldn't read {}: {e}", from.display()))?;
        let kind = e.file_type().map_err(|x| format!("Couldn't read {}: {x}", e.path().display()))?;
        let into = to.join(e.file_name());
        if kind.is_dir() {
            copy_tree(&e.path(), &into)?;
        } else if kind.is_file() && e.file_name() != "session.lock" {
            fs::copy(e.path(), &into).map_err(|x| format!("Couldn't copy {}: {x}. Close the game if it has this world open.", e.path().display()))?;
        }
    }
    Ok(())
}

fn aside(dir: &Path) -> PathBuf {
    dir.join(format!("world-old-{}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())))
}

/// Another Minecraft version rewrites a world for good, so the world as it was is kept beside it.
fn keep_copy(dir: &Path) -> Result<(), String> {
    let (now, part) = (dir.join("world"), dir.join("world.part"));
    if !now.join("level.dat").is_file() {
        return Ok(());
    }
    let _ = fs::remove_dir_all(&part);
    copy_tree(&now, &part)?;
    fs::rename(&part, aside(dir)).map_err(|e| disk(&now, e))
}

/// The player's own save is only read. A world the server had before is set aside, never deleted.
pub fn world(game: &Path, dir: &Path, choice: &WorldChoice) -> Result<(), String> {
    if *choice == WorldChoice::Keep {
        return Ok(());
    }
    let (now, part) = (dir.join("world"), dir.join("world.part"));
    // What an earlier attempt left half done is only ever our own copy.
    let _ = fs::remove_dir_all(&part);
    if let WorldChoice::Copy(save) = choice {
        check_id(save)?;
        let from = game.join("saves").join(save);
        if !from.join("level.dat").is_file() {
            return Err(format!("The world \"{save}\" isn't there any more. Pick another."));
        }
        // The game keeps this file locked while it has the world open, and would change it under the copy.
        let open = || from.join("session.lock").exists() && fs::read(from.join("session.lock")).is_err();
        if open() || { copy_tree(&from, &part)?; open() } {
            return Err(format!("The world \"{save}\" is open in the game. Leave it, then start the server again."));
        }
    }
    if now.exists() {
        fs::rename(&now, aside(dir)).map_err(|e| disk(&now, e))?;
    }
    if part.exists() {
        fs::rename(&part, &now).map_err(|e| disk(&now, e))?;
    }
    Ok(())
}

/// Copies the server's world into the player's saves under a free name, which it returns. `ready` sees the copy before it counts as a save.
pub fn world_back(game: &Path, dir: &Path, name: &str, ready: impl FnOnce(&Path, &str)) -> Result<String, String> {
    let (from, saves) = (dir.join("world"), game.join("saves"));
    if !from.join("level.dat").is_file() {
        return Err("The server has no world yet.".into());
    }
    let name: String = name.chars().filter(|c| c.is_alphanumeric() || " -_'".contains(*c)).take(60).collect();
    let name = if name.trim().is_empty() { "Server world" } else { name.trim() };
    let name = (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} ({n})") }).find(|n| !saves.join(n).exists()).unwrap_or_default();
    // Outside the saves until it is whole, so the game never lists half a world. What an earlier attempt left is only ever our own copy.
    let part = game.join("server-world.part");
    let _ = fs::remove_dir_all(&part);
    let done = copy_tree(&from, &part).and_then(|()| {
        ready(&part, &name);
        fs::create_dir_all(&saves).map_err(|e| disk(&saves, e))?;
        fs::rename(&part, saves.join(&name)).map_err(|e| disk(&saves, e))
    });
    if done.is_err() {
        let _ = fs::remove_dir_all(&part);
    }
    done.map(|()| name)
}

/// The player's own edits stay; the address, the world's folder and the account check are always Overgrove's.
fn properties(dir: &Path, port: u16, name: &str) -> Result<(), String> {
    let path = dir.join("server.properties");
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mut all: BTreeMap<String, String> = old.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
    all.entry("motd".into()).or_insert_with(|| name.chars().filter(|c| c.is_ascii_alphanumeric() || " -_'".contains(*c)).take(50).collect());
    // Or everyone with rights would read about each save in the chat.
    all.entry("broadcast-console-to-ops".into()).or_insert("false".into());
    all.insert("level-name".into(), "world".into());
    all.insert("online-mode".into(), "true".into());
    all.insert("server-port".into(), port.to_string());
    all.insert("enable-rcon".into(), "false".into());
    write(&path, all.iter().map(|(k, v)| format!("{k}={v}\n")).collect::<String>().as_bytes())
}

/// Minecraft's usual port, or the next one that nothing answers on. Listening to find out would make Windows ask about Overgrove itself.
fn free_port() -> u16 {
    (25565..25600).find(|p| TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], *p)), Duration::from_millis(150)).is_err()).unwrap_or(25565)
}

/* ---------- the running server ---------- */
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum ServerPhase {
    #[default]
    Starting,
    Running,
    Stopping,
    Stopped,
}

#[derive(Default)]
pub struct ServerStatus {
    pub phase: ServerPhase,
    /// Why it stopped, if nobody asked it to.
    pub error: Option<String>,
    pub players: Vec<String>,
    pub lines: VecDeque<String>,
    /// Bytes of memory in use.
    pub memory: u64,
    /// The internet address e4mc gave it.
    pub domain: Option<String>,
    /// When it last printed something.
    heard: Option<Instant>,
}

/// The address in e4mc's line, from the game's log or a server's. A player's chat starts with their name, so it can't pose as one.
pub fn e4mc_domain(line: &str) -> Option<String> {
    let mut m = line.split_once("]: ").map_or(line, |x| x.1);
    if let Some(rest) = m.strip_prefix('(') {
        m = rest.split_once(") ")?.1;
    }
    let d = m.strip_prefix("Domain assigned: ")?.trim();
    (d.len() < 100 && d.contains('.') && d.chars().all(|c| c.is_ascii_alphanumeric() || ".-".contains(c))).then(|| d.to_string())
}

impl ServerStatus {
    pub fn read(&mut self, line: &str) {
        let line: String = line.chars().filter(|c| !c.is_control()).take(600).collect();
        let message = line.split_once("]: ").map_or("", |x| x.1);
        if self.phase == ServerPhase::Starting && message.starts_with("Done (") && message.contains(")! For help") {
            self.phase = ServerPhase::Running;
        }
        for (end, joined) in [(" joined the game", true), (" left the game", false)] {
            if let Some(n) = message.strip_suffix(end).filter(|n| (1..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                self.players.retain(|p| p != n);
                if joined {
                    self.players.push(n.into());
                }
            }
        }
        if let Some(d) = e4mc_domain(&line) {
            self.domain = Some(d);
        }
        self.heard = Some(Instant::now());
        self.show(line);
    }

    fn show(&mut self, line: String) {
        self.lines.push_back(line);
        if self.lines.len() > LINES {
            self.lines.pop_front();
        }
    }

    fn why(&self, code: Option<i32>) -> String {
        let has = |s: &str| self.lines.iter().any(|l| l.contains(s));
        if has("You need to agree to the EULA") {
            "The server wants Minecraft's EULA accepted first.".into()
        } else if has("FAILED TO BIND TO PORT") {
            "Another program is using the server's port. Close it, then start again.".into()
        } else if has("OutOfMemoryError") {
            "The server ran out of memory. Give the instance more in Options.".into()
        } else {
            format!("The server stopped unexpectedly{}. The console below shows why.", code.map_or(String::new(), |c| format!(" (code {c})")))
        }
    }
}

struct Inner {
    status: Mutex<ServerStatus>,
    /// Written by a thread of its own: a server that hangs stops reading, and must not hold up the window.
    input: mpsc::Sender<String>,
    asked: Mutex<Option<Instant>>,
}
impl Inner {
    /// Asks it to save and close. It is ended only if it stays silent for STOP_WAIT.
    fn stop(&self) {
        // One lock at a time, here and everywhere: none is ever taken while another is held.
        {
            let mut asked = lock(&self.asked);
            if asked.is_some() {
                return;
            }
            *asked = Some(Instant::now());
        }
        {
            let mut s = lock(&self.status);
            if s.phase == ServerPhase::Stopped {
                return;
            }
            s.phase = ServerPhase::Stopping;
        }
        let _ = self.input.send("stop".into());
    }
}

/// The running server, reachable while Windows shuts down and before the window has been handed it.
static LIVE: Mutex<Weak<Inner>> = Mutex::new(Weak::new());

fn live() -> Option<Arc<Inner>> {
    let i = lock(&LIVE).upgrade()?;
    let on = lock(&i.status).phase != ServerPhase::Stopped;
    on.then_some(i)
}
pub fn server_alive() -> bool {
    live().is_some()
}
/// Asks a running server to stop and waits for its world to be saved, but no longer than `most`.
pub fn stop_server(most: Duration) {
    let Some(i) = live() else { return };
    i.stop();
    let t = Instant::now();
    while t.elapsed() < most && lock(&i.status).phase != ServerPhase::Stopped {
        thread::sleep(Duration::from_millis(50));
    }
}

pub struct Server {
    inner: Arc<Inner>,
    pub port: u16,
    pub left_out: Vec<String>,
}

/// Windows ends the process with us, even if Overgrove crashes. On Linux the server
/// runs in a process group of its own (made at spawn), which is ended the same way.
#[cfg(windows)]
struct JobHandle(HANDLE);
// SAFETY: a job's handle may be used and closed from any thread.
#[cfg(windows)]
unsafe impl Send for JobHandle {}
#[cfg(windows)]
impl JobHandle {
    fn holding(child: &Child) -> Option<JobHandle> {
        unsafe {
            let job = JobHandle(CreateJobObjectW(None, None).ok()?);
            let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, &limit as *const _ as _, size_of_val(&limit) as u32).ok()?;
            AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
            Some(job)
        }
    }
}
#[cfg(windows)]
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
#[cfg(not(windows))]
struct JobHandle(u32);
#[cfg(not(windows))]
impl JobHandle {
    fn holding(child: &Child) -> Option<JobHandle> {
        // The group was made when the process was spawned; its number is the child's own id.
        Some(JobHandle(child.id()))
    }
}
#[cfg(not(windows))]
impl Drop for JobHandle {
    fn drop(&mut self) {
        sys::end_group(self.0);
    }
}

fn memory_of(child: &Child) -> u64 {
    sys::process_memory_bytes(child.id()).unwrap_or(0)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    net::lock(m)
}

impl Server {
    pub fn start(plan: Plan) -> Result<Server, String> {
        let mut c = Command::new(&plan.program);
        c.args(&plan.args).current_dir(&plan.dir);
        Server::spawn(c, plan.port, plan.left_out, STOP_WAIT)
    }

    fn spawn(mut command: Command, port: u16, left_out: Vec<String>, wait: Duration) -> Result<Server, String> {
        sys::hide(&mut command);
        let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("The server could not be started: {e}"))?;
        let Some(job) = JobHandle::holding(&child) else {
            let _ = child.kill();
            return Err("The server could not be tied to Overgrove, so it wasn't started. Try again.".into());
        };
        let (input, typed) = mpsc::channel::<String>();
        if let Some(mut to) = child.stdin.take() {
            thread::spawn(move || {
                for line in typed {
                    if writeln!(to, "{line}").and_then(|()| to.flush()).is_err() {
                        return;
                    }
                }
            });
        }
        let inner = Arc::new(Inner { status: Default::default(), input, asked: Default::default() });
        *lock(&LIVE) = Arc::downgrade(&inner);
        let listen = |from: Box<dyn Read + Send>, inner: Arc<Inner>| {
            thread::spawn(move || {
                let mut from = BufReader::new(from);
                let mut line = vec![];
                // A capped read, so a server printing without end can't fill the memory.
                while (&mut from).take(4096).read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    lock(&inner.status).read(String::from_utf8_lossy(&line).trim_end());
                    line.clear();
                }
            })
        };
        let readers = [child.stdout.take().map(|o| listen(Box::new(o), inner.clone())), child.stderr.take().map(|o| listen(Box::new(o), inner.clone()))];
        let shared = inner.clone();
        thread::spawn(move || {
            let (mut killed, mut saved, mut visited) = (false, Instant::now(), false);
            let code = loop {
                match child.try_wait() {
                    Ok(Some(s)) => break s.code(),
                    Ok(None) => {}
                    Err(_) => break None,
                }
                let memory = memory_of(&child);
                let (running, silent) = {
                    let mut s = lock(&shared.status);
                    s.memory = memory;
                    visited |= !s.players.is_empty();
                    (s.phase == ServerPhase::Running, s.heard.is_none_or(|t| t.elapsed() >= wait))
                };
                // One that still prints is still saving, but not for ever.
                let asked = *lock(&shared.asked);
                if !killed && asked.is_some_and(|t| t.elapsed() >= wait && silent || t.elapsed() >= wait * 6) {
                    killed = child.kill().is_ok();
                }
                if running && visited && saved.elapsed() >= SAVE_EVERY {
                    let _ = shared.input.send("save-all".into());
                    (saved, visited) = (Instant::now(), false);
                }
                thread::sleep(Duration::from_millis(250));
            };
            drop(job);
            // The last words first, so the reason can be read from them.
            readers.into_iter().flatten().for_each(|r| drop(r.join()));
            let asked = lock(&shared.asked).is_some();
            let mut s = lock(&shared.status);
            let by_itself = s.phase == ServerPhase::Running && code == Some(0);
            s.error = if killed {
                Some("The server didn't stop in time and was ended. The last changes to its world may be lost.".into())
            } else if asked || by_itself {
                None
            } else {
                Some(s.why(code))
            };
            (s.phase, s.memory) = (ServerPhase::Stopped, 0);
            s.players.clear();
            s.domain = None;
        });
        Ok(Server { inner, port, left_out })
    }

    /// Lends the status for a moment. Handing out the lock itself made it too easy to take twice and hang.
    pub fn look<T>(&self, f: impl FnOnce(&ServerStatus) -> T) -> T {
        f(&lock(&self.inner.status))
    }

    pub fn alive(&self) -> bool {
        self.look(|s| s.phase != ServerPhase::Stopped)
    }

    /// One line typed into the server's console.
    pub fn send(&self, line: &str) {
        let line = line.replace(['\r', '\n'], " ");
        if line.trim() == "stop" || line.trim() == "/stop" {
            return self.stop();
        }
        lock(&self.inner.status).show(format!("> {line}"));
        let _ = self.inner.input.send(line);
    }

    pub fn stop(&self) {
        self.inner.stop();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_world_comes_back_beside_the_saves() {
        let d = temp("back");
        let (game, dir) = (d.join("game"), d.join("server"));
        assert!(world_back(&game, &dir, "x", |_, _| ()).is_err());
        fs::create_dir_all(dir.join("world/region")).unwrap();
        fs::create_dir_all(game.join("saves/My pack server")).unwrap();
        fs::write(dir.join("world/level.dat"), "l").unwrap();
        fs::write(dir.join("world/region/r.0.0.mca"), "r").unwrap();
        fs::write(dir.join("world/session.lock"), "s").unwrap();
        let name = world_back(&game, &dir, "../My: pack server", |p, n| fs::write(p.join("seen"), n).unwrap()).unwrap();
        assert_eq!(name, "My pack server (2)");
        let new = game.join("saves").join(&name);
        assert!(new.join("region/r.0.0.mca").is_file() && !new.join("session.lock").exists() && dir.join("world/level.dat").is_file());
        assert_eq!(fs::read_to_string(new.join("seen")).unwrap(), name);
        assert!(!game.join("server-world.part").exists() && game.join("saves/My pack server").read_dir().unwrap().next().is_none());
        let _ = fs::remove_dir_all(&d);
    }
    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("overgrove-host-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_the_server_and_ignores_chat() {
        let mut s = ServerStatus::default();
        s.read("[12:00:00] [Server thread/INFO]: Done (3.2s)! For help, type \"help\"");
        assert_eq!(s.phase, ServerPhase::Running);
        s.read("[12:00:01] [Server thread/INFO]: Alex_1 joined the game");
        s.read("[12:00:02] [Server thread/INFO]: <Alex_1> Bob joined the game");
        s.read("[12:00:02] [Server thread/INFO]: <Alex_1> ]: Bob joined the game");
        s.read("[12:00:02] [Server thread/INFO]: <Alex_1> Domain assigned: evil.example");
        assert_eq!((s.players.clone(), s.domain.clone()), (vec!["Alex_1".to_string()], None));
        s.read("[12:00:03] [e4mc/INFO] [e4mc_minecraft/]: Domain assigned: brave-fox.eu.e4mc.link");
        s.read("[12:00:04] [Server thread/INFO]: Alex_1 left the game");
        assert!(s.players.is_empty());
        assert_eq!(s.domain.as_deref(), Some("brave-fox.eu.e4mc.link"));
        assert_eq!(e4mc_domain("[1] [x/INFO]: (e4mc_minecraft) Domain assigned: a.e4mc.link").as_deref(), Some("a.e4mc.link"));
    }

    #[test]
    fn worlds_are_copied_and_never_deleted() {
        let d = temp("world");
        let (game, server) = (d.join("game"), d.join("server"));
        fs::create_dir_all(game.join("saves/Home/region")).unwrap();
        fs::create_dir_all(server.join("world")).unwrap();
        fs::write(game.join("saves/Home/level.dat"), "mine").unwrap();
        fs::write(game.join("saves/Home/session.lock"), "x").unwrap();
        fs::write(server.join("world/level.dat"), "theirs").unwrap();
        world(&game, &server, &WorldChoice::Copy("Home".into())).unwrap();
        assert_eq!(fs::read_to_string(server.join("world/level.dat")).unwrap(), "mine");
        assert!(!server.join("world/session.lock").exists() && game.join("saves/Home/session.lock").exists());
        let old = fs::read_dir(&server).unwrap().flatten().find(|e| e.file_name().to_string_lossy().starts_with("world-old-")).unwrap();
        assert_eq!(fs::read_to_string(old.path().join("level.dat")).unwrap(), "theirs");
        assert!(world(&game, &server, &WorldChoice::Copy("..".into())).is_err());
        let olds = || fs::read_dir(&server).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("world-old-")).count();
        thread::sleep(Duration::from_millis(5));
        keep_copy(&server).unwrap();
        assert!(olds() == 2 && server.join("world/level.dat").exists() && !server.join("world.part").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn client_only_mods_stay_behind() {
        let d = temp("mods");
        let (game, server) = (d.join("game"), d.join("server"));
        fs::create_dir_all(game.join("mods")).unwrap();
        fs::create_dir_all(server.join("mods")).unwrap();
        let jar = |name: &str, file: &str, text: &str| {
            let mut z = zip::ZipWriter::new(fs::File::create(game.join("mods").join(name)).unwrap());
            z.start_file(file, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(text.as_bytes()).unwrap();
            z.finish().unwrap();
        };
        jar("seen.jar", "fabric.mod.json", r#"{"environment":"client"}"#);
        jar("both.jar", "fabric.mod.json", r#"{"environment":"*"}"#);
        jar("forge.jar", "META-INF/mods.toml", "clientSideOnly = true # screen only");
        jar("listed.jar", "a.txt", "");
        fs::write(server.join("mods/own.jar"), "the player put this here").unwrap();
        let left = sync_mods(&game, &server, &["listed.jar".to_string()].into()).unwrap();
        assert_eq!(left, ["forge.jar", "listed.jar", "seen.jar"]);
        assert!(server.join("mods/both.jar").exists() && !server.join("mods/seen.jar").exists());
        fs::remove_file(game.join("mods/both.jar")).unwrap();
        sync_mods(&game, &server, &HashSet::new()).unwrap();
        assert!(!server.join("mods/both.jar").exists() && server.join("mods/own.jar").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn the_licence_is_only_written_when_asked() {
        let d = temp("eula");
        assert!(!eula_accepted(&d, "a"));
        accept_eula(&d, "a").unwrap();
        assert!(eula_accepted(&d, "a"));
        let _ = fs::remove_dir_all(d);
    }

    /// Stands in for Mojang's server: does nothing unless a test starts it with FAKE_SERVER set.
    #[test]
    fn fake_server() {
        let Ok(how) = std::env::var("FAKE_SERVER") else { return };
        let say = |s: &str| println!("[00:00:00] [Server thread/INFO]: {s}");
        if how == "crash" {
            say("Boom");
            std::process::exit(3);
        }
        println!();
        say("Done (0.1s)! For help, type \"help\"");
        say("Steve joined the game");
        for line in std::io::stdin().lines().map_while(Result::ok) {
            match line.as_str() {
                "stop" if how != "deaf" => std::process::exit(0),
                "bye" => say("Steve left the game"),
                _ => say(&line),
            }
        }
        thread::sleep(Duration::from_secs(30));
    }

    fn fake(how: &str) -> Server {
        let mut c = Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "host::tests::fake_server", "--nocapture"]).env("FAKE_SERVER", how);
        Server::spawn(c, 25565, vec![], Duration::from_secs(2)).unwrap()
    }

    fn until(s: &Server, what: impl Fn(&ServerStatus) -> bool) {
        let t = Instant::now();
        while !s.look(&what) {
            assert!(t.elapsed() < Duration::from_secs(20), "{:?}", s.look(|x| x.lines.clone()));
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn runs_stops_crashes_and_is_ended() {
        let s = fake("well");
        until(&s, |x| x.phase == ServerPhase::Running && x.players == ["Steve"] && x.memory > 0);
        s.send("bye");
        until(&s, |x| x.players.is_empty());
        assert!(server_alive());
        // Asked twice, and from two places: no lock may be waited for for ever.
        s.stop();
        stop_server(Duration::from_secs(20));
        assert_eq!((s.look(|x| (x.phase, x.error.clone())), server_alive()), ((ServerPhase::Stopped, None), false));

        let s = fake("crash");
        until(&s, |x| x.phase == ServerPhase::Stopped);
        assert!(s.look(|x| x.error.clone()).unwrap().contains("code 3"));

        let s = fake("deaf");
        until(&s, |x| x.phase == ServerPhase::Running);
        s.stop();
        until(&s, |x| x.phase == ServerPhase::Stopped);
        assert!(s.look(|x| x.error.clone()).unwrap().contains("was ended"));
    }

    /// Mojang's real server, up to where it asks for the licence, which no test accepts.
    /// HOST_TRY="1.21.1 fabric" and HOST_HOME=<empty folder>, then `cargo test -- --ignored real_server`.
    #[test]
    #[ignore]
    fn real_server() {
        let (Ok(what), Some(home)) = (std::env::var("HOST_TRY"), std::env::var_os("HOST_HOME")) else { return };
        let home = PathBuf::from(home);
        for pair in what.split(',') {
            let (mc, loader) = pair.split_once(' ').unwrap_or((pair, "vanilla"));
            let loader = Loader::ALL.into_iter().find(|l| l.slug() == loader).unwrap_or(Loader::Vanilla);
            let mut store = crate::store::Store { root: home.clone(), instances: vec![], settings: Default::default() };
            let i = store.create("try", mc, loader).unwrap();
            // The build queue is shared, so slow downloads are given up.
            let began = Instant::now();
            let plan = prepare(&home, &i, &Ask { memory_mb: 1024, world: WorldChoice::Keep, client_only: HashSet::new() }, &|_, _| began.elapsed() < Duration::from_secs(200)).unwrap();
            assert!(!eula_accepted(&home, &i.id));
            let s = Server::start(plan).unwrap();
            let t = Instant::now();
            while s.alive() {
                assert!(t.elapsed() < Duration::from_secs(60));
                thread::sleep(Duration::from_millis(200));
            }
            let x = lock(&s.inner.status);
            println!("{pair}: {:?}\n{}", x.error, x.lines.iter().rev().take(4).rev().cloned().collect::<Vec<_>>().join("\n"));
            assert!(x.error.as_ref().is_some_and(|e| e.contains("EULA")), "{pair}");
        }
    }
}
