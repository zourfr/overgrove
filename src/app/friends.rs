//! The Friends tab of an instance: a server for friends, e4mc, and invite codes.
use crate::lang::tf;
use super::*;
use crate::{
    modrinth::{self, Kind as What},
    modset::Shared,
    net,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::PathBuf, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

const E4MC: &str = "qANg5Jrr";
const API: &str = "https://api.modrinth.com/v2";

#[derive(Default)]
pub struct Friends {
    /// One server at a time, and the instance it belongs to.
    server: Option<(String, HostServer)>,
    of: String,
    world: Option<WorldChoice>,
    saves: Vec<String>,
    has_world: bool,
    /// Whether e4mc has a build for this instance. None while asking.
    e4mc: Option<bool>,
    lan: Option<String>,
    command: Field,
    address: Field,
    /// Lines in the console when it was last drawn, to follow new ones.
    seen: usize,
    quit_after: bool,
    /// A friend's code being looked at, and what Modrinth says is in it.
    invite: Option<(Invite, Option<Result<Found, String>>)>,
    /// The instance made from an earlier code of the same friend, which this one fits too.
    reuse: Option<String>,
    party: Party,
    /// Test pictures only.
    demo: Option<View>,
    demo_party: bool,
}

/// The "Play with friends" sheet.
#[derive(Default)]
struct Party {
    join: bool,
    /// The player's friends are shown instead of both.
    mine: bool,
    code: Field,
    /// A code that was on the clipboard when the sheet opened.
    offered: Option<String>,
    /// The instance the inviting side is about.
    of: String,
    /// Its worlds, last played first.
    worlds: Vec<String>,
    world: Option<String>,
    live: Option<Live>,
}

/// A game started to invite friends, while it runs.
struct Live {
    id: String,
    /// Logs written before this are from an earlier game.
    began: SystemTime,
    looked: Instant,
    /// The log being followed, and how far it has been read.
    log: (PathBuf, u64),
    invite: Option<Invite>,
}

/// What the tab shows of a server.
#[derive(Clone, Default)]
struct View {
    phase: ServerPhase,
    error: Option<String>,
    players: Vec<String>,
    lines: Vec<String>,
    memory: u64,
    domain: Option<String>,
    port: u16,
    left_out: Vec<String>,
}

/* ---------- invite codes ---------- */
const CODE: &str = "OGI1:";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Invite {
    v: u8,
    n: String,
    mc: String,
    l: Loader,
    #[serde(default)]
    lv: Option<String>,
    /// The server to join.
    a: String,
    /// Modrinth project id, version id and the start of the file's SHA-1.
    #[serde(default)]
    m: Vec<(String, String, String)>,
    /// Names of the mods that aren't from Modrinth.
    #[serde(default)]
    x: Vec<String>,
}

#[derive(Clone, PartialEq, Debug)]
struct Found {
    mods: Vec<String>,
    versions: Vec<String>,
    missing: Vec<String>,
}

/// A name or IPv4 address, with or without a port. Nothing else may reach the game's command line.
fn address(s: &str) -> Option<String> {
    let s = s.trim();
    let (host, port) = s.split_once(':').map_or((s, None), |(h, p)| (h, Some(p)));
    let label = |l: &str| !l.is_empty() && l.len() < 64 && !l.starts_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let ok = host.len() < 200 && host.contains('.') && host.split('.').all(label) || host == "localhost";
    let ok = ok && port.is_none_or(|p| p.len() < 6 && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|p| p > 0));
    ok.then(|| s.to_string())
}

/// Shown on screen only, so it loses control and direction characters and stays short.
pub(super) fn clean(s: &str, most: usize) -> String {
    s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(most).collect::<String>().trim().to_string()
}

impl Invite {
    fn code(&self) -> String {
        format!("{CODE}{}", crate::world::letters(&serde_json::to_vec(self).unwrap_or_default()))
    }

    /// Anyone can write a code, so every part of it is checked before it is used.
    fn read(code: &str) -> Result<Invite, String> {
        let bad = "That invite code is damaged or incomplete. Ask your friend to copy it again.";
        let body = code.trim().strip_prefix(CODE).ok_or(bad)?;
        if body.len() > 40_000 {
            return Err("That invite code is too long to be one of Overgrove's.".into());
        }
        let bytes = net::base64(body);
        let version = serde_json::from_slice::<serde_json::Value>(&bytes).map_err(|_| bad)?["v"].as_u64();
        if version.ok_or(bad)? != 1 {
            return Err("That invite code is from another Overgrove. Update both and try again.".into());
        }
        let mut i: Invite = serde_json::from_slice(&bytes).map_err(|_| bad)?;
        let plain = |s: &str| !s.is_empty() && s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-+ ".contains(c)) && !s.contains("..");
        let id = |s: &str| s.len() == 8 && s.chars().all(|c| c.is_ascii_alphanumeric());
        let hash = |s: &str| s.len() == 12 && s.chars().all(|c| c.is_ascii_hexdigit());
        let ok = i.l != Loader::Bedrock && plain(&i.mc) && i.lv.as_deref().is_none_or(plain) && address(&i.a).is_some() && i.m.len() <= 500 && i.x.len() <= 50 && i.m.iter().all(|m| id(&m.0) && id(&m.1) && hash(&m.2));
        if !ok {
            return Err(bad.into());
        }
        i.n = clean(&i.n, 60);
        if i.n.is_empty() {
            i.n = "A friend's server".into();
        }
        i.x = i.x.iter().map(|x| clean(x, 60)).filter(|x| !x.is_empty()).collect();
        Ok(i)
    }

    fn of(i: &Instance, items: &[Item], address: String) -> Invite {
        // Horizon is a game, not a server: friends join with plain Minecraft.
        let l = if i.loader == Loader::Horizon { Loader::Vanilla } else { i.loader };
        let (mut m, mut x) = (vec![], vec![]);
        for item in items.iter().filter(|t| t.kind == What::Mod && !t.off && t.project != E4MC && l != Loader::Vanilla) {
            if item.project.len() == 8 && item.version.len() == 8 && item.sha1.len() >= 12 {
                m.push((item.project.clone(), item.version.clone(), item.sha1[..12].to_string()));
            } else if x.len() < 50 {
                x.push(clean(&item.title, 60));
            }
        }
        Invite { v: 1, n: clean(&i.name, 60), mc: i.version.clone(), l, lv: i.loader_version.clone(), a: address, m, x }
    }
}

/// Asks Modrinth what the code's mods are. A version that doesn't match its project and hash is left out.
fn look_up(i: &Invite) -> Result<Found, String> {
    let ids: Vec<&str> = i.m.iter().map(|m| m.1.as_str()).collect();
    let found = modrinth::by_ids(&ids, false)?;
    let titles = projects(&i.m.iter().map(|m| m.0.as_str()).collect::<Vec<_>>())?;
    let mut all = Found { mods: vec![], versions: vec![], missing: i.x.clone() };
    for (project, version, hash) in &i.m {
        let title = titles.iter().find(|t| t.id == *project).map_or_else(|| project.clone(), |t| clean(&t.title, 60));
        let fits = found.iter().find(|v| v.id == *version && v.project_id == *project).is_some_and(|v| v.file().is_ok_and(|f| f.hashes.sha1.starts_with(&hash.to_ascii_lowercase())));
        if fits {
            all.mods.push(title);
            all.versions.push(version.clone());
        } else {
            all.missing.push(title);
        }
    }
    Ok(all)
}

#[derive(Deserialize)]
struct Side {
    id: String,
    title: String,
    #[serde(default)]
    server_side: String,
}
fn projects(ids: &[&str]) -> Result<Vec<Side>, String> {
    let mut all = vec![];
    for some in ids.chunks(100) {
        all.extend(net::json::<Vec<Side>>(&format!("{API}/projects?ids={}", net::escape(&serde_json::json!(some).to_string())))?);
    }
    Ok(all)
}

/// e4mc's address in what the log got since `at`, which moves past the whole lines read.
fn new_domain(log: &std::path::Path, at: &mut u64) -> Option<String> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(log).ok()?;
    // A shorter file is a new one.
    if f.metadata().ok()?.len() < *at {
        *at = 0;
    }
    f.seek(std::io::SeekFrom::Start(*at)).ok()?;
    let mut new = Vec::new();
    f.take(4 << 20).read_to_end(&mut new).ok()?;
    let whole = new.iter().rposition(|b| *b == b'\n')? + 1;
    *at += whole as u64;
    String::from_utf8_lossy(&new[..whole]).lines().filter_map(|l| e4mc_domain(l.trim_end())).last()
}

fn job_key(id: &str) -> String {
    format!("host {id}")
}

impl Friends {
    /// The code for the game that is open to friends now.
    pub(super) fn party_code(&self) -> Option<String> {
        self.party.live.as_ref()?.invite.as_ref().map(Invite::code)
    }
}

/// What a friend's code says about where to play, checked, for the game: address, Minecraft version, number of mods.
pub(super) fn invite_for_game(code: &str) -> Option<(String, String, usize)> {
    let i = Invite::read(code).ok()?;
    Some((address(&i.a)?, i.mc, i.m.len() + i.x.len()))
}

impl App {
    /// The code for an invite asked for in the game: the server it is on, else its open world or the server run for it.
    pub(super) fn game_invite(&mut self, id: &str, on: Option<&str>) -> Option<String> {
        let i = self.store.instances.iter().find(|i| i.id == id)?.clone();
        let a = match on {
            // A server on this PC is no use to a friend; the one started here has an address for them.
            Some(a) if !a.starts_with("127.") && !a.starts_with("localhost") => address(a)?,
            _ => {
                let ready = self.friends.party.live.as_ref().filter(|l| l.id == id).and_then(|l| l.invite.as_ref()).map(|x| x.a.clone());
                let hosted = || self.view(id).filter(|s| s.phase == ServerPhase::Running).and_then(|s| s.domain.or_else(|| lan_address().map(|ip| format!("{ip}:{}", s.port))));
                // e4mc writes the address of a world opened to friends into the log.
                let logged = || {
                    let began = if self.playing_id == id { UNIX_EPOCH + Duration::from_secs(self.launch_started) } else { UNIX_EPOCH };
                    let paths = [self.store.game_dir(id).join("logs").join("latest.log"), self.store.log_path(id)];
                    let log = paths.into_iter().find(|p| p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= began))?;
                    let (mut at, mut last) = (0, None);
                    loop {
                        let before = at;
                        last = new_domain(&log, &mut at).or(last);
                        if at <= before {
                            return last;
                        }
                    }
                };
                ready.or_else(hosted).or_else(logged)?
            }
        };
        Some(Invite::of(&i, &self.place(&i).items(), a).code())
    }

    /// The tab was opened: reads what it shows. Nothing runs until Start.
    pub(super) fn open_friends(&mut self, i: &Instance) {
        if self.friends.of != i.id {
            (self.friends.world, self.friends.seen) = (None, 0);
        }
        self.friends.of = i.id.clone();
        self.friends.lan = lan_address();
        let game = self.store.game_dir(&i.id);
        self.friends.saves = std::fs::read_dir(game.join("saves")).into_iter().flatten().flatten().filter(|e| e.path().join("level.dat").is_file()).filter_map(|e| e.file_name().into_string().ok()).take(40).collect();
        self.friends.has_world = server_dir(&self.store.root, &i.id).join("world/level.dat").is_file();
        self.ask_e4mc(i);
    }

    fn ask_e4mc(&mut self, i: &Instance) {
        self.friends.of = i.id.clone();
        self.friends.e4mc = None;
        if matches!(i.loader, Loader::Vanilla | Loader::Horizon) {
            self.friends.e4mc = Some(false);
            return;
        }
        let (id, lock) = (i.id.clone(), modrinth::Lock::of(i));
        self.later(move || modrinth::versions(E4MC, What::Mod, Some(&lock)).map(|v| !v.is_empty()), move |a, r| {
            if a.friends.of == id {
                match r {
                    Ok(has) => a.friends.e4mc = Some(has),
                    Err(e) => a.say(e),
                }
            }
        });
    }

    fn view(&self, id: &str) -> Option<View> {
        if let Some(v) = &self.friends.demo {
            return Some(v.clone());
        }
        let (_, s) = self.friends.server.as_ref().filter(|s| s.0 == id)?;
        Some(s.look(|x| View { phase: x.phase, error: x.error.clone(), players: x.players.clone(), lines: x.lines.iter().cloned().collect(), memory: x.memory, domain: x.domain.clone(), port: s.port, left_out: s.left_out.clone() }))
    }

    /// A server is up or being got ready for this instance.
    pub(super) fn hosting(&self, id: &str) -> bool {
        self.busy(&job_key(id)) || self.friends.server.as_ref().is_some_and(|(of, s)| of == id && s.alive())
    }

    /// An update restarts Overgrove, so it waits for the server.
    pub(super) fn hosting_holds_update(&mut self) -> bool {
        let on = server_alive() || self.jobs.list.iter().any(|j| j.key.starts_with("host "));
        if on {
            self.say("Stop your server first, then update.");
        }
        on
    }

    /// Closing while a server runs asks what should happen to it; quitting from the icon by the clock stops it properly first.
    pub fn may_close(&mut self, quitting: bool) -> bool {
        if !server_alive() {
            return true;
        }
        if !self.friends.quit_after {
            desktop::show(self.hwnd);
            // One that is stopping already leaves nothing to ask.
            if quitting || self.friends.server.as_ref().is_some_and(|s| s.1.look(|x| x.phase == ServerPhase::Stopping)) {
                self.stop_and_close();
            } else {
                self.open(Sheet::Hosting);
            }
        }
        false
    }

    fn stop_and_close(&mut self) {
        stop_server(Duration::ZERO);
        self.friends.quit_after = true;
        self.sheet = None;
        self.say("Stopping the server. Overgrove closes when the world is saved.");
    }

    pub(super) fn hosting_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        u.block("Friends can only stay on while Overgrove runs. It can keep running as the icon by the clock; quitting from there stops the server.", x, y, iw, 15.0, false, t.soft);
        let half = (iw - 8.0) / 2.0;
        if u.button("stop and close", r(x, foot, half, 48.0), Kind::Quiet, None, "Stop the server", "Save the world, stop the server and close Overgrove", true) {
            self.stop_and_close();
        }
        if u.button("keep hosting", r(x + half + 8.0, foot, half, 48.0), Kind::Primary, None, "Keep it running", "Stay as the icon by the clock", true) {
            self.sheet = None;
            desktop::hide(self.hwnd);
            if !desktop::away() {
                self.say("Windows wouldn't add the icon by the clock, so the window stays open.");
            }
        }
    }

    pub(super) fn friends_tick(&mut self) {
        self.watch_party();
        if !server_alive() {
            self.quit |= self.friends.quit_after;
            self.friends.quit_after = false;
            if self.sheet == Some(Sheet::Hosting) && self.friends.demo.is_none() {
                self.sheet = None;
            }
        }
    }

    fn host(&mut self, i: &Instance) {
        if !self.may("Hosting for friends") {
            return;
        }
        if server_alive() {
            return self.say("A server is already running. Stop it first.");
        }
        if self.jobs.list.iter().any(|j| j.key.starts_with("host ")) {
            return;
        }
        let world = self.friends.world.clone().unwrap_or(if self.friends.has_world { WorldChoice::Keep } else { WorldChoice::New });
        if matches!(world, WorldChoice::Copy(_)) && self.running(&i.id) {
            return self.say("Close the game first, so its world can be copied whole.");
        }
        self.friends.server = None;
        self.friends.seen = 0;
        let (root, i, items) = (self.store.root.clone(), i.clone(), self.items.clone());
        let memory_mb = i.memory_mb.unwrap_or(self.store.settings.memory_mb);
        let (key, title, id) = (job_key(&i.id), tf!("Server for {0}", i.name), i.id.clone());
        let guard = self.mod_guard(&i);
        self.job(
            &key,
            &title,
            move |tick| {
                guard(&|s| {
                    tick(s, 0.0);
                })
                .map_err(|_| "A mod looked dangerous, so the server wasn't started.".to_string())?;
                let ids: Vec<&str> = items.iter().filter(|t| t.kind == What::Mod && !t.project.is_empty()).map(|t| t.project.as_str()).collect();
                // Without Modrinth, each jar is still asked about itself.
                let screen: HashSet<String> = projects(&ids).unwrap_or_default().into_iter().filter(|p| p.server_side == "unsupported").map(|p| p.id).collect();
                let client_only = items.iter().filter(|t| screen.contains(&t.project)).filter_map(|t| t.file.strip_prefix("mods/").map(String::from)).collect();
                HostServer::start(prepare_server(&root, &i, &Ask { memory_mb, world, client_only }, tick)?)
            },
            move |a, server| {
                a.friends.server = Some((id, server));
                // A new or copied world is now the server's own.
                (a.friends.world, a.friends.has_world) = (None, true);
            },
        );
    }

    pub(super) fn friends_tab(&mut self, u: &mut Ui, v: Rect, i: &Instance) {
        match self.view(&i.id) {
            Some(s) if s.phase != ServerPhase::Stopped => self.running_server(u, v, i, s),
            s => self.no_server(u, v, i, s),
        }
    }

    fn running_server(&mut self, u: &mut Ui, v: Rect, i: &Instance, s: View) {
        let t = u.theme;
        let (x, w) = (v.x + 12.0, v.w - 24.0);
        let mut y = v.y;
        let words = match s.phase {
            ServerPhase::Starting => "Starting the server".to_string(),
            ServerPhase::Stopping => "Saving the world and stopping".to_string(),
            _ => tf!("Running, {0} online", count(s.players.len() as u64, "player")),
        };
        let sw = u.button_width("Stop", false, false);
        let pw = u.button_width("Play on it", true, false);
        u.text(&words, x, y + 4.0, w - sw - pw - 16.0, 17.0, true, t.ink);
        if s.memory > 0 {
            u.text(&tf!("{0} MB of memory in use", s.memory >> 20), x, y + 28.0, w - sw - pw - 16.0, 13.0, false, t.soft);
        }
        if u.button("stop server", r(x + w - sw, y + 2.0, sw, 40.0), Kind::Danger, None, "Stop", "Save the world and stop the server", s.phase != ServerPhase::Stopping) {
            if let Some((_, server)) = &self.friends.server {
                server.stop();
            }
        }
        if s.phase == ServerPhase::Running && self.play_button(u, "join own", r(x + w - sw - pw - 8.0, y + 2.0, pw, 40.0), "play", "Play on it", Some(i)) {
            self.start(&i.id, Some(format!("127.0.0.1:{}", s.port)));
        }
        y += 54.0;
        let lan = self.friends.lan.clone().map(|ip| format!("{ip}:{}", s.port));
        match &lan {
            Some(a) => y = self.address_row(u, "copy lan", x, y, w, "Same Wi-Fi", a),
            None => y += u.block("This PC isn't on a network, so friends can't reach it over Wi-Fi.", x, y, w, 14.0, false, t.bad) + 8.0,
        }
        if let Some(d) = &s.domain {
            y = self.address_row(u, "copy domain", x, y, w, "Internet", d);
        }
        let who = if s.players.is_empty() { "If Windows asks about Java and the firewall, allow private networks, or friends can't join.".to_string() } else { tf!("Online: {0}", s.players.join(", ")) };
        y += u.block(&who, x, y, w, 13.0, false, t.soft) + 8.0;
        if !s.left_out.is_empty() {
            y += self.left_out(u, x, y, w, &s.left_out);
        }
        let invite = s.domain.clone().or(lan);
        let bw = u.button_width("Copy invite code", true, false);
        if u.button("copy invite", r(x, y, bw, 40.0), Kind::Quiet, Some("copy"), "Copy invite code", "A code that sets up the same game for a friend and joins", invite.is_some() && s.phase == ServerPhase::Running) {
            self.copy_invite(i, invite.unwrap_or_default());
        }
        y += 50.0;
        self.console(u, r(x, y, w, (v.y + v.h - y - 52.0).max(40.0)), &s.lines);
        let cy = v.y + v.h - 44.0;
        let enter = u.field("server command", r(x, cy, w - 86.0, 40.0), &mut self.friends.command, "Command, such as whitelist add Steve", None);
        let ok = !self.friends.command.text.trim().is_empty();
        if (u.button("send command", r(x + w - 78.0, cy, 78.0, 40.0), Kind::Quiet, None, "Send", "", ok) || enter) && ok {
            if let Some((_, server)) = &self.friends.server {
                server.send(self.friends.command.text.trim().trim_start_matches('/'));
            }
            self.friends.command.set("");
        }
    }

    fn address_row(&mut self, u: &mut Ui, key: &str, x: f32, y: f32, w: f32, what: &str, a: &str) -> f32 {
        let t = u.theme;
        u.fill(r(x, y, w, 44.0), 13.0, t.sunk);
        u.text(what, x + 14.0, y + 13.0, 100.0, 13.0, false, t.soft);
        u.text(a, x + 112.0, y + 11.0, w - 164.0, 15.0, true, t.ink);
        if u.button(key, r(x + w - 42.0, y + 3.0, 38.0, 38.0), Kind::Ghost, Some("copy"), "", &tf!("Copy the address {0}", a), true) {
            let ok = win::copy(a);
            self.say(if ok { tf!("Copied {0}", a) } else { "Another program is using the clipboard. Try again.".into() });
        }
        y + 52.0
    }

    fn left_out(&mut self, u: &mut Ui, x: f32, y: f32, w: f32, names: &[String]) -> f32 {
        let t = u.theme;
        let more = names.len().saturating_sub(3);
        let mut list = names.iter().take(3).map(|n| n.trim_end_matches(".jar")).collect::<Vec<_>>().join(", ");
        if more > 0 {
            list += &tf!(" and {0} more", more);
        }
        u.block(&tf!("Left out of the server, as they only work on screen: {0}", list), x, y, w, 13.0, false, t.soft) + 8.0
    }

    fn console(&mut self, u: &mut Ui, view: Rect, lines: &[String]) {
        let t = u.theme;
        u.fill(view, 15.0, t.sunk);
        let inner = r(view.x + 14.0, view.y + 8.0, view.w - 20.0, view.h - 16.0);
        const ROW: f32 = 19.0;
        let end = (lines.len() as f32 * ROW - inner.h).max(0.0);
        // New lines are followed; scrolling up stays put until more arrive.
        let mark = lines.len() + lines.last().map_or(0, |l| l.len() * 1000);
        if self.friends.seen != mark {
            self.friends.seen = mark;
            u.scroll_to("console", end);
        }
        let off = u.scroll("console", inner, lines.len() as f32 * ROW);
        let before = inner;
        u.clip_to(Some(before));
        for (n, l) in lines.iter().enumerate().skip((off / ROW) as usize).take((inner.h / ROW) as usize + 2) {
            let bad = l.contains("ERROR") || l.contains("FATAL") || l.contains("Exception") || l.starts_with("Caused by");
            u.text(l, inner.x, inner.y + n as f32 * ROW - off, inner.w - 12.0, 13.0, false, if bad { t.bad } else { t.ink });
        }
        u.clip_to(None);
    }

    fn no_server(&mut self, u: &mut Ui, v: Rect, i: &Instance, last: Option<View>) {
        let t = u.theme;
        let height = u.last_height("friends height");
        let off = u.scroll("friends", v, height);
        u.clip_to(Some(v));
        let (x, w) = (v.x + 12.0, v.w - 24.0);
        let top = v.y - off;
        let mut y = top;
        if let Some(s) = last.as_ref().filter(|s| s.error.is_some()) {
            let e = s.error.clone().unwrap_or_default();
            let h = u.block_height(&e, w - 32.0, 15.0, true) + 24.0;
            u.fill(r(x, y, w, h), 15.0, t.sunk);
            u.block(&e, x + 16.0, y + 12.0, w - 32.0, 15.0, true, t.bad);
            y += h + 8.0;
            let tail: Vec<&String> = s.lines.iter().rev().take(6).rev().collect();
            if !tail.is_empty() {
                u.fill(r(x, y, w, tail.len() as f32 * 19.0 + 16.0), 15.0, t.sunk);
                for (n, l) in tail.iter().enumerate() {
                    u.text(l, x + 14.0, y + 8.0 + n as f32 * 19.0, w - 28.0, 13.0, false, t.ink);
                }
                y += tail.len() as f32 * 19.0 + 28.0;
            }
        }
        u.text("On the same Wi-Fi", x, y, w, 17.0, true, t.ink);
        y += 28.0;
        let mut about = "Overgrove runs Minecraft's server for this instance on your PC, with its own world. Your saves are never changed.".to_string();
        if i.loader == Loader::Horizon {
            about += " The server is plain Minecraft: Horizon and its mods stay on your side.";
        }
        y += u.block(&about, x, y, w, 14.0, false, t.soft) + 14.0;
        if self.busy(&job_key(&i.id)) {
            // The card at the bottom has the steps, the bar and Cancel.
            y += u.block("Getting the server ready. It starts by itself when everything is here.", x, y, w, 15.0, true, t.ink) + 14.0;
        } else {
            y = self.setup(u, x, y, w, i);
        }
        y += 14.0;
        y = self.internet(u, x, y, w, i);
        u.clip_to(None);
        u.set_height("friends height", y - top + 12.0);
    }

    /// Its key is one that holds a new start of the server, so the world can't change under the copy.
    fn world_back(&mut self, i: &Instance) {
        if self.hosting(&i.id) || self.jobs.list.iter().any(|j| j.key.starts_with("host ")) {
            return;
        }
        let (game, dir, name) = (self.store.game_dir(&i.id), server_dir(&self.store.root, &i.id), format!("{} server", i.name));
        let me = self.accounts.current().map(|a| a.id.clone()).unwrap_or_default();
        let id = i.id.clone();
        self.job(&format!("host back {id}"), "Copying the server's world", move |_| {
            world_back(&game, &dir, &name, |world, name| {
                // An unreadable level.dat is copied as it is.
                let _ = crate::saves::from_server(world, name, &me);
            })
        }, move |a, name| {
            if a.friends.of == id {
                a.friends.saves.push(name.clone());
            }
            a.read_worlds();
            a.say(tf!("The server's world is in your worlds as \"{0}\".", name));
        });
    }
    /// World, licence and Start.
    fn setup(&mut self, u: &mut Ui, x: f32, mut y: f32, w: f32, i: &Instance) -> f32 {
        let t = u.theme;
        let has = self.friends.has_world;
        let chosen = self.friends.world.clone().unwrap_or(if has { WorldChoice::Keep } else { WorldChoice::New });
        let mut chips = vec![];
        if has {
            chips.push(("The server's world".to_string(), WorldChoice::Keep));
        }
        chips.push(("A new world".to_string(), WorldChoice::New));
        chips.extend(self.friends.saves.iter().map(|s| (tf!("Copy of {0}", s), WorldChoice::Copy(s.clone()))));
        let mut bx = x;
        for (name, choice) in chips {
            let bw = (u.measure(&name, 15.0, true) + 24.0).min(w);
            if bx + bw > x + w {
                (bx, y) = (x, y + 42.0);
            }
            if self.choice(u, &name, r(bx, y, bw, 38.0), chosen == choice) {
                self.friends.world = Some(choice);
            }
            bx += bw + 4.0;
        }
        y += 46.0;
        if has && chosen != WorldChoice::Keep {
            y += u.block("The server's present world is kept beside the new one.", x, y, w, 13.0, false, t.soft) + 8.0;
        }
        if has && chosen == WorldChoice::Keep {
            let words = "Copy it to my worlds";
            let bw = u.button_width(words, true, false);
            if u.button("world back", r(x, y, bw, 40.0), Kind::Quiet, Some("copy"), words, "Adds the server's world to this instance's worlds, beside the ones you have", true) {
                self.world_back(i);
            }
            y += 52.0;
        }
        let accepted = eula_accepted(&self.store.root, &i.id);
        if !accepted {
            y += u.block(&tf!("Running a server means agreeing to Minecraft's EULA ({0}). Read it, then accept it yourself.", EULA_LINK), x, y, w, 14.0, false, t.ink) + 8.0;
            let a = u.button_width("Read the EULA", false, false);
            let b = u.button_width("I accept the EULA", true, false);
            if u.button("read eula", r(x, y, a, 40.0), Kind::Quiet, None, "Read the EULA", EULA_LINK, true) {
                win::browse(EULA_LINK);
            }
            if u.button("accept eula", r(x + a + 8.0, y, b, 40.0), Kind::Quiet, Some("check"), "I accept the EULA", "", true) {
                if let Err(e) = accept_eula(&self.store.root, &i.id) {
                    self.say(e);
                }
            }
            y += 50.0;
        }
        let bw = u.button_width("Start server", true, false);
        if self.full_button(u, "start server", r(x, y, bw, 44.0), Kind::Primary, Some("play"), "Start server", "", accepted, "Hosting for friends") {
            self.host(i);
        }
        y + 52.0
    }

    /// e4mc, and an invite code for an address the player already has.
    fn internet(&mut self, u: &mut Ui, x: f32, mut y: f32, w: f32, i: &Instance) -> f32 {
        let t = u.theme;
        u.text("Over the internet", x, y, w, 17.0, true, t.ink);
        y += 28.0;
        let installed = self.items.iter().any(|m| m.project == E4MC && !m.off);
        let words = match self.e4mc_lack(i) {
            Some(why) => why,
            None if installed => "e4mc is added. Friends connect through e4mc's service, not Overgrove's. The address appears here once your server runs, or in the game's chat when you open a world to LAN.".to_string(),
            None => "The free e4mc mod gives your game an internet address, with no router settings. Friends then connect through e4mc's service, not Overgrove's. Anyone with the address can try to join.".to_string(),
        };
        y += u.block(&words, x, y, w, 14.0, false, t.soft) + 10.0;
        if !installed && self.friends.e4mc == Some(true) {
            let bw = u.button_width("Add e4mc", true, false);
            if self.full_button(u, "add e4mc", r(x, y, bw, 40.0), Kind::Quiet, Some("plus"), "Add e4mc", "", true, "Hosting for friends") {
                self.install(What::Mod, E4MC, "e4mc", None);
            }
            y += 50.0;
        }
        let bw = u.button_width("Play with friends", true, false);
        if u.button("tab party", r(x, y, bw, 40.0), Kind::Quiet, Some("friends"), "Play with friends", "Play your own world and send friends a code", true) {
            self.open_party(&i.id);
        }
        y += 50.0;
        y += u.block("Already have an address? Paste it to make an invite code.", x, y + 4.0, w, 14.0, false, t.soft) + 12.0;
        let bw = u.button_width("Copy invite code", true, false);
        u.field("invite address", r(x, y, w - bw - 8.0, 40.0), &mut self.friends.address, "Address, such as name.e4mc.link", None);
        let a = address(&self.friends.address.text);
        if self.full_button(u, "copy invite", r(x + w - bw, y, bw, 40.0), Kind::Quiet, Some("copy"), "Copy invite code", "", a.is_some(), "Hosting for friends") {
            self.copy_invite(i, a.unwrap_or_default());
        }
        y + 46.0
    }

    fn copy_invite(&mut self, i: &Instance, a: String) {
        let invite = Invite::of(i, &self.items, a);
        self.copy_code(&invite);
    }

    fn copy_code(&mut self, invite: &Invite) {
        let ok = win::copy(&invite.code());
        self.say(match (ok, invite.x.len()) {
            (false, _) => "Another program is using the clipboard. Try again.".into(),
            (_, 0) => "Invite copied. Your friend chooses Play with friends, then Join with a code.".into(),
            (_, n) => tf!("Invite copied. It names {0} that Modrinth doesn't have; send those yourself.", count(n as u64, "mod")),
        });
    }

    /* ---------- play with friends ---------- */

    /// Why e4mc can't give this instance an address.
    fn e4mc_lack(&self, i: &Instance) -> Option<String> {
        let ours = self.items_of == i.id;
        let has = |off: bool| ours && self.items.iter().any(|m| m.project == E4MC && m.off == off);
        match i.loader {
            Loader::Vanilla => Some("This instance has no mod loader. e4mc needs Fabric, Quilt, Forge or NeoForge.".into()),
            Loader::Horizon | Loader::Bedrock => Some("This instance can't use e4mc. Choose another one, or run a server in its Friends tab.".into()),
            _ if has(false) => None,
            _ if has(true) => Some("e4mc is turned off. Turn it on in this instance's mods.".into()),
            _ if self.friends.e4mc == Some(false) => Some(tf!("e4mc has no build for Minecraft {0} with {1} yet.", i.version, i.loader.label())),
            _ => None,
        }
    }

    pub(super) fn open_party(&mut self, id: &str) {
        self.select(id);
        let Some(i) = self.current().cloned() else { return };
        if self.items_of != i.id {
            self.reload_items();
        }
        let saves = self.store.game_dir(&i.id).join("saves");
        let mut worlds: Vec<(Option<SystemTime>, String)> = std::fs::read_dir(saves).into_iter().flatten().flatten().filter_map(|e| Some((e.path().join("level.dat").metadata().ok()?.modified().ok(), e.file_name().into_string().ok()?))).filter(|w| !w.1.starts_with(".overgrove-")).collect();
        worlds.sort_by(|a, b| b.0.cmp(&a.0));
        let mine = self.pals_on() || self.has_pals() && self.pals_news();
        let p = &mut self.friends.party;
        p.worlds = worlds.into_iter().take(8).map(|w| w.1).collect();
        p.world = p.world.take().filter(|w| p.of == i.id && p.worlds.contains(w)).or_else(|| p.worlds.first().cloned());
        p.of = i.id.clone();
        p.join = false;
        p.mine = mine;
        p.code.set("");
        p.offered = Some(win::clipboard().trim().to_string()).filter(|c| Invite::read(c).is_ok());
        self.ask_e4mc(&i);
        self.open(Sheet::Friends);
    }

    /// The same, with this world chosen.
    pub(super) fn party_in(&mut self, id: &str, world: &str) {
        (self.friends.party.of, self.friends.party.world) = (id.into(), Some(world.into()));
        self.open_party(id);
        self.friends.party.mine = false;
    }

    fn invite_press(&mut self, id: String) {
        if !self.may("Hosting for friends") {
            return;
        }
        if self.running(&id) {
            return self.follow(id);
        }
        if self.launch.is_some() {
            return self.say("Close the other game first.");
        }
        if self.items.iter().any(|m| m.project == E4MC && !m.off) {
            return self.party_start(id);
        }
        let Some(i) = self.current().cloned() else { return };
        let (place, on) = (self.place(&i), id.clone());
        self.job("party e4mc", "Adding e4mc", move |tick| place.install(What::Mod, E4MC, None, None, tick), move |a, _| {
            a.reload_items();
            // Closing the sheet while it was added means not now.
            if a.sheet == Some(Sheet::Friends) {
                a.party_start(id);
            }
        });
        self.jobs.works_on("party e4mc", &on);
    }

    /// Starts the game straight into the chosen world, and watches its log for the address.
    fn party_start(&mut self, id: String) {
        let join = self.friends.party.world.as_ref().map(|w| format!("world:{w}"));
        self.start(&id, join);
        if self.running(&id) {
            self.follow(id);
            self.open(Sheet::Friends);
        }
    }

    fn follow(&mut self, id: String) {
        if self.friends.party.live.as_ref().is_none_or(|l| l.id != id) {
            let began = if self.playing_id == id { UNIX_EPOCH + Duration::from_secs(self.launch_started) } else { UNIX_EPOCH };
            self.friends.party.live = Some(Live { id, began, looked: Instant::now(), log: Default::default(), invite: None });
        }
    }

    fn watch_party(&mut self) {
        let Some(live) = &self.friends.party.live else { return };
        if live.looked.elapsed() < Duration::from_secs(1) || self.friends.demo_party {
            return;
        }
        let (id, began) = (live.id.clone(), live.began);
        if !self.running(&id) {
            self.friends.party.live = None;
            return;
        }
        let paths = [self.store.game_dir(&id).join("logs").join("latest.log"), self.store.log_path(&id)];
        let log = paths.into_iter().find(|p| p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= began));
        let Some(live) = &mut self.friends.party.live else { return };
        live.looked = Instant::now();
        let Some(log) = log else { return };
        if live.log.0 != log {
            live.log = (log, 0);
        }
        let Some(domain) = new_domain(&live.log.0, &mut live.log.1) else { return };
        let Some(i) = self.store.instances.iter().find(|i| i.id == id) else { return };
        let invite = Invite::of(i, &self.place(i).items(), domain);
        if let Some(live) = self.friends.party.live.as_mut().filter(|l| l.invite.as_ref() != Some(&invite)) {
            live.invite = Some(invite);
            self.say("Your invite code is ready. Copy it in Play with friends.");
            if self.sheet.is_none() {
                (self.friends.party.join, self.friends.party.mine) = (false, false);
                self.open(Sheet::Friends);
            }
        }
    }

    fn fabric_copy(&mut self, i: Instance) {
        let biome = self.free_biome();
        self.job("party copy", &tf!("Copying {0}", i.name), move |tick| {
            let mut s = Store::open();
            let mut n = duplicate(&mut s, &i.id, &format!("{} Fabric", i.name), tick)?;
            (n.biome, n.loader, n.loader_version) = (biome, Loader::Fabric, None);
            s.save_instance(&n)?;
            Ok(n)
        }, |a, n| {
            let id = n.id.clone();
            let shown = a.sheet == Some(Sheet::Friends);
            a.welcome_in(n);
            if shown {
                a.open_party(&id);
            }
        });
        self.jobs.makes_instance("party copy");
    }

    pub(super) fn friends_sheet(&mut self, u: &mut Ui, x: f32, mut y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let mut sides = vec![("Invite friends", false, false), ("Join with a code", true, false)];
        if self.has_pals() {
            sides.insert(0, ("My friends", false, true));
        }
        let part = (iw + 8.0) / sides.len() as f32;
        for (n, (words, join, mine)) in sides.into_iter().enumerate() {
            if self.choice(u, words, r(x + n as f32 * part, y, part - 8.0, 40.0), self.friends.party.mine == mine && (mine || self.friends.party.join == join)) {
                (self.friends.party.join, self.friends.party.mine) = (join, mine);
            }
        }
        y += 54.0;
        if self.friends.party.mine {
            return self.pals_side(u, x, y, iw, foot);
        }
        if self.friends.party.join {
            return self.join_side(u, x, y, iw, foot);
        }
        let Some(i) = self.store.instances.iter().find(|i| i.id == self.friends.party.of).cloned() else { return };
        u.block("Friends connect through e4mc's service, not Overgrove's. Anyone with the address can try to join.", x, foot + 12.0, iw, 13.0, false, t.soft);
        let foot = foot - 52.0;
        if let Some(live) = self.friends.party.live.as_ref().filter(|l| l.id == i.id) {
            match live.invite.clone() {
                Some(invite) => {
                    y += u.block("Send this code to your friends. They choose Play with friends, then Join with a code.", x, y, iw, 15.0, false, t.ink) + 12.0;
                    u.text(&tf!("Joins the server at {0}", invite.a), x, y, iw, 14.0, false, t.soft);
                    y += 26.0;
                    y += u.block("Keep the game open while you play together.", x, y, iw, 14.0, false, t.soft);
                    let _ = y;
                    if u.button("party copy code", r(x, foot - 12.0, iw, 60.0), Kind::Primary, Some("copy"), "Copy invite code", "", true) {
                        self.copy_code(&invite);
                    }
                }
                None => {
                    u.text("In the game", x, y, iw, 17.0, true, t.ink);
                    y += 30.0;
                    for step in ["1. Wait for your world to open.", "2. Press Esc, then Open to LAN.", "3. Come back here. The invite code shows up by itself."] {
                        y += u.block(step, x, y, iw, 15.0, false, t.ink) + 8.0;
                    }
                }
            }
            return;
        }
        u.text(&i.name, x, y, iw, 17.0, true, t.ink);
        u.text(&describe(&i), x, y + 24.0, iw, 14.0, false, t.soft);
        y += 56.0;
        if self.busy("party e4mc") || self.busy("party copy") {
            u.text(if self.busy("party copy") { "Copying the instance" } else { "Adding e4mc" }, x, y, iw, 15.0, true, t.ink);
            return;
        }
        if let Some(why) = self.e4mc_lack(&i) {
            y += u.block(&why, x, y, iw, 15.0, false, t.ink) + 12.0;
            if i.loader == Loader::Vanilla {
                let bw = u.button_width("Make a Fabric copy", true, false);
                if u.button("party fabric", r(x, y, bw, 44.0), Kind::Primary, Some("copy"), "Make a Fabric copy", "This instance stays as it is", true) {
                    self.fabric_copy(i);
                }
            }
            return;
        }
        if self.friends.party.worlds.is_empty() {
            u.block("No worlds here yet. The game starts, and you make one.", x, y, iw, 14.0, false, t.soft);
        } else {
            u.text("World", x, y, iw, 14.0, true, t.ink);
            y += 24.0;
            let mut bx = x;
            for w in self.friends.party.worlds.clone() {
                let bw = (u.measure(&w, 15.0, true) + 28.0).min(iw);
                if bx + bw > x + iw {
                    (bx, y) = (x, y + 42.0);
                }
                if y + 38.0 > foot - 8.0 {
                    break;
                }
                if self.choice(u, &w, r(bx, y, bw, 38.0), self.friends.party.world.as_ref() == Some(&w)) {
                    self.friends.party.world = Some(w.clone());
                }
                bx += bw + 6.0;
            }
        }
        let installed = self.items.iter().any(|m| m.project == E4MC && !m.off);
        let ready = installed || self.friends.e4mc == Some(true);
        let words = if ready { "Start and invite" } else { "Asking Modrinth about e4mc" };
        if self.full_button(u, "party start", r(x, foot, iw, 48.0), Kind::Primary, Some("play"), words, "", ready, "Hosting for friends") {
            self.invite_press(i.id);
        }
    }

    fn join_side(&mut self, u: &mut Ui, x: f32, mut y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        y += u.block("Paste the code your friend sent you.", x, y, iw, 15.0, false, t.ink) + 10.0;
        let enter = u.field("party code", r(x, y, iw, 44.0), &mut self.friends.party.code, "Invite code", None);
        y += 54.0;
        // A box holds less than a long code: the rest comes from the clipboard.
        let code = &mut self.friends.party.code;
        if code.text.len() >= 900 {
            let all = win::clipboard();
            if all.trim().len() > code.text.len() && all.trim().starts_with(code.text.trim()) {
                code.set(all.trim());
            }
        }
        if let Some(c) = self.friends.party.offered.clone().filter(|_| self.friends.party.code.text.is_empty()) {
            let bw = u.button_width("Paste the code you copied", true, false);
            if u.button("party paste", r(x, y, bw, 40.0), Kind::Quiet, Some("copy"), "Paste the code you copied", "", true) {
                self.friends.party.code.set(&c);
            }
        }
        let code = self.friends.party.code.text.trim().to_string();
        if u.button("party join", r(x, foot, iw, 48.0), Kind::Primary, None, "Continue", "", !code.is_empty()) || enter && !code.is_empty() {
            self.read_invite(&code);
        }
    }

    /// A friend's invite was pasted: show what it would make before making anything.
    pub(super) fn read_invite(&mut self, code: &str) {
        match Invite::read(code) {
            Err(e) => self.say(e),
            Ok(invite) => {
                let asked = invite.clone();
                self.friends.invite = Some((invite, None));
                self.friends.reuse = None;
                self.open(Sheet::Invite);
                self.later(move || (look_up(&asked), asked), |a, (found, asked)| {
                    if a.friends.invite.as_ref().is_some_and(|x| x.0 == asked) {
                        a.friends.reuse = found.as_ref().ok().and_then(|f| a.earlier(&asked, &f.versions));
                        if let Some(x) = &mut a.friends.invite {
                            x.1 = Some(found);
                        }
                    }
                });
            }
        }
    }

    pub(super) fn invite_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let Some((i, found)) = self.friends.invite.clone() else { return };
        u.text(&i.n, x, y, iw, 17.0, true, t.ink);
        let loader = if i.l == Loader::Vanilla { "no mods".to_string() } else { format!("{} {}", i.l.label(), i.lv.as_deref().unwrap_or_default()) };
        u.text(&tf!("Minecraft {0}, {1}", i.mc, loader.trim()), x, y + 26.0, iw, 14.0, false, t.soft);
        u.text(&tf!("Joins the server at {0}", i.a), x, y + 46.0, iw, 14.0, false, t.soft);
        let view = r(x, y + 76.0, iw, foot - y - 118.0);
        let ready = match &found {
            None => {
                u.text("Asking Modrinth about the mods", view.x, view.y, iw, 14.0, false, t.soft);
                None
            }
            Some(Err(e)) => {
                u.block(e, view.x, view.y, iw, 14.0, false, t.bad);
                None
            }
            Some(Ok(f)) => {
                let mut rows: Vec<(String, bool)> = f.missing.iter().map(|m| (tf!("Missing, not from Modrinth or changed: {0}", m), true)).collect();
                rows.extend(f.mods.iter().map(|m| (m.clone(), false)));
                if rows.is_empty() {
                    rows.push(("No mods to download.".into(), false));
                }
                u.fill(view, 15.0, t.sunk);
                let inner = r(view.x + 14.0, view.y + 10.0, view.w - 20.0, view.h - 20.0);
                let off = u.scroll("invite mods", inner, rows.len() as f32 * 22.0);
                u.clip_to(Some(inner));
                for (n, (row, bad)) in rows.iter().enumerate() {
                    u.text(row, inner.x, inner.y + n as f32 * 22.0 - off, inner.w, 14.0, false, if *bad { t.bad } else { t.ink });
                }
                u.clip_to(None);
                Some(f.versions.clone())
            }
        };
        u.text("Only join people you know.", x, foot - 30.0, iw, 13.0, false, t.soft);
        if u.button("join invite", r(x, foot, iw, 48.0), Kind::Primary, None, if self.friends.reuse.is_some() { "Join" } else { "Create it and join" }, "", ready.is_some()) && self.may("Joining a friend's server") {
            self.join_invite(i, ready.unwrap_or_default());
        }
    }

    /// An instance set up from an earlier code of the same name that still has all this one asks for.
    fn earlier(&self, i: &Invite, versions: &[String]) -> Option<String> {
        let fits = |x: &&Instance| {
            x.version == i.mc && x.loader == i.l && (i.lv.is_none() || x.loader_version == i.lv) && {
                let items = self.place(x).items();
                i.m.iter().filter(|m| versions.contains(&m.1)).all(|m| items.iter().any(|t| t.project == m.0 && t.version == m.1 && !t.off))
            }
        };
        let saved = self.store.settings.servers.iter().filter(|s| s.name == i.n);
        saved.filter_map(|s| self.store.instances.iter().find(|x| x.id == s.instance)).find(fits).map(|x| x.id.clone())
    }

    /// The friend's address replaces the one from before, and the game goes there.
    fn join_at(&mut self, id: String, name: String, address: String) {
        self.store.settings.servers.retain(|s| s.instance != id || s.name != name && s.address != address);
        self.store.settings.servers.insert(0, Server { name, address: address.clone(), instance: id.clone() });
        self.save();
        self.start(&id, Some(address));
    }

    fn join_invite(&mut self, i: Invite, versions: Vec<String>) {
        self.sheet = None;
        self.friends.invite = None;
        if let Some(id) = self.friends.reuse.take() {
            return self.join_at(id, i.n, i.a);
        }
        let biome = self.free_biome();
        let shared = Shared::of_mods(i.n.clone(), i.mc, i.l, i.lv, &versions);
        self.job("from invite", "Setting up your friend's game", move |tick| shared.build(&mut Store::open(), biome, &place_of, tick), move |a, (made, gone)| {
            let id = made.id.clone();
            a.welcome_in(made);
            if gone > 0 {
                a.say(tf!("{0} couldn't be downloaded, so the server may not let you in.", count(gone as u64, "mod")));
            }
            a.join_at(id, i.n.clone(), i.a.clone());
        });
        self.jobs.makes_instance("from invite");
    }

    /// Test pictures: what a server or an invite would look like, without either.
    pub(super) fn friends_demo(&mut self, what: &str) {
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let log = ["[12:00:01] [Server thread/INFO]: Starting minecraft server version 1.21.1", "[12:00:04] [Server thread/INFO]: Preparing level \"world\"", "[12:00:09] [Server thread/INFO]: Done (5.2s)! For help, type \"help\"", "[12:01:10] [Server thread/INFO]: Alex joined the game", "[12:01:30] [Server thread/INFO]: Steve joined the game", "[12:02:02] [Server thread/INFO]: <Alex> nice island"];
        let base = View { port: 25565, lines: lines(&log), memory: 812 << 20, ..Default::default() };
        self.friends.lan = Some("192.168.1.23".into());
        match what {
            "starting" => self.friends.demo = Some(View { phase: ServerPhase::Starting, lines: lines(&log[..2]), ..base }),
            "running" => self.friends.demo = Some(View { phase: ServerPhase::Running, players: lines(&["Alex", "Steve"]), domain: Some("brave-fox.eu.e4mc.link".into()), left_out: lines(&["sodium.jar", "iris.jar"]), ..base }),
            "error" => self.friends.demo = Some(View { phase: ServerPhase::Stopped, error: Some("The server ran out of memory. Give the instance more in Options.".into()), lines: lines(&["[12:05:00] [Server thread/ERROR]: Encountered an unexpected exception", "java.lang.OutOfMemoryError: Java heap space"]), ..base }),
            "party" | "steps" | "code" | "joinside" => {
                let id = self.store.settings.selected.clone();
                self.open_party(&id);
                self.friends.demo_party = true;
                self.friends.party.join = what == "joinside";
                if what == "steps" || what == "code" {
                    let a = "brave-fox.eu.e4mc.link".into();
                    let invite = self.current().filter(|_| what == "code").map(|i| Invite::of(i, &self.items, a));
                    self.friends.party.live = Some(Live { id, began: UNIX_EPOCH, looked: Instant::now(), log: Default::default(), invite });
                }
            }
            "close" => {
                self.open(Sheet::Hosting);
            }
            "invite" => {
                let i = Invite { v: 1, n: "Alex's island".into(), mc: "1.21.1".into(), l: Loader::Fabric, lv: Some("0.16.9".into()), a: "brave-fox.eu.e4mc.link".into(), m: vec![], x: vec![] };
                let f = Found { mods: lines(&["Fabric API", "Lithium", "Farmer's Delight", "Waystones", "Jade", "Xaero's Minimap"]), versions: vec![], missing: lines(&["My own mod"]) };
                self.friends.invite = Some((i, Some(Ok(f))));
                self.open(Sheet::Invite);
            }
            _ => self.tab(manage::Tab::Friends),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invite() -> Invite {
        Invite { v: 1, n: "Ours".into(), mc: "1.21.1".into(), l: Loader::Fabric, lv: Some("0.16.9".into()), a: "192.168.1.5:25565".into(), m: vec![("P7dR8mSH".into(), "abcdEF12".into(), "0123456789ab".into())], x: vec!["Own".into()] }
    }

    #[test]
    fn the_address_is_found_as_the_log_grows() {
        let log = std::env::temp_dir().join(format!("overgrove-party-{}.log", std::process::id()));
        std::fs::write(&log, "[1] [x/INFO]: Loading\n[1] [x/INFO]: Domain assig").unwrap();
        let mut at = 0;
        assert_eq!(new_domain(&log, &mut at), None);
        std::fs::write(&log, "[1] [x/INFO]: Loading\n[1] [x/INFO]: Domain assigned: a.e4mc.link\r\n").unwrap();
        assert_eq!(new_domain(&log, &mut at).as_deref(), Some("a.e4mc.link"));
        assert_eq!(new_domain(&log, &mut at), None);
        let _ = std::fs::remove_file(&log);
    }

    #[test]
    fn an_invite_reads_back_and_refuses_the_rest() {
        assert_eq!(Invite::read(&invite().code()).unwrap(), invite());
        type Change = fn(&mut Invite);
        let wrong: [Change; 9] = [
            |i| i.v = 2,
            |i| i.mc = "..\\x".into(),
            |i| i.lv = Some("1/2".into()),
            |i| i.a = "-Xmx1G.x".into(),
            |i| i.a = "host.example:0".into(),
            |i| i.a = "a.b --demo".into(),
            |i| i.m[0].0 = "../../ab".into(),
            |i| i.m[0].2 = "zz".into(),
            |i| i.m = vec![i.m[0].clone(); 501],
        ];
        for change in wrong {
            let mut i = invite();
            change(&mut i);
            assert!(Invite::read(&i.code()).is_err(), "{i:?}");
        }
        let extra = format!("{CODE}{}", crate::world::letters(br#"{"v":1,"n":"a","mc":"1.21","l":"Vanilla","a":"a.b","jvm":"-x"}"#));
        assert!(Invite::read(&extra).is_err() && Invite::read("OGI1:!!!").is_err() && Invite::read(&format!("{CODE}{}", "A".repeat(50_000))).is_err());
        let mut named = invite();
        named.n = "a\u{202e}b\nc".into();
        assert_eq!(Invite::read(&named.code()).unwrap().n, "abc");
    }
}
