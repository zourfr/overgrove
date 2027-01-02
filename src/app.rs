//! The pages, and what the buttons do.
use crate::lang::tf;
use crate::{chrome, desktop, gfx::Gfx, life::Fall, modrinth::{Item, Place}, party, scene::*, setup, tex, ui::*, win};
use overgrove_core::*;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::Foundation::HWND;

mod bedrock;
mod clienttab;
mod compare;
mod notes;
mod packs;
mod browse;
mod friends;
mod copy;
mod doctor;
mod find;
mod island;
mod timeline;
pub use timeline::picture as backup_picture;
mod trophies;
mod jobs;
mod lists;
mod looks;
mod manage;
mod map;
mod mods;
mod new;
mod optimize;
mod paint;
pub mod photo;
mod picker;
mod progress;
pub mod recap;
mod cloud;
mod settings;
mod pals;
mod shared;
mod welcome;

/// Shown beside the name of an account that isn't a Microsoft one.
const OFFLINE: &str = "Offline profile";
/// What a screen reader says after the name of something locked.
const LOCKED: &str = "Locked: needs a Microsoft account that owns Minecraft";
use looks::*;

/// How much higher everything sits without Windows' title bar.
fn up() -> f32 {
    if chrome::on() { 20.0 } else { 0.0 }
}
pub use mods::place_of;

pub(crate) const PLACES: [(&str, &str); 6] = [("forest", "Forest"), ("cherry", "Cherry"), ("snow", "Snow"), ("desert", "Desert"), ("reef", "Ocean"), ("deep", "Deep dark")];

/// What background threads send back.
pub enum News {
    Textures(Result<(), String>),
    Fetched(f32, u64),
    Versions(Result<Vec<VersionInfo>, String>),
    Ping(String, Ping),
    Do(Box<dyn FnOnce(&mut App) + Send>),
}
/// A list that opened from a button.
struct Menu {
    key: u64,
    from: Rect,
    items: Vec<String>,
    at: usize,
    fresh: bool,
    /// From this item on they need a Microsoft account.
    locked: usize,
}
/// What the live log follows. It is held on to, so the last lines stay readable after the end.
#[derive(Clone)]
enum Watch {
    /// The launch, its instance, and when it began.
    Game(Launch, String, u64),
    Job(std::sync::Arc<jobs::JobState>),
}
#[derive(Clone, PartialEq)]
enum Sheet {
    New,
    Settings,
    Accounts,
    /// The live log of `App::watching`, under this title.
    Console(String),
    /// A mod that looked dangerous.
    Danger,
    /// What the world doctor found.
    Doctor,
    /// A world hosted in turns.
    Shared,
    Optimize,
    Report,
    Import,
    /// Copying the skin of a player, by name.
    Player,
    Server(Option<usize>),
    /// The public server list, and the island gallery.
    PublicServers,
    Gallery,
    Remove(String),
    /// "Sign in to use this": what for, and what its demo button starts instead of any instance that has one.
    Needs(String, Option<(String, Option<String>)>),
    /// A mod was chosen for an instance that cannot run mods yet.
    Loader(crate::modrinth::Kind, String, String),
    /// Mod setups from before each update.
    Earlier,
    /// What the update of `mods.about` changes.
    Changes,
    List(Option<usize>),
    Versions,
    /// Another Minecraft version for the chosen instance.
    Version(String),
    /// The search for the mod that breaks the game.
    Hunt,
    /// Your time in Minecraft.
    Recap,
    /// A friend's invite, before anything is made.
    Invite,
    /// Closing while a server runs.
    Hosting,
    /// Worlds and settings from this instance to another.
    Copy(String),
    /// A downloaded add-on, before it goes into Bedrock.
    AddOn(PathBuf),
    /// Play with friends: invite them, or join with their code.
    Friends,
    /// What's new in this version.
    News,
    /// What differs between two instances' settings.
    Compare,
    /// The client's last start crashed: the instance, and what to join.
    SafeStart(String, Option<String>),
}
struct Skin {
    key: String,
    name: String,
    slim: bool,
}
struct RunningInstance {
    id: String,
    name: String,
    launch: Launch,
    started: u64,
    since: Option<Instant>,
}

pub struct App {
    notes: notes::Notes,
    compare: compare::Compare,
    client: clienttab::State,
    finder: Option<Box<find::Find>>,
    copy: copy::Pick,
    bedrock: bedrock::State,
    pub store: Store,
    pub scene: Scene,
    pub textures: bool,
    /// More of the game's pictures arrived than were there at the start.
    pub new_textures: bool,
    /// Where the picture of the recap should go.
    pub card_to: Option<PathBuf>,
    /// Cloud folders found on this PC, once Settings has asked for them.
    cloud_places: Option<Vec<(&'static str, PathBuf)>>,
    /// Why the last copy to the cloud folder did not arrive.
    cloud_problem: Option<String>,
    /// The recap shows a year: which, and its page.
    year: Option<(u32, usize)>,
    /// Where the pages of a year are being saved.
    year_to: Option<PathBuf>,
    /// The year to offer on Home, this once.
    year_offer: Option<u32>,
    pub quit: bool,
    hwnd: HWND,
    tex_dir: PathBuf,
    tx: mpsc::Sender<News>,
    rx: mpsc::Receiver<News>,
    waiting: Option<String>, // why there is no scenery yet
    versions: Option<Result<Vec<VersionInfo>, String>>,
    pings: HashMap<String, Ping>,
    pinged: Option<Instant>,
    skins: Vec<Skin>,
    trying: Option<String>,
    launch: Option<Launch>,
    playing: String,
    playing_id: String,
    /// Who plays, when it isn't a Microsoft account.
    playing_as: String,
    since: Option<Instant>,
    background_runs: Vec<RunningInstance>,
    shared: shared::Shared,
    pals: pals::Pals,
    recorded: bool,
    note: Option<(String, Option<String>)>, // words, and the instance whose log explains them
    note_shown: (String, Option<String>),
    photo: Option<Box<photo::Photo>>,
    /// The window's height in the interface's own units.
    photo_height: f32,
    /// Seconds until the notice leaves by itself.
    note_left: f32,
    sheet: Option<Sheet>,
    sheet_shown: Option<Sheet>,
    sheet_fresh: bool,
    find: Field,
    name: Field,
    address: Field,
    version: Option<String>,
    loader: Loader,
    drag: Option<f32>,
    menu: Option<Menu>,
    picked: Option<(u64, usize)>,
    jobs: jobs::Jobs,
    browse: browse::Browse,
    /// What the chosen instance holds: mods, packs, shaders.
    items: Vec<Item>,
    items_of: String,
    friends: friends::Friends,
    proxy_form: settings::ProxyForm,
    manage: manage::Manage,
    mods: mods::Mods,
    fresh: new::New,
    accounts: Accounts,
    signin: Option<SignIn>,
    capes: Option<Result<Vec<Cape>, String>>,
    part: settings::Part,
    offline: Field,
    what: Field,
    report_log: String,
    with_log: bool,
    newer: Option<crate::update::Newer>,
    /// For the test script: the window button to show as pointed at.
    window_button: u32,
    outfits: Vec<Outfit>,
    rail: Rail,
    /// The Downloads folder being watched for a new skin, what was in it, since when, and the last look.
    downloads: Option<(PathBuf, Vec<PathBuf>, Instant, Instant)>,
    editor: Option<paint::Editor>,
    /// The skin on the player in the scene, and the one asked for: between them the curtain falls.
    shown: Option<(String, bool)>,
    wanted: (String, bool),
    welcome: Option<welcome::Welcome>,
    fetching: bool,
    fetched: f32,
    fetched_size: u64,
    bars: progress::Bars,
    discord: Option<Discord>,
    told: bool,
    default_jvm: Field,
    accent: picker::Picker,
    recent_worlds: Vec<(String, u64)>,
    recent_worlds_of: String,
    realms: Vec<Realm>,
    /// The account they were asked for, and when.
    realms_of: Option<(String, Instant)>,
    group_filter: String,
    island_editor: Option<island::IslandEditor>,
    /// The public list or gallery that is open.
    listing: Option<Box<lists::Open>>,
    map: Option<Box<map::Map>>,
    custom_islands: HashMap<String, crate::world::IslandFile>,
    /// Whose island was last looked for on the disk, and when.
    island_seen: (String, Instant),
    /// No world in this picture: Performance mode, or it isn't ready yet.
    pub bare: bool,
    case: trophies::Case,
    last_input: Instant,
    launcher_since: u64,
    last_presence: Option<(String, String)>,
    minimized_for_launch: bool,
    launch_started: u64,
    /// What the taskbar list shows, and when it was last compared.
    taskbar: (Vec<(String, desktop::Ask)>, Instant),
    watching: Option<Watch>,
    console_lines: Vec<String>,
    console_poll: Instant,
    console_cpu: (u64, Instant, f32),
    /// The log is scrolled to its end, and stays there as it grows.
    console_end: bool,
    last_update_check: Instant,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
fn ago(t: u64) -> String {
    let s = now().saturating_sub(t);
    match s {
        _ if t == 0 => "Not played yet".into(),
        0..=3599 => "Played just now".into(),
        3600..=86399 => tf!("Played {0} ago", count(s / 3600, "hour")),
        _ => tf!("Played {0} ago", count(s / 86400, "day")),
    }
}
fn count(n: u64, one: &str) -> String {
    if n == 1 { crate::lang::fill(&format!("1 {one}"), &[]) } else { crate::lang::fill(&format!("{{0}} {one}s"), &[&n]) }
}
fn thousands(n: u32) -> String {
    let s = n.to_string();
    s.char_indices().flat_map(|(i, c)| (i > 0 && (s.len() - i) % 3 == 0).then_some(',').into_iter().chain([c])).collect()
}
fn describe(i: &Instance) -> String {
    if i.loader == Loader::Bedrock {
        let edition = if i.version == "Release" { "Bedrock" } else { "Bedrock Preview" };
        return i.loader_version.as_ref().map_or(edition.into(), |v| format!("{edition} {v}"));
    }
    format!("{} {}", i.loader.label(), i.version)
}
fn lower(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
}

/// The one Minecraft version a server names, as in "Paper 1.20.4". None for lists and ranges: "Requires MC 1.8 / 1.21".
fn only_version(text: &str) -> Option<&str> {
    let mut found = text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).filter(|w| w.contains('.') && w.split('.').all(|p| p.parse::<u32>().is_ok()));
    let one = found.next()?;
    (found.next().is_none() && !text.contains(['-', '+', '/', ','])).then_some(one)
}
#[cfg(test)]
#[test]
fn a_range_of_versions_is_no_warning() {
    assert_eq!((only_version("Paper 1.20.4"), only_version("26.4.1")), (Some("1.20.4"), Some("26.4.1")));
    for t in ["Requires MC 1.8 / 1.21", "Velocity 1.7.2-26.4", "BungeeCord 1.8.x", "Fun server", ""] {
        assert_eq!(only_version(t), None, "{t}");
    }
}

impl App {
    pub fn new(hwnd: HWND, mut store: Store, dev_tex: Option<PathBuf>) -> App {
        store.instances.sort_by_key(|i| std::cmp::Reverse(i.last_played));
        if !store.instances.iter().any(|i| i.id == store.settings.selected) {
            store.settings.selected = store.instances.first().map_or(String::new(), |i| i.id.clone());
        }
        let biome = store.instances.iter().find(|i| i.id == store.settings.selected).map_or("forest".to_string(), |i| i.biome.clone());
        let tex_dir = dev_tex.unwrap_or_else(|| store.root.join("textures"));
        overgrove_core::proxy::set(&store.settings.proxy);
        let (tx, rx) = mpsc::channel();
        let mut default_jvm = Field::default();
        default_jvm.set(&store.settings.default_jvm_args);
        let mut accent = picker::Picker::new([0.38, 0.75, 0.48]);
        if let Some(c) = crate::ui::colour(&store.settings.accent) {
            accent.set(c);
        }
        let notes = notes::Notes::open(&store.root, !store.instances.is_empty());
        let mut a = App {
            notes, client: Default::default(), compare: Default::default(),
            scene: Scene::new(if biome.is_empty() { "forest" } else { &biome }, store.settings.motion),
            textures: false, new_textures: false, card_to: None, cloud_places: None, cloud_problem: None, year: None, year_to: None, year_offer: None, quit: false, hwnd, tex_dir, tx, rx, waiting: None, versions: None, pings: HashMap::new(), pinged: None, skins: vec![], shown: None, wanted: Default::default(), trying: None, launch: None, playing: String::new(), playing_id: String::new(), playing_as: String::new(), since: None, background_runs: vec![], shared: Default::default(), pals: Default::default(), recorded: true,
            note: None, photo: None, photo_height: 0.0, note_shown: Default::default(), note_left: 0.0, sheet: None, sheet_shown: None, sheet_fresh: false, finder: None, copy: Default::default(), bedrock: Default::default(), find: Field::default(), name: Field::default(), address: Field::default(), version: None, loader: Loader::Vanilla, drag: None, menu: None, picked: None, jobs: Default::default(), browse: Default::default(), items: vec![], items_of: String::new(),
            friends: Default::default(), proxy_form: Default::default(), manage: Default::default(), mods: Default::default(), fresh: Default::default(), accounts: Accounts::open(&store.root), signin: None, capes: None, part: Default::default(), offline: Field::default(), what: Field::default(), report_log: String::new(), with_log: true, newer: None, window_button: 0, outfits: vec![], rail: Default::default(), downloads: None, editor: None, welcome: crate::setup::wanted().then(welcome::Welcome::new), fetching: false, fetched: 0.0, fetched_size: 0, bars: Default::default(), discord: None, told: false,
            default_jvm, accent, recent_worlds: vec![], recent_worlds_of: String::new(), group_filter: String::new(), island_editor: None, listing: None, map: None, custom_islands: HashMap::new(), island_seen: (String::new(), Instant::now()), bare: false, case: Default::default(), last_input: Instant::now(), launcher_since: now(), last_presence: None, minimized_for_launch: false, launch_started: 0, realms: vec![], realms_of: None, taskbar: (vec![], Instant::now()), watching: None, console_lines: vec![], console_poll: Instant::now(), console_cpu: (0, Instant::now(), 0.0), console_end: true, last_update_check: Instant::now(),
            store,
        };
        a.apply_language();
        a.read_outfits();
        a.refresh_recent_worlds();
        for i in a.store.instances.iter_mut().filter(|i| i.loader == Loader::Horizon) {
            i.version = overgrove_core::horizon_fit(&i.version);
        }
        for i in a.store.instances.iter().filter(|i| i.loader == Loader::Horizon) {
            // What can't be moved now is tried again next time.
            let _ = crate::horizon_mods::settle(&place_of(&a.store, i));
        }
        if a.welcome.is_none() {
            a.fetch_textures();
            if a.store.settings.updates {
                a.look_for_update(false);
            }
        } else if a.tex_dir.join("ready").exists() {
            a.scenery();
        }
        // Said once, then forgotten.
        let crash = a.store.root.join("crash.txt");
        if let Ok(c) = std::fs::read_to_string(&crash) {
            let _ = std::fs::remove_file(&crash);
            a.report(Some(c));
        }
        if a.welcome.is_none() {
            a.offer_year();
        }
        a
    }
    /// Loads the chosen language, downloading it the first time. English stays until it is here.
    pub(super) fn apply_language(&mut self) {
        let Some(code) = crate::lang::code(&self.store.settings.language) else { return crate::lang::english() };
        if crate::lang::load(&self.store.root, &code) {
            return;
        }
        let (root, want) = (self.store.root.clone(), code.clone());
        self.later(move || crate::lang::fetch(&root, &want), move |a, got| {
            // Another may have been chosen meanwhile.
            if crate::lang::code(&a.store.settings.language).as_ref() == Some(&code) && (got.is_err() || !crate::lang::load(&a.store.root, &code)) {
                a.say("That language could not be downloaded, so Overgrove stays in English for now.");
            }
        });
    }
    pub fn tex_dir(&self) -> &Path {
        &self.tex_dir
    }
    fn background(&self, f: impl FnOnce() -> News + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
    }
    /// The scenery is Minecraft's own, so it comes from the player's copy, or from Mojang the first time.
    fn fetch_textures(&mut self) {
        if self.tex_dir.join("ready").exists() || self.tex_dir.join("block/dirt.png").exists() {
            self.scenery();
            // Older folders lack the animals and the weather (before 0.1.8) or the minecart (before 0.1.9). The rest of the scenery needn't wait for them.
            if !self.tex_dir.join("entity/minecart/minecart.png").exists() {
                let (root, dir) = (self.store.root.clone(), self.tex_dir.clone());
                self.background(move || {
                    let done = client_jar(&root, None, &|_, _| {}).and_then(|j| tex::extract(&j, &dir)).is_ok();
                    News::Do(Box::new(move |a: &mut App| {
                        a.new_textures = done;
                        // Islands built by the player are made again with the new pictures.
                        a.custom_islands.clear();
                    }))
                });
            }
            return;
        }
        self.fetching = true;
        self.waiting = Some("Fetching Minecraft's textures from Mojang. This happens once.".into());
        let (root, dir) = (self.store.root.clone(), self.tex_dir.clone());
        let tx = self.tx.clone();
        self.fetched = 0.0;
        self.background(move || News::Textures(client_jar(&root, None, &|n, size| { let _ = tx.send(News::Fetched(n, size)); }).and_then(|j| tex::extract(&j, &dir))));
    }
    /// The first download of Minecraft's textures, wherever it is shown.
    fn textures_bar(&mut self, u: &mut Ui, x: f32, y: f32, w: f32) {
        let how = if self.fetched > 0.0 { progress::How::Share(self.fetched) } else { progress::How::Step(0, 1) };
        let mb = |b: f64| b / (1 << 20) as f64;
        let text = tf!(", {0} of {1} MB", format_args!("{:.1}", mb(self.fetched as f64 * self.fetched_size as f64)), format_args!("{:.1}", mb(self.fetched_size as f64)));
        let text = if self.fetched_size > 0 { text } else { String::new() };
        self.progress_bar(u, "textures", "Fetching Minecraft's textures", how, &text, x, y, w);
    }
    fn scenery(&mut self) {
        (self.textures, self.fetching) = (true, false);
        crate::saves::set_textures(&self.tex_dir);
        self.waiting = None;
        self.skins.clear();
        for (folder, slim) in [("wide", false), ("slim", true)] {
            for n in ["steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri"] {
                let key = format!("entity/player/{folder}/{n}");
                // Each default skin once, in the shape its character is known for.
                if slim == matches!(n, "alex" | "efe" | "makena" | "noor") && self.tex_dir.join(format!("{key}.png")).exists() {
                    self.skins.push(Skin { name: n[..1].to_uppercase() + &n[1..], key, slim });
                }
            }
        }
        for f in std::fs::read_dir(self.store.root.join("skins")).into_iter().flatten().flatten() {
            self.add_skin(&f.path());
        }
    }
    fn add_skin(&mut self, p: &Path) -> bool {
        let key = p.to_string_lossy().into_owned();
        let Some(i) = tex::skin(p.parent().unwrap_or(p), &key) else { return false };
        self.skins.retain(|s| s.key != key);
        self.skins.push(Skin { name: p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), slim: tex::is_slim(&i), key });
        true
    }
    pub fn skin(&self) -> String {
        self.trying.clone().unwrap_or_else(|| self.worn())
    }
    fn worn(&self) -> String {
        let s = &self.store.settings;
        looks::allowed(&s.skin, &s.offline_skin, self.accounts.full())
    }
    /// The chosen account, as it is named everywhere.
    fn account_name(&self) -> Option<String> {
        self.accounts.current().map(|a| if a.kind == AccountKind::Offline { format!("{} ({OFFLINE})", a.name) } else { a.name.clone() })
    }
    /// The way into everything that needs a Microsoft account. Without one it says so, and answers false.
    fn may(&mut self, what: &str) -> bool {
        if !self.accounts.full() {
            self.open(Sheet::Needs(what.into(), None));
        }
        self.accounts.full()
    }
    /// A button for something that needs a Microsoft account. Without one it shows a lock, and pressing it says why.
    fn full_button(&mut self, u: &mut Ui, key: &str, b: Rect, kind: Kind, icon: Option<&'static str>, words: &str, tip: &str, enabled: bool, what: &str) -> bool {
        if self.accounts.full() {
            return u.button(key, b, kind, icon, words, tip, enabled);
        }
        let name = format!("{}. {}", crate::lang::t(if words.is_empty() { tip } else { words }), crate::lang::t(LOCKED));
        // A small lock on a corner leaves the button's own icon and words as they are.
        let chosen = u.button(key, b, kind, icon, words, if words.is_empty() { &name } else { tip }, enabled);
        u.named(id(key), &name);
        let t = u.theme;
        u.fill(r(b.x + b.w - 13.0, b.y - 5.0, 20.0, 20.0), 10.0, t.panel);
        u.icon("lock", b.x + b.w - 10.0, b.y - 2.0, 14.0, t.ink);
        chosen && self.may(what)
    }
    /// Horizon's Play button has a lock while its owner isn't signed in.
    fn play_button(&mut self, u: &mut Ui, key: &str, b: Rect, icon: &'static str, words: &str, i: Option<&Instance>) -> bool {
        if i.is_some_and(|i| i.loader == Loader::Horizon) {
            self.full_button(u, key, b, Kind::Primary, Some(icon), words, "", true, "Horizon")
        } else {
            u.button(key, b, Kind::Primary, Some(icon), words, "", true)
        }
    }
    /// An instance whose demo can stand in: the chosen one if it has a demo.
    fn demo_instance(&self) -> Option<String> {
        let fits = |i: &&Instance| !matches!(i.loader, Loader::Horizon | Loader::Bedrock) && has_demo(&i.version);
        self.current().filter(fits).or(self.store.instances.iter().filter(fits).max_by_key(|i| i.last_played)).map(|i| i.id.clone())
    }
    fn current(&self) -> Option<&Instance> {
        self.store.instances.iter().find(|i| i.id == self.store.settings.selected)
    }
    pub fn said(&self) -> Option<&str> {
        self.note.as_ref().map(|n| n.0.as_str())
    }
    fn say(&mut self, words: impl Into<String>) {
        self.note = Some((words.into(), None));
    }
    fn save(&mut self) {
        if let Err(e) = self.store.save_settings() {
            self.say(e);
        }
    }
    fn select(&mut self, id: &str) {
        if self.store.settings.selected != id {
            self.store.settings.selected = id.into();
            self.save();
            self.reload_items();
            self.refresh_recent_worlds();
        }
    }
    fn refresh_recent_worlds(&mut self) {
        let Some(id) = self.current().map(|i| i.id.clone()) else {
            self.recent_worlds.clear();
            self.recent_worlds_of.clear();
            return;
        };
        let saves = self.store.game_dir(&id).join("saves");
        let mut worlds: Vec<(String, u64)> = std::fs::read_dir(saves)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let dat = p.join("level.dat");
                if !dat.is_file() {
                    return None;
                }
                let secs = dat
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                Some((e.file_name().to_string_lossy().into_owned(), secs))
            })
            .collect();
        worlds.sort_by_key(|w| std::cmp::Reverse(w.1));
        worlds.truncate(3);
        self.recent_worlds = worlds;
        self.recent_worlds_of = id;
    }
    pub fn handle_drops(&mut self, paths: Vec<PathBuf>, gfx: &mut Gfx) {
        for p in paths {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            match ext.as_str() {
                "png" => match std::fs::read(&p) {
                    Ok(bytes) => {
                        let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        self.go(Page::Skins);
                        self.new_skin(&stem, &bytes);
                    }
                    Err(e) => self.say(tf!("Could not read {0}: {1}", p.display(), e)),
                },
                x if bedrock::FILES.contains(&x) => {
                    self.sheet = None;
                    self.bedrock_add(p);
                }
                "jar" if self.bedrock_now().is_some() => self.say("Mods in .jar files are for Java Edition. Choose a Java instance first."),
                "jar" => {
                    let Some(inst) = self.current().cloned() else {
                        self.say("Create or select an instance before dropping a mod.");
                        continue;
                    };
                    let mods_dir = self.store.game_dir(&inst.id).join("mods");
                    let Some(fname) = p.file_name() else { continue };
                    let dest = mods_dir.join(fname);
                    match std::fs::create_dir_all(&mods_dir).and_then(|_| std::fs::copy(&p, &dest)) {
                        Ok(_) => {
                            self.reload_items();
                            self.say(tf!("Added {0} to {1}.", fname.to_string_lossy(), inst.name));
                        }
                        Err(e) => self.say(tf!("Could not copy mod: {0}", e)),
                    }
                }
                "mrpack" | "zip" => {
                    self.sheet = None;
                    self.bring(p);
                }
                "json" => match std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<crate::world::IslandFile>(&b).ok()) {
                    Some(file) => self.apply_imported_island(file, gfx),
                    None => self.say("That JSON file isn't a valid Overgrove island."),
                },
                "schem" | "schematic" | "litematic" => {
                    let biome = self.current().map_or("forest", |i| if i.biome.is_empty() { "forest" } else { i.biome.as_str() }).to_string();
                    match crate::schematic::load_schematic(&p, &biome) {
                        Ok((file, count)) => {
                            self.apply_imported_island(file, gfx);
                            self.say(tf!("Imported {0} blocks from schematic.", count));
                        }
                        Err(e) => self.say(e),
                    }
                }
                _ => self.say(tf!("Unsupported file type: {0}", p.display())),
            }
        }
    }
    /// Every ten minutes at most, and only for someone who is signed in.
    fn ask_realms(&mut self) {
        let Some(who) = self.microsoft() else {
            // Not cleared in tests, where nobody is signed in.
            if self.realms_of.take().is_some() {
                self.realms.clear();
            }
            return;
        };
        if self.realms_of.as_ref().is_some_and(|(of, at)| *of == who && at.elapsed().as_secs() < 600) {
            return;
        }
        if self.realms_of.as_ref().is_some_and(|(of, _)| *of != who) {
            self.realms.clear();
        }
        self.realms_of = Some((who.clone(), Instant::now()));
        let (root, mc) = (self.store.root.clone(), self.current().map_or(String::new(), |i| i.version.clone()));
        // Most players have no Realm, so a failure is not worth a message.
        self.later(move || (realms(&root, &who, &mc), who), |a, (r, who)| {
            if let Ok(r) = r && a.realms_of.as_ref().is_some_and(|o| o.0 == who) {
                a.realms = r;
            }
        });
    }
    fn join_realm(&mut self, r: &Realm) {
        let fits = |i: &&Instance| !matches!(i.loader, Loader::Horizon | Loader::Bedrock) && (r.version.is_empty() || i.version == r.version);
        let with = self.current().filter(fits).or(self.store.instances.iter().filter(fits).max_by_key(|i| i.last_played)).map(|i| i.id.clone());
        match with {
            Some(id) => self.start(&id, Some(format!("realm:{}", r.id))),
            None => self.say(tf!("{0} runs Minecraft {1}. Make an instance with that version to join it.", r.name, r.version)),
        }
    }
    pub fn text_size(&self) -> f32 {
        match self.store.settings.text_size.as_str() {
            "tiny" => 0.8,
            "small" => 0.9,
            "large" => 1.15,
            "huge" => 1.35,
            _ => 1.0,
        }
    }
    pub fn waits_in_tray(&self) -> bool {
        self.store.settings.after_launch == "tray" && (self.launch.is_some() || !self.background_runs.is_empty())
    }
    /// A shortcut or the taskbar list. It may be old, or come from another program, so it only starts what is here.
    pub fn asked(&mut self, a: desktop::Ask) {
        if self.welcome.is_some() {
            return;
        }
        let known = self.store.instances.iter().any(|i| i.id == a.id);
        let join = match a.join.as_deref() {
            Some(j) => match j.strip_prefix("world:") {
                Some(w) => !w.contains(['/', '\\', ':']) && w != ".." && self.store.game_dir(&a.id).join("saves").join(w).join("level.dat").is_file(),
                None => self.store.settings.servers.iter().any(|s| s.address == j),
            },
            None => true,
        };
        if known && join {
            self.start(&a.id, a.join);
        } else {
            self.say("That shortcut leads to something that isn't here any more.");
        }
    }
    fn fill_taskbar(&mut self) {
        if self.taskbar.1.elapsed().as_secs() < 3 || self.welcome.is_some() || std::env::var_os("OVERGROVE_SCRIPT").is_some() || std::env::var_os("OVERGROVE_HOME").is_some() {
            return;
        }
        self.taskbar.1 = Instant::now();
        let mut played: Vec<&Instance> = self.store.instances.iter().filter(|i| i.last_played > 0).collect();
        played.sort_by_key(|i| std::cmp::Reverse(i.last_played));
        let mut all: Vec<(String, desktop::Ask)> = played.iter().take(4).map(|i| (tf!("Play {0}", i.name), desktop::Ask { id: i.id.clone(), join: None })).collect();
        let of = &self.recent_worlds_of;
        all.extend(self.recent_worlds.iter().map(|w| (tf!("Play world {0}", w.0), desktop::Ask { id: of.clone(), join: Some(format!("world:{}", w.0)) })));
        let at = |s: &Server| if self.store.instances.iter().any(|i| i.id == s.instance) { s.instance.clone() } else { self.store.settings.selected.clone() };
        all.extend(self.store.settings.servers.iter().take(3).map(|s| (tf!("Join {0}", s.name), desktop::Ask { id: at(s), join: Some(s.address.clone()) })));
        if all != self.taskbar.0 {
            // A list Windows refuses is not worth a message.
            let _ = desktop::taskbar(&all);
            self.taskbar.0 = all;
        }
    }
    /// The game has the screen, so there is nothing to draw.
    /// A message that leaves by itself is on the screen.
    pub fn telling(&self) -> bool {
        self.note.as_ref().is_some_and(|n| n.1.is_none())
    }
    pub fn resting(&self) -> bool {
        self.launch.as_ref().is_some_and(|l| l.status().phase == Phase::Playing) && (self.scene.act == Act::Inside && self.scene.act_seconds() > 1.2 || !self.scene.motion) && !matches!(self.sheet, Some(Sheet::Console(_) | Sheet::Friends))
    }
    fn running(&self, id: &str) -> bool {
        self.launch.is_some() && self.playing_id == id || self.background_runs.iter().any(|r| r.id == id)
    }
    /// Says so, and answers true, when this instance is being played and its files are better left alone.
    fn in_use(&mut self, id: &str) -> bool {
        if self.hosting(id) {
            self.say("That instance is hosting a server. Stop it first.");
            return true;
        }
        let on = self.running(id);
        if on {
            self.say("That instance is running. Close its game first.");
        } else if self.copying(id) || self.turning(id) {
            self.say("Files are being copied. Try again when it is done.");
            return true;
        }
        on
    }
    pub fn start(&mut self, id: &str, join: Option<String>) {
        if self.launch.is_some() {
            return;
        }
        if let Some(r) = self.background_runs.iter().find(|r| r.id == id) {
            let name = r.name.clone();
            self.say(tf!("{0} is already running.", name));
            return;
        }
        if self.bedrock_start(id, &join) {
            return;
        }
        let horizon = self.store.instances.iter().any(|i| i.id == id && i.loader == Loader::Horizon);
        if horizon && !self.may("Horizon") || join.as_ref().is_some_and(|j| j.starts_with("realm:")) && !self.may("Playing on Realms") {
            return;
        }
        if self.accounts.current().is_none() {
            self.open(Sheet::Needs("The full game".into(), Some((id.into(), join))));
            return;
        }
        if self.ask_safe_start(id, &join) {
            return;
        }
        self.start_confirmed(id, join, false);
    }
    fn start_confirmed(&mut self, id: &str, join: Option<String>, demo: bool) {
        if self.launch.is_some() {
            return;
        }
        if let Some(r) = self.background_runs.iter().find(|r| r.id == id) {
            let name = r.name.clone();
            self.say(tf!("{0} is already running.", name));
            return;
        }
        if self.copying(id) {
            self.say("Files are being copied. Play when it is done.");
            return;
        }
        if self.turning(id) {
            self.say("A shared world is being moved. Play when it is done.");
            return;
        }
        if self.busy(&format!("restore {id}")) {
            self.say("A world is being restored. Play when it is done.");
            return;
        }
        self.select(id);
        let Some(mut i) = self.current().cloned() else {
            self.say("Create an instance first.");
            return;
        };
        if i.jvm_args.is_empty() && !self.store.settings.default_jvm_args.is_empty() {
            i.jvm_args = self.store.settings.default_jvm_args.clone();
        }
        if !i.fullscreen && self.store.settings.default_fullscreen {
            i.fullscreen = true;
        }
        self.playing = i.name.clone();
        self.playing_id = i.id.clone();
        self.minimized_for_launch = false;
        self.launch_started = now();
        (self.note, self.sheet, self.island_editor) = (None, None, None);
        // Paint that isn't saved stays on the easel.
        if !self.editor.as_ref().is_some_and(|e| e.changed) {
            (self.trying, self.editor) = (None, None);
        }
        self.scene.island_edit = false;
        self.scene.hold = false;
        // The account's own skin shows by itself; without one, a small pack shows the skin worn here.
        let dress = (self.store.settings.skin_in_game && self.microsoft().is_none()).then(|| self.dress()).flatten();
        let (root, account) = (self.store.root.clone(), self.accounts.current().filter(|_| !demo).map(|a| a.id.clone()));
        self.playing_as = match &account { None => "Demo mode. ".into(), Some(_) if !self.accounts.full() => format!("{}. ", self.account_name().unwrap_or_default()), _ => String::new() };
        let guard = self.mod_guard(&i);
        let who = move |say: &dyn Fn(&str)| guard(say).and_then(|()| account.map_or(Ok(Player::Demo), |a| Accounts::open(&root).player(&a)));
        self.launch = Some(Launch::start(self.store.root.clone(), i, self.store.settings.memory_mb, who, join, dress));
        self.since = None;
        self.recorded = false;
        self.scene.progress = 0.0;
        self.scene.go(Page::Home);
        self.scene.act(Act::Build);
    }
    fn dress(&self) -> Option<Dress> {
        let worn = self.worn();
        let s = self.skins.iter().find(|s| s.key == worn)?;
        let i = tex::skin(&self.tex_dir, &s.key)?;
        let mut other = i.clone();
        tex::arms(&mut other, !s.slim);
        let (wide, slim) = if s.slim { (&other, &i) } else { (&i, &other) };
        let old = tex::Image { w: 64, h: 32, px: wide.px[..64 * 32 * 4].to_vec() };
        Some(Dress { wide: tex::encode(wide), slim: tex::encode(slim), old: tex::encode(&old) })
    }
    /// Called for every frame, and a few times a second while nothing is drawn.
    pub fn tick(&mut self) {
        self.client_back();
        static HOUR: std::sync::LazyLock<Option<f32>> = std::sync::LazyLock::new(|| std::env::var("OVERGROVE_HOUR").ok()?.parse().ok());
        self.scene.hour = HOUR.unwrap_or_else(|| match self.store.settings.time_of_day.as_str() {
                "day" => 12.0,
                "sunset" => 18.3,
                "night" => 23.0,
                _ => win::hour(),
            });
        self.scene.party = self.party().map(|p| (p, p.show(party::now())));
        if self.scene.party.is_some() {
            self.scene.hour = 21.0;
        }
        self.friends_tick();
        while let Ok(n) = self.rx.try_recv() {
            match n {
                News::Do(f) => f(self),
                News::Fetched(n, size) => (self.fetched, self.fetched_size) = (n, size),
                News::Textures(Ok(())) => self.scenery(),
                News::Textures(Err(e)) => (self.waiting, self.fetching) = (Some(e), false),
                News::Versions(v) => {
                    if let Ok(v) = &v {
                        self.version = v.iter().find(|v| v.release).map(|v| v.id.clone());
                    }
                    self.versions = Some(v);
                }
                News::Ping(a, p) => {
                    self.pings.insert(a, p);
                }
            }
        }
        self.taskbar_progress();
        self.watch_signin();
        self.watch_downloads();
        self.watch_add_ons();
        self.tell_discord();
        self.watch_cloud();
        self.shared_tick();
        self.pals_tick();
        if self.capes.is_none() {
            if let Some(account) = self.microsoft() {
                self.capes = Some(Err(String::new()));
                let root = self.store.root.clone();
                self.later(move || capes(&root, &account), |a, r| a.capes = Some(r));
            }
        }
        if self.store.settings.updates && self.welcome.is_none() && self.launch.is_none() && self.newer.is_none() && self.last_update_check.elapsed().as_secs() >= 900 {
            self.last_update_check = Instant::now();
            self.look_for_update(false);
        }
        if let Some(l) = self.launch.clone() {
            let s = l.status();
            // The portal is for opening the game. Files that are missing come by minecart first.
            match s.phase {
                Phase::Preparing => {}
                Phase::Installing => self.scene.loading = Some(s.progress / 0.9),
                _ => self.scene.loading = None,
            }
            self.scene.progress = if s.phase == Phase::Starting { s.progress } else { 0.0 };
            // The process is there from Starting on, so a crash before the window counts too.
            if matches!(s.phase, Phase::Starting | Phase::Playing) && !self.client.spawned.contains(&self.playing_id) {
                self.client.spawned.insert(self.playing_id.clone());
            }
            match s.phase {
                Phase::Preparing | Phase::Installing | Phase::Starting => {}
                Phase::Playing => {
                    self.since.get_or_insert_with(Instant::now);
                    if !self.recorded {
                        self.recorded = true;
                        self.record(|i| i.last_played = now());
                        match self.store.settings.after_launch.as_str() {
                            "minimize" if !self.minimized_for_launch => {
                                self.minimized_for_launch = true;
                                unsafe {
                                    let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(self.hwnd, windows::Win32::UI::WindowsAndMessaging::SW_MINIMIZE);
                                }
                            }
                            "tray" => desktop::hide(self.hwnd),
                            _ => {}
                        }
                    }
                    self.scene.progress = 1.0;
                    // Only walk through a portal that stands.
                    if self.scene.act == Act::Build && self.scene.portal_stands() {
                        self.scene.act(Act::Light);
                    } else if self.scene.act == Act::Light && self.scene.act_seconds() > 1.25 {
                        self.scene.act(Act::Enter);
                    }
                }
                p => {
                    self.client_after(&self.playing_id.clone(), matches!(p, Phase::Failed(_)));
                    let played_secs = if self.since.is_some() { l.seconds_played() } else { 0 };
                    let (crashed, summary) = match &p {
                        Phase::Failed(e) => {
                            let summary = e.clone();
                            self.note = Some((e.clone(), Some(self.store.settings.selected.clone())));
                            self.bars.failed = true;
                            (true, summary)
                        }
                        _ => (false, String::new()),
                    };
                    if self.since.is_some() || crashed {
                        let started = self.launch_started;
                        self.record(|i| {
                            i.played(SessionRecord { started, seconds: played_secs, crashed, summary }, win::offset());
                        });
                    }
                    self.launch = None;
                    self.minimized_for_launch = false;
                    self.refresh_recent_worlds();
                    self.scene.act(Act::Idle);
                    self.ask_how_it_went(&self.store.settings.selected.clone());
                    self.shared_after(&self.playing_id.clone());
                }
            }
        } else if self.pinged.is_none_or(|t| t.elapsed().as_secs() > 60) {
            self.pinged = Some(Instant::now());
            self.ask_realms();
            for a in self.store.settings.servers.iter().map(|s| s.address.clone()).collect::<Vec<_>>() {
                self.background(move || {
                    let p = ping(&a);
                    News::Ping(a, p)
                });
            }
        }
        if self.launch.is_none() {
            let home = self.scene.page == Page::Home && self.island_editor.is_none();
            self.scene.loading = self.jobs.list.first().filter(|j| home && j.makes).map(|j| j.now().1);
        }
        let mut active_runs = Vec::with_capacity(self.background_runs.len());
        let mut ended = vec![];
        for mut run in std::mem::take(&mut self.background_runs) {
            let st = run.launch.status();
            if matches!(st.phase, Phase::Starting | Phase::Playing) && !self.client.spawned.contains(&run.id) {
                self.client.spawned.insert(run.id.clone());
            }
            match st.phase {
                Phase::Preparing | Phase::Installing | Phase::Starting => active_runs.push(run),
                Phase::Playing => {
                    run.since.get_or_insert_with(Instant::now);
                    active_runs.push(run);
                }
                p => {
                    self.client_after(&run.id, matches!(p, Phase::Failed(_)));
                    let played_secs = if run.since.is_some() { run.launch.seconds_played() } else { 0 };
                    let (crashed, summary) = match p {
                        Phase::Failed(e) => {
                            let summary = e.clone();
                            self.note = Some((e, Some(run.id.clone())));
                            (true, summary)
                        }
                        _ => (false, String::new()),
                    };
                    if run.since.is_some() || crashed {
                        if let Some(inst) = self.store.instances.iter_mut().find(|x| x.id == run.id) {
                            inst.played(SessionRecord { started: run.started, seconds: played_secs, crashed, summary }, win::offset());
                            let saved = inst.clone();
                            if let Err(e) = self.store.save_instance(&saved) {
                                self.say(e);
                            }
                        }
                    }
                    self.refresh_recent_worlds();
                    self.ask_how_it_went(&run.id);
                    ended.push(run.id);
                }
            }
        }
        self.background_runs = active_runs;
        for id in ended {
            self.shared_after(&id);
        }
        if desktop::away() && self.launch.is_none() && self.background_runs.is_empty() {
            desktop::show(self.hwnd);
        }
        self.fill_taskbar();
        let (mut biome_key, biome_style, spawn) = match self.current() {
            Some(i) => {
                let (k, st) = self.custom_biome_key(&i.id, &i.biome);
                let sp = self.custom_islands.get(&i.id).and_then(|f| f.spawn);
                (k, st, sp)
            }
            None => ("forest".into(), "forest".into(), None),
        };
        self.scene.biome_style = biome_style;
        self.dress_island(&mut biome_key);
        self.scene.set_biome(&biome_key);
        self.scene.set_spawn(spawn);
        self.scene.motion = self.store.settings.motion;
        self.scene.animals = self.store.settings.animals;
        self.keep_trophies();
        self.scene.weather = match std::env::var("OVERGROVE_WEATHER").as_deref() {
            Ok("rain") => Some(Fall::Rain),
            Ok("snow") => Some(Fall::Snow),
            Ok("petals") => Some(Fall::Petals),
            Ok(_) => None,
            Err(_) => crate::life::weather(&self.scene.biome_style, self.weather_date()).filter(|_| self.store.settings.weather),
        };
        let worn = self.skin();
        self.scene.slim = match &self.editor {
            Some(e) if worn == paint::CANVAS => e.slim,
            _ => self.skins.iter().find(|s| s.key == worn).is_some_and(|s| s.slim),
        };
    }
    /// Discord hears about the launcher, what the player is customizing, and when the game runs.
    fn tell_discord(&mut self) {
        if !self.store.settings.discord {
            if self.told || self.discord.is_some() {
                self.told = false;
                self.last_presence = None;
                if let Some(d) = self.discord.take() {
                    d.clear();
                }
            }
            return;
        }
        let details = if (self.launch.is_some() && self.since.is_some()) || !self.background_runs.is_empty() {
            "In-game"
        } else if self.last_input.elapsed().as_secs() >= 300 {
            "Standby"
        } else if self.island_editor.is_some() {
            "Customizing Island"
        } else if self.scene.page == Page::Skins {
            "Customizing Skins"
        } else if self.scene.page == Page::Browse {
            "Customizing Addons"
        } else if self.scene.page == Page::Instances && self.manage.tab.is_some() {
            "Customizing Instances"
        } else {
            "In the Launcher"
        };
        let state = if self.store.settings.discord_username {
            self.account_name().map(|n| format!("@{n}")).unwrap_or_default()
        } else {
            String::new()
        };
        let pair = (details.to_string(), state.clone());
        if self.told && self.last_presence.as_ref() == Some(&pair) {
            return;
        }
        if crate::config::DISCORD_APP.is_empty() {
            return;
        }
        self.told = true;
        self.last_presence = Some(pair);
        let d = self.discord.get_or_insert_with(|| Discord::start(crate::config::DISCORD_APP));
        d.set_presence(&Presence {
            details: details.into(),
            state,
            since: Some(self.launcher_since),
            large_image: "overgrove_logo".into(),
            large_text: "Overgrove".into(),
            button_label: "Download Overgrove".into(),
            button_url: "https://github.com/zourfr/overgrove".into(),
        });
    }
    fn place(&self, i: &Instance) -> Place {
        place_of(&self.store, i)
    }
    fn reload_items(&mut self) {
        let Some(i) = self.current().cloned() else {
            self.items.clear();
            return;
        };
        let known = std::mem::take(&mut self.items);
        self.items = self.place(&i).items();
        if self.items_of == i.id {
            for n in self.items.iter_mut() {
                if let Some(k) = known.iter().find(|k| k.file == n.file) {
                    (n.newer, n.withdrawn) = (k.newer.clone(), k.withdrawn.clone());
                }
            }
        }
        self.items_of = i.id;
        self.scan_mods_soon();
    }
    fn record(&mut self, f: impl FnOnce(&mut Instance)) {
        let id = self.store.settings.selected.clone();
        if let Some(i) = self.store.instances.iter_mut().find(|i| i.id == id) {
            f(i);
            let i = i.clone();
            if let Err(e) = self.store.save_instance(&i) {
                self.say(e);
            }
        }
    }
    /// What the player in the scene has on. In the dressing room a skin is changed behind the curtain.
    pub fn dressed(&mut self) -> (String, Option<String>) {
        let want = (self.skin(), self.scene.slim);
        let shown = self.shown.get_or_insert_with(|| want.clone());
        if *shown == want || self.editor.is_some() || shown.0 == paint::CANVAS || !self.scene.booth() {
            self.scene.closing = false;
            shown.clone_from(&want);
        } else {
            // Someone clicking through skins sees the curtain open on the last one.
            if self.wanted != want {
                self.scene.curtain = self.scene.curtain.min(1.0);
            }
            self.scene.closing = self.scene.curtain < 1.55;
            if !self.scene.closing {
                shown.clone_from(&want);
            }
        }
        self.scene.slim = shown.1;
        let key = shown.0.clone();
        self.wanted = want;
        (key, self.active_cape())
    }
    pub fn active_cape(&self) -> Option<String> {
        self.capes
            .as_ref()?
            .as_ref()
            .ok()?
            .iter()
            .find(|c| c.active && !c.url.is_empty())
            .map(|c| c.url.clone())
    }
    pub fn go(&mut self, p: Page) {
        if self.launch.is_none() {
            // Paint that isn't saved stays on the easel.
            if self.editor.as_ref().is_some_and(|e| e.changed) {
                self.scene.go(Page::Skins);
                if p != Page::Skins {
                    self.say("Save or leave the skin you are painting first.");
                }
                return;
            }
            self.editor = None;
            self.scene.hold = false;
            self.trying = None;
            self.sheet = None;
            self.scene.go(p);
            if matches!(p, Page::Browse | Page::Instances) {
                self.reload_items();
            }
            if p == Page::Browse {
                self.look_again();
            }
        }
    }
    fn open(&mut self, s: Sheet) {
        match &s {
            Sheet::Recap => self.year = None,
            Sheet::Player => self.name.set(""),
            Sheet::Import => self.look_for_profiles(),
            Sheet::New => {
                self.name.set("");
                self.loader = Loader::Vanilla;
                self.fresh = Default::default();
                self.ask_versions();
            }
            Sheet::Versions => {
                self.fresh = Default::default();
                self.ask_versions();
                let now = self.current().map(|i| i.version.clone()).unwrap_or_default();
                self.fresh.show(&now, &self.versions);
            }
            Sheet::Loader(..) => self.loader = Loader::Fabric,
            Sheet::Server(at) => {
                let s = at.and_then(|i| self.store.settings.servers.get(i)).map(|s| (s.name.clone(), s.address.clone())).unwrap_or_default();
                self.name.set(&s.0);
                self.address.set(&s.1);
            }
            _ => {}
        }
        match s {
            Sheet::PublicServers => self.open_list(false),
            Sheet::Gallery => self.open_list(true),
            // Closing it drops what it was waiting for.
            _ => self.listing = None,
        }
        self.open_mods(&s);
        self.sheet_shown = Some(s.clone());
        self.sheet = Some(s);
        self.sheet_fresh = true;
    }

    /// The window closes: it opens here next time.
    pub fn remember_window(&mut self) {
        let Some((at, big)) = chrome::place(self.hwnd).filter(|_| self.welcome.is_none()) else { return };
        let s = &mut self.store.settings;
        if (s.window, s.maximized) != (Some(at), big) {
            (s.window, s.maximized) = (Some(at), big);
            self.save();
        }
    }

    /* ---------- drawing ---------- */
    pub fn draw(&mut self, u: &mut Ui, g: &mut Gfx) {
        self.notes_due();
        let held = self.find_hold(u);
        self.pages(u, g);
        self.find_ui(u, held);
        self.tour_ui(u);
        if chrome::on() {
            self.window_buttons(u);
        }
    }
    /// Performance mode: no world behind the page. Skins, the island builder and photos are about the world, so they keep it.
    pub fn flat(&self) -> bool {
        self.store.settings.performance && self.scene.page != Page::Skins && self.island_editor.is_none() && self.photo.is_none()
    }
    pub fn dark(&self) -> bool {
        self.scene.party.is_some() || match self.store.settings.theme_mode.as_str() {
            "light" => false,
            "dark" => true,
            _ => self.scene.day() < 0.5,
        }
    }
    /// The New Year look there is today, chosen or not.
    fn party_today() -> Option<party::Look> {
        party::look(setup::parts(crate::config::VERSION), party::now())
    }
    fn party(&self) -> Option<party::Look> {
        self.store.settings.party.then(App::party_today).flatten()
    }
    /// Midnight is near, or just past: worth drawing though nobody touches anything.
    pub fn party_awake(&self) -> bool {
        self.party().is_some_and(|p| p.awake(party::now()))
    }
    /// In Home's empty corner: the look offered once, or the countdown.
    fn party_corner(&mut self, u: &mut Ui) {
        let t = u.theme;
        let [w, h] = u.size;
        let Some(look) = App::party_today() else { return };
        if self.store.settings.party {
            if let Some(words) = look.words(party::now()) {
                let tw = u.measure(&words, 18.0, true);
                let b = r(w - 28.0 - tw - 40.0, h - 36.0 - 52.0, tw + 40.0, 52.0);
                u.panel(b, 18.0);
                u.text(&words, b.x + 20.0, b.y + 15.0, tw + 2.0, 18.0, true, t.leaf_ink);
            }
        } else if self.store.settings.party_offered != look.key() {
            let b = r(w - 28.0 - 316.0, h - 36.0 - 132.0, 316.0, 132.0);
            u.panel(b, 22.0);
            let (title, line) = if look == party::Look::Gold { ("Celebrate 2027", "Fireworks, lanterns and party hats") } else { ("Celebrate the Lunar New Year", "Red and gold, until 13 February") };
            u.text(title, b.x + 22.0, b.y + 18.0, b.w - 44.0, 17.0, true, t.ink);
            u.text(line, b.x + 22.0, b.y + 43.0, b.w - 44.0, 13.5, false, t.soft);
            let bw = u.button_width("Try the theme", false, false);
            let yes = u.button("party yes", r(b.x + 20.0, b.y + 74.0, bw, 42.0), Kind::Primary, None, "Try the theme", "Change it any time in Settings, Look", true);
            let nw = u.button_width("No thanks", false, false);
            if yes || u.button("party no", r(b.x + 28.0 + bw, b.y + 74.0, nw, 42.0), Kind::Quiet, None, "No thanks", "It stays in Settings, Look", true) {
                self.store.settings.party = yes;
                self.store.settings.party_offered = look.key().into();
                self.save();
            }
        }
    }
    fn pages(&mut self, u: &mut Ui, g: &mut Gfx) {
        let [w, _] = u.size;
        if u.press.is_some() || u.rpress.is_some() || u.wheel != 0.0 || !u.keys.is_empty() {
            self.last_input = Instant::now();
        }
        if self.textures {
            if let Some(i) = self.current().cloned() {
                if !self.custom_islands.contains_key(&i.id) && (self.island_seen.0 != i.id || self.island_seen.1.elapsed().as_secs() >= 2) {
                    self.island_seen = (i.id.clone(), Instant::now());
                    if island::island_path(&self.store.root, &i.id).is_file() {
                        self.sync_custom_island(&i.id, &i.biome, g);
                    }
                }
            }
        }
        u.theme = match self.scene.party {
            Some((party::Look::Gold, _)) => GOLD,
            Some((party::Look::Lunar, _)) => LUNAR,
            None => theme_for(self.dark(), &self.store.settings.accent),
        };
        u.motion = self.store.settings.motion;
        if self.flat() {
            u.clear(u.theme.sunk);
            // One block of the island stands where the island would.
            if let Some(i) = self.current().filter(|_| self.scene.page != Page::Browse && self.map.is_none() && self.welcome.is_none()) {
                let [w, h] = u.size;
                let list = self.scene.page == Page::Instances && self.launch.is_none();
                let s = if list { (w * 0.6 - 130.0).min(h - 420.0).min(330.0) } else { (w * 0.62 - 48.0).min(h * 0.62).min(440.0) };
                let at = if list { [(w + 28.0 + (w * 0.4).min(440.0) - s) / 2.0, 110.0] } else { [w * 0.92 - s, (h - s) * 0.42] };
                self.block_icon(u, &i.biome, at[0], at[1], s);
            }
        } else if self.bare {
            // The sky that is about to appear.
            u.clear(if self.scene.day() < 0.5 { hex(0x1C244D) } else { hex(0xCCE3FC) });
        }
        if let Some(url) = self.active_cape() {
            self.ask_picture(&url, 2048);
            if !g.has_drawn(&url) {
                if let Some(Some(img)) = self.jobs.arrived.get(&url).cloned() {
                    g.put_image(&url, &img);
                }
            }
        }
        if self.welcome.is_some() {
            self.welcome_panel(u);
            self.note(u);
            return;
        }
        if self.photo.is_some() {
            self.photo_height = u.size[1];
            return self.photo_ui(u, g);
        }
        let idle = self.launch.is_none() && self.scene.act == Act::Idle;
        let modal = self.sheet.is_some() || self.menu.is_some();
        if self.scene.page == Page::Home && idle && !modal && self.island_editor.is_none() {
            self.trophy_tips(u, g);
        }
        if self.map.is_some() && idle {
            self.map_ui(u);
            self.jobs_card(u);
            self.note(u);
            return;
        }
        if u.keys.contains(&Key::Escape) {
            if self.menu.is_some() {
                self.menu = None;
            } else if modal {
                self.sheet = None;
            } else if self.note.is_some() {
                self.note = None;
            } else if self.island_editor.is_some() {
                self.island_editor = None;
                self.scene.island_edit = false;
            } else if self.scene.page != Page::Home {
                self.go(Page::Home);
            }
        }
        if self.island_editor.is_some() && idle {
            (u.alpha, u.live) = (1.0, !modal);
            self.island_editor_ui(u, g);
            self.jobs_card(u);
            self.note(u);
            self.sheet(u, g);
            self.menu(u);
            return;
        }
        for (p, name) in [(Page::Home, "home"), (Page::Instances, "instances"), (Page::Browse, "browse"), (Page::Skins, "skins")] {
            let on = self.scene.page == p && idle;
            let a = u.ease(id(name) ^ 77, on as i32 as f32);
            if a > 0.02 {
                u.alpha = a.min(1.0);
                u.live = on && !modal;
                match p {
                    Page::Home => self.home(u, g),
                    Page::Instances => self.instances(u, g),
                    Page::Browse => self.browse(u),
                    Page::Skins => self.wardrobe(u, g),
                }
            }
        }
        let a = u.ease(id("bar"), idle as i32 as f32);
        if a > 0.02 {
            (u.alpha, u.live) = (a.min(1.0), idle && !modal);
            self.bar(u, g);
        }
        self.launching(u);
        (u.alpha, u.live) = (1.0, !modal);
        if let Some(t) = self.waiting.clone().filter(|_| self.welcome.is_none()) {
            let bw = if self.fetching { 0.0 } else { u.button_width("Try again", false, false) + 8.0 };
            let tw = u.measure(&t, 15.0, false).min(w * 0.6);
            let tw = if self.fetching { tw.max(320.0) } else { tw };
            let b = r((w - tw - bw) / 2.0 - 20.0, 92.0 - up(), tw + bw + 40.0, if self.fetching { 48.0 + progress::HEIGHT + 6.0 } else { 48.0 });
            u.panel(b, 16.0);
            if self.fetching {
                self.textures_bar(u, b.x + 20.0, b.y + 42.0, b.w - 40.0);
            }
            u.text(&t, b.x + 20.0, b.y + 15.0, tw + 1.0, 15.0, false, u.theme.ink);
            if bw > 0.0 && u.button("fetch again", r(b.x + b.w - bw - 4.0, b.y + 5.0, bw, 38.0), Kind::Quiet, None, "Try again", "", true) {
                self.fetch_textures();
            }
        }
        if self.scene.page == Page::Home && idle && !modal && self.welcome.is_none() {
            let [w, h] = u.size;
            self.year_card(u, w, h);
            self.client_card(u);
        }
        self.jobs_card(u);
        self.note(u);
        self.sheet(u, g);
        self.menu(u);
        // Drag anywhere on the scene to turn the player.
        if self.scene.page == Page::Skins && idle && !modal {
            if u.press.is_some() && !u.over {
                self.drag = Some(self.scene.turn - u.mouse[0] * 0.6);
            }
            match self.drag {
                Some(d) if u.down => self.scene.turn = d + u.mouse[0] * 0.6,
                _ => self.drag = None,
            }
        }
    }

    fn block_icon(&self, u: &mut Ui, biome: &str, x: f32, y: f32, s: f32) {
        let (top, side) = match biome {
            "cherry" => ("cherry_leaves", "cherry_leaves"),
            "desert" => ("sandstone_top", "sandstone"),
            "reef" => ("tube_coral_block", "tube_coral_block"),
            "deep" => ("sculk_catalyst_top", "sculk_catalyst_side"),
            "snow" => ("snow", "grass_block_snow"),
            _ => ("grass_block_top@79c05a", "grass_block_side@79c05a"),
        };
        if !self.textures {
            return;
        }
        let k = s / 256.0;
        let all = r(0.0, 0.0, 16.0, 16.0);
        let dir = self.tex_dir.clone();
        for (t, o, a, d, shade) in [(side, [14., 72.], [114., 58.], [0., 121.], 0.18), (side, [128., 130.], [114., -58.], [0., 121.], 0.36), (top, [128., 14.], [114., 58.], [-114., 58.], if top == "snow" { 0.07 } else { 0.0 })] {
            u.picture(&format!("tile {t}"), || Some(tex::tile(&dir, t)), all, [x + o[0] * k, y + o[1] * k], a.map(|v| v * k), d.map(|v| v * k), shade);
        }
    }
    /// Parts of a skin, laid flat. Each: source x, y, w, h, and where it goes in pixels.
    fn skin_parts(&self, u: &mut Ui, g: &Gfx, key: &str, x: f32, y: f32, k: f32, parts: &[[f32; 6]]) {
        for p in parts {
            u.picture(key, || g.image(key), r(p[0], p[1], p[2], p[3]), [x + p[4] * k, y + p[5] * k], [p[2] * k, 0.0], [0.0, p[3] * k], 0.0);
        }
    }

    /// Minimize, maximize and close. Windows handles the mouse on them, so the layouts of Windows 11 open on maximize.
    fn window_buttons(&mut self, u: &mut Ui) {
        let (t, w) = (u.theme, u.size[0]);
        let [bw, bh] = chrome::BUTTON;
        (u.alpha, u.live) = (1.0, true);
        u.panel(r(w - 3.0 * bw, -16.0, 3.0 * bw + 16.0, bh + 16.0), 14.0);
        let front = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } == self.hwnd;
        let (at, held) = if self.window_button != 0 { (self.window_button, false) } else { chrome::pointed(self.hwnd) };
        for (i, (part, name)) in chrome::BUTTONS.into_iter().enumerate() {
            let b = r(w - (3 - i) as f32 * bw, 0.0, bw, bh);
            let (hover, last) = (at == part, i == 2);
            if hover {
                u.fill(r(b.x + 3.0, 3.0, bw - 6.0, bh - 6.0), 9.0, if last { hex(if held { 0xA3261A } else { 0xC93425 }) } else if held { t.hover } else { t.sunk });
            }
            let big = i == 1 && chrome::zoomed(self.hwnd);
            let icon = if last { "win close" } else if big { "win back" } else if i == 1 { "win max" } else { "win min" };
            u.icon(icon, b.x + (bw - 20.0) / 2.0, (bh - 20.0) / 2.0, 20.0, if hover && last { [1.0; 4] } else if hover || front { t.ink } else { t.soft });
            if u.outer(if big { "Restore" } else { name }, b) {
                chrome::press(self.hwnd, part);
            }
        }
    }
    fn bar(&mut self, u: &mut Ui, g: &Gfx) {
        let t = u.theme;
        let w = u.size[0];
        let up = up();
        // The window's own buttons have the corner.
        let end = w - if chrome::on() { 3.0 * chrome::BUTTON[0] + 12.0 } else { 28.0 };
        // White on the dark wood of the dressing room.
        let k = self.scene.room();
        let (ink, soft) = self.on_sky();
        let ink = ink.map(|c| c + (1.0 - c) * k);
        let soft = soft.map(|c| c + (1.0 - c) * k);
        let names = [(Page::Home, "Home"), (Page::Instances, "Instances"), (Page::Browse, "Browse"), (Page::Skins, "Skins")];
        let widths = names.map(|n| u.measure(n.1, 16.0, true) + 36.0);
        let total: f32 = widths.iter().sum::<f32>() + 12.0;
        // Long words in a small window move the tabs aside, so the three buttons beside them always fit.
        let left = ((w - total) / 2.0).min(end - 172.0 - total);
        u.icon("mark", 28.0, 35.0 - up, 34.0, ink);
        if w > 900.0 {
            let mut vx = 74.0 + u.measure("Overgrove", 24.0, true) + 10.0;
            let label = self.newer.as_ref().map(|n| tf!("Update v{0}", crate::update::label(&n.version))).unwrap_or_default();
            let uw = u.button_width(&label, false, false);
            // In a narrow window the update or the version takes the place of the name.
            if vx + if self.newer.is_some() { uw } else { 60.0 } > left - 12.0 {
                vx = 74.0;
            } else {
                u.text("Overgrove", 74.0, 37.0 - up, 200.0, 24.0, true, ink);
            }
            if let Some(n) = self.newer.clone() {
                if u.button("top update", r(vx, 34.0 - up, uw, 36.0), Kind::Primary, None, &label, "Download and install update now", !self.busy("update")) {
                    self.update_now(n);
                }
            } else {
                let beta = crate::update::is_beta(crate::config::VERSION);
                let ver = format!("v{}", crate::config::VERSION.split('-').next().unwrap_or_default());
                let vw = u.measure(&ver, 12.5, true) + 16.0;
                let vb = r(vx, 39.0 - up, vw, 26.0);
                let vk = id("top version");
                let (hover, _, chosen) = u.hit(vk, vb);
                if hover {
                    u.fill(vb, 9.0, t.sunk);
                    u.tip(vb, "Overgrove version — click for updates");
                }
                u.centred(&ver, vb, 12.5, true, if hover { t.soft } else { soft });
                u.named(vk, &tf!("Overgrove {0}, open About settings", ver));
                u.focus_ring(vk, vb, 9.0);
                let bx = vx + vw + 4.0;
                if beta && bx + 44.0 < left {
                    u.fill(r(bx, 41.0 - up, 40.0, 22.0), 8.0, t.sunk);
                    u.centred("Beta", r(bx, 41.0 - up, 40.0, 22.0), 12.0, true, t.ink);
                }
                if chosen {
                    self.part = settings::Part::About;
                    self.open(Sheet::Settings);
                }
            }
        }
        u.panel(r(left, 28.0 - up, total, 48.0), 16.0);
        let at = names.iter().position(|n| n.0 == self.scene.page).unwrap_or(0);
        let px = u.ease(id("tab x"), widths[..at].iter().sum());
        let pw = u.ease(id("tab w"), widths[at]);
        u.fill(r(left + 6.0 + px, 34.0 - up, pw, 36.0), 11.0, t.sunk);
        let mut x = left + 6.0;
        for (i, (p, n)) in names.iter().enumerate() {
            let b = r(x, 34.0 - up, widths[i], 36.0);
            let k = id(n);
            let (hover, _, chosen) = u.hit(k, b);
            u.centred(n, b, 16.0, true, if hover || i == at { t.ink } else { t.soft });
            u.focus_ring(k, b, 11.0);
            if chosen {
                self.go(*p);
            }
            x += widths[i];
        }
        self.find_button(u, r(end - 160.0, 28.0 - up, 48.0, 48.0));
        u.panel(r(end - 48.0, 28.0 - up, 48.0, 48.0), 16.0);
        if u.button("settings", r(end - 44.0, 32.0 - up, 40.0, 40.0), Kind::Ghost, Some("gear"), "", "Settings", true) {
            self.open(Sheet::Settings);
        }
        // Account button: shows the player's face (or a user icon before textures load) and opens Accounts.
        let b = r(end - 104.0, 28.0 - up, 48.0, 48.0);
        u.panel(b, 16.0);
        let k = id("face");
        let (hover, _, chosen) = u.hit(k, b);
        let tip = self.account_name().map_or_else(|| "Accounts".into(), |n| tf!("Accounts: {0}", n));
        u.named(k, &tip);
        if self.textures {
            let key = self.skin();
            self.skin_parts(u, g, &key, b.x + 10.0, b.y + 10.0, 3.5, &[[8., 8., 8., 8., 0., 0.], [40., 8., 8., 8., 0., 0.]]);
        } else {
            u.icon("user", b.x + 14.0, b.y + 14.0, 20.0, u.theme.ink);
        }
        u.focus_ring(k, b, 16.0);
        if hover {
            u.tip(b, &tip);
        }
        if chosen {
            self.open(Sheet::Accounts);
        }
    }

    fn home(&mut self, u: &mut Ui, _g: &Gfx) {
        let t = u.theme;
        let [w, h] = u.size;
        let it = self.current().cloned();
        let width = (w * 0.38).clamp(340.0, 440.0);
        let big = if w < 1150.0 { 44.0 } else { 56.0 };
        let servers: Vec<(usize, Server)> = self.store.settings.servers.iter().cloned().enumerate().take(if h < 720.0 { 2 } else { 3 }).collect();
        // Laid out from the bottom up, so the buttons keep their place whatever the name's length.
        let mut y = h - 36.0 - 64.0;
        let mut x = 48.0;
        let shown: Vec<Instance> = self.store.instances.iter().take(6).cloned().collect();
        for i in &shown {
            let b = r(x, y, 64.0, 64.0);
            let k = id(&i.id) ^ 5;
            let (hover, _, chosen) = u.hit(k, b);
            let on = i.id == self.store.settings.selected;
            u.named(k, &i.name);
            u.state(k, on);
            u.panel(b, 18.0);
            let lift = u.ease(k ^ 3, if on || hover { 5.0 } else { 0.0 });
            self.block_icon(u, &i.biome, b.x + 10.0, b.y + 10.0 - lift, 44.0);
            let bar = u.ease(k ^ 4, if on { 22.0 } else { 0.0 });
            if bar > 0.5 {
                u.fill(r(b.x + 32.0 - bar / 2.0, b.y + 55.0, bar, 4.0), 2.0, t.leaf);
            }
            u.focus_ring(k, b, 18.0);
            if hover {
                u.tip(b, &i.name);
            }
            if chosen {
                self.select(&i.id);
            }
            x += 72.0;
        }
        if !shown.is_empty() {
            let b = r(x, y, 64.0, 64.0);
            u.panel(b, 18.0);
            if u.button("add", b.grow(-5.0), Kind::Ghost, Some("plus"), "", "Create an instance", true) {
                self.open(Sheet::New);
            }
            y -= 30.0;
        } else {
            y += 64.0;
        }
        if let Some(inst) = &it {
            // Realms and worlds share a panel. With both, each keeps at least one place.
            let room = if h < 720.0 { 2 } else { 3 };
            let recent: &[(String, u64)] = if self.store.settings.show_recent_worlds { &self.recent_worlds } else { &[] };
            let live: Vec<Realm> = self.realms.iter().filter(|r| !r.expired).take(room - recent.len().min(1)).cloned().collect();
            // Realms have a place here for someone who could join them after signing in.
            let shut = !self.accounts.full() && live.is_empty() && recent.len() < room;
            let worlds: Vec<(String, String, Option<Realm>)> = live
                .into_iter()
                .map(|r| (r.name.clone(), if r.open { if r.version.is_empty() { tf!("{0}'s Realm", r.owner) } else { tf!("{0}'s Realm, {1}", r.owner, r.version) } } else { "Realm, closed by its owner".into() }, Some(r)))
                .chain(recent.iter().map(|w| (w.0.clone(), ago(w.1), None)))
                .take(room)
                .chain(shut.then(|| ("Realms".into(), "Your own and your friends'".into(), None)))
                .collect();
            let rows = servers.len().max(1) as f32;
            let row_h = if servers.is_empty() { 54.0 } else { 64.0 };
            let ph = rows * row_h + 16.0;
            let panel_w = width.min(440.0);
            let side_by_side = !worlds.is_empty() && w >= 1020.0;
            let wh = worlds.len() as f32 * 54.0 + 16.0;
            let block_h = if side_by_side { ph.max(wh) } else if !worlds.is_empty() { ph + wh + 14.0 } else { ph };
            y -= block_h;
            let p = r(48.0, y + (block_h - ph), panel_w, ph);
            u.panel(p, 22.0);
            for (n, (i, s)) in servers.iter().enumerate() {
                let b = r(p.x + 8.0, p.y + 8.0 + n as f32 * row_h, p.w - 16.0, row_h);
                let k = id(&s.address) ^ *i as u64;
                let (hover, _, chosen) = u.hit(k, r(b.x, b.y, b.w - 76.0, b.h));
                if hover {
                    u.fill(b, 15.0, t.sunk);
                    u.tip(b, "Edit server");
                }
                let ping = self.pings.get(&s.address).cloned().unwrap_or(Ping::Checking);
                let (head_extra, head_color, state, c, favicon) = match &ping {
                    Ping::Checking => (String::new(), t.soft, "Checking".into(), t.soft, None),
                    Ping::Online { players, latency_ms, version, motd, favicon, .. } => {
                        let mismatch = only_version(version).is_some_and(|v| v != inst.version) && !motd.contains(&inst.version);
                        let extra = if mismatch {
                            format!(" · {}ms · {version}", latency_ms)
                        } else {
                            format!(" · {}ms", latency_ms)
                        };
                        let line2 = if motd.is_empty() {
                            tf!("{0} playing", thousands(*players))
                        } else {
                            tf!("{0} playing · {1}", thousands(*players), motd)
                        };
                        (extra, if mismatch { t.bad } else { t.soft }, line2, t.soft, favicon.clone())
                    }
                    Ping::Offline => (String::new(), t.bad, "Not answering".into(), t.bad, None),
                };
                let icon_r = r(b.x + 10.0, b.y + 12.0, 40.0, 40.0);
                if let Some(b64) = favicon {
                    let icon_key = format!("srv icon {}", s.address);
                    u.picture(&icon_key, || crate::tex::decode(&crate::net::base64(&b64)), r(0.0, 0.0, 64.0, 64.0), [icon_r.x, icon_r.y], [icon_r.w, 0.0], [0.0, icon_r.h], 0.0);
                } else {
                    u.fill(icon_r, 10.0, t.sunk);
                }
                let tx = b.x + 60.0;
                let tw = b.w - 142.0;
                let nw = u.measure(&s.name, 15.0, true).min(tw);
                u.text(&s.name, tx, b.y + 11.0, nw + 2.0, 15.0, true, t.ink);
                if !head_extra.is_empty() && nw + 8.0 < tw {
                    u.text(&head_extra, tx + nw + 4.0, b.y + 13.0, tw - nw - 6.0, 12.0, false, head_color);
                }
                u.text(&state, tx, b.y + 34.0, tw, 13.0, false, c);
                u.focus_ring(k, b, 15.0);
                let join = format!("join{i}");
                let pressed = u.button(&join, r(b.x + b.w - 71.0, b.y + 12.0, 64.0, 40.0), Kind::Quiet, None, "Join", "", self.textures);
                u.named(id(&join), &tf!("Join {0}", s.name));
                if pressed {
                    let id = if self.store.instances.iter().any(|i| i.id == s.instance) { s.instance.clone() } else { self.store.settings.selected.clone() };
                    self.start(&id, Some(s.address.clone()));
                } else if chosen {
                    self.open(Sheet::Server(Some(*i)));
                }
            }
            if servers.is_empty() {
                u.text("Servers and friends' worlds", p.x + 22.0, p.y + 17.0, p.w - 130.0, 15.0, true, t.ink);
                u.text("Save one to join it from here", p.x + 22.0, p.y + 37.0, p.w - 130.0, 13.0, false, t.soft);
                if u.button("add server", r(p.x + p.w - 87.0, p.y + 15.0, 72.0, 40.0), Kind::Quiet, None, "Add", "", true) {
                    self.open(Sheet::Server(None));
                }
            }
            if !worlds.is_empty() {
                let wp = if side_by_side {
                    r(p.x + p.w + 14.0, y + (block_h - wh), 300.0, wh)
                } else {
                    r(48.0, y, panel_w, wh)
                };
                u.panel(wp, 22.0);
                for (n, (wname, more, realm)) in worlds.iter().enumerate() {
                    let b = r(wp.x + 8.0, wp.y + 8.0 + n as f32 * 54.0, wp.w - 16.0, 54.0);
                    u.text(wname, b.x + 14.0, b.y + 9.0, b.w - 92.0, 15.0, true, t.ink);
                    u.text(more, b.x + 14.0, b.y + 29.0, b.w - 92.0, 13.0, false, t.soft);
                    let wk = format!("home world {n}");
                    if shut && n + 1 == worlds.len() {
                        self.full_button(u, &wk, r(b.x + b.w - 71.0, b.y + 7.0, 64.0, 40.0), Kind::Quiet, None, "Join", "", true, "Playing on Realms");
                        continue;
                    }
                    if u.button(&wk, r(b.x + b.w - 71.0, b.y + 7.0, 64.0, 40.0), Kind::Quiet, None, if realm.is_some() { "Join" } else { "Play" }, "", self.textures && realm.as_ref().is_none_or(|r| r.open)) {
                        match realm {
                            Some(r) => self.join_realm(r),
                            None => self.start(&inst.id.clone(), Some(format!("world:{wname}"))),
                        }
                    }
                }
            }
            y -= 26.0;
        }
        y -= 64.0;
        let label = if it.is_some() { "Play" } else { "Create an instance" };
        let bw = u.button_width(label, true, true);
        if self.play_button(u, "play", r(48.0, y, bw, 64.0), if it.is_some() { "play" } else { "plus" }, label, it.as_ref()) {
            match &it {
                Some(i) => self.start(&i.id.clone(), None),
                None => self.open(Sheet::New),
            }
        }
        let mut bw = bw;
        if let Some(i) = it.as_ref().filter(|i| crate::client::fits(i)) {
            let cw = u.button_width("Client", false, true);
            let b = r(58.0 + bw, y, cw, 64.0);
            u.panel(b, 18.0);
            if u.button("home client", b.grow(-5.0), Kind::Ghost, None, "Client", "", true) {
                self.open_client(u, &i.id);
            }
            bw += cw + 10.0;
        }
        if let Some(i) = &it {
            // Beside Play; the others stand after it.
            let party = i.loader != Loader::Bedrock;
            if party {
                let b = r(58.0 + bw, y, 64.0, 64.0);
                u.panel(b, 18.0);
                if self.pals_news() {
                    u.fill(r(b.x + b.w - 15.0, b.y + 7.0, 8.0, 8.0), 4.0, u.theme.leaf);
                }
                if u.button("home party", b.grow(-5.0), Kind::Ghost, Some("friends"), "", "Play with friends", true) {
                    self.open_party(&i.id);
                }
            }
            let bw = if party { bw + 72.0 } else { bw };
            let b = r(58.0 + bw, y, 64.0, 64.0);
            u.panel(b, 18.0);
            if u.button("home folder", b.grow(-5.0), Kind::Ghost, Some("folder"), "", "Open folder", true) {
                self.folder(&i.id);
            }
            if !servers.is_empty() {
                let b = r(130.0 + bw, y, 64.0, 64.0);
                u.panel(b, 18.0);
                if u.button("more server", b.grow(-5.0), Kind::Ghost, Some("plus"), "", "Add a server", true) {
                    self.open(Sheet::Server(None));
                }
            }
            if self.store.instances.iter().any(|i| i.total_seconds >= 60) {
                let b = r(if servers.is_empty() { 130.0 } else { 202.0 } + bw, y, 64.0, 64.0);
                u.panel(b, 18.0);
                if u.button("recap", b.grow(-5.0), Kind::Ghost, Some("chart"), "", "Your time in Minecraft", true) {
                    self.open(Sheet::Recap);
                }
            }
        }
        let title = it.as_ref().map_or("Start your first world".to_string(), |i| i.name.clone());
        let line = it.as_ref().map_or("Choose a version and Overgrove fetches the rest.".to_string(), |i| format!("{}. {}.", describe(i), ago(i.last_played)));
        // These words lie on the sky, so they go by the sky and not by the theme.
        let (ink, soft) = self.on_sky();
        y -= 24.0 + 22.0;
        u.text(&line, 48.0, y, width + 60.0, 17.0, false, soft);
        let th = u.block_height(&title, width, big, true).min(big * 1.04 * 3.0);
        u.block(&title, 48.0, y - 10.0 - th, width, big, true, ink);
        // The floating number would run into a title this high.
        self.scene.number = y - 10.0 - th > 200.0;
        self.party_corner(u);
    }
    /// Colours for words that lie straight on the sky.
    fn on_sky(&self) -> ([f32; 4], [f32; 4]) {
        if if self.flat() { self.dark() } else { self.scene.day() < 0.5 } { (NIGHT.ink, NIGHT.soft) } else { (DAY.ink, hex(0x26352C)) }
    }
    fn folder(&mut self, id: &str) {
        if let Some(i) = self.store.instances.iter().find(|i| i.id == id && i.loader == Loader::Bedrock).cloned() {
            return self.bedrock_folder(&i);
        }
        let d = self.store.game_dir(id);
        if let Err(e) = std::fs::create_dir_all(&d) {
            self.say(tf!("That folder could not be opened: {0}", e));
        } else {
            win::open(&d);
        }
    }

    fn instances(&mut self, u: &mut Ui, g: &mut Gfx) {
        let t = u.theme;
        let [w, h] = u.size;
        let p = r(28.0, 96.0 - up(), (w * 0.4).min(440.0), h - 124.0 + up());
        u.panel(p, 28.0);
        let nw = u.button_width("New", true, false);
        u.field("find", r(p.x + 20.0, p.y + 20.0, p.w - 50.0 - nw, 44.0), &mut self.find, "Search name, version, loader, group", Some("search"));
        if u.button("new", r(p.x + p.w - 20.0 - nw, p.y + 20.0, nw, 44.0), Kind::Primary, Some("plus"), "New", "", true) {
            self.open(Sheet::New);
        }
        let mut groups: Vec<String> = self.store.instances.iter().map(|i| i.group.trim().to_string()).filter(|g| !g.is_empty()).collect();
        groups.sort();
        groups.dedup();
        if !self.group_filter.is_empty() && !groups.contains(&self.group_filter) {
            self.group_filter.clear();
        }
        let mut list_top = p.y + 78.0;
        if !groups.is_empty() {
            let mut gx = p.x + 20.0;
            let gy = p.y + 74.0;
            let aw = u.measure("All", 13.0, true) + 22.0;
            if self.choice(u, "All", r(gx, gy, aw, 30.0), self.group_filter.is_empty()) {
                self.group_filter.clear();
            }
            gx += aw + 6.0;
            for grp in &groups {
                let gw = u.measure(grp, 13.0, true) + 22.0;
                if gx + gw > p.x + p.w - 20.0 {
                    break;
                }
                if self.choice(u, grp, r(gx, gy, gw, 30.0), self.group_filter == *grp) {
                    self.group_filter = grp.clone();
                }
                gx += gw + 6.0;
            }
            list_top = p.y + 114.0;
        }
        let q = self.find.text.trim().to_lowercase();
        let list: Vec<Instance> = self
            .store
            .instances
            .iter()
            .filter(|i| {
                (self.group_filter.is_empty() || i.group.trim() == self.group_filter)
                    && (q.is_empty()
                        || i.name.to_lowercase().contains(&q)
                        || i.version.to_lowercase().contains(&q)
                        || i.loader.label().to_lowercase().contains(&q)
                        || i.group.to_lowercase().contains(&q))
            })
            .cloned()
            .collect();
        let view = r(p.x + 12.0, list_top, p.w - 24.0, p.y + p.h - 12.0 - list_top);
        if list.is_empty() {
            let s = if self.store.instances.is_empty() { "Nothing here yet. Choose New to make your first instance." } else { "No instance matches that filter." };
            u.block(s, view.x + 12.0, view.y + 14.0, view.w - 24.0, 15.0, false, t.soft);
        }
        let row_h = if self.store.settings.compact_instances { 54.0 } else { 74.0 };
        let icon_sz = if self.store.settings.compact_instances { 34.0 } else { 48.0 };
        let off = u.scroll("list", view, list.len() as f32 * row_h);
        u.clip_to(Some(view));
        for (n, i) in list.iter().enumerate() {
            let b = r(view.x, view.y + n as f32 * row_h - off, view.w, row_h);
            let k = id(&i.id);
            let (hover, _, chosen) = u.hit(k, b);
            let on = i.id == self.store.settings.selected;
            if on || hover {
                u.fill(b, 16.0, t.sunk);
            }
            self.block_icon(u, &i.biome, b.x + 12.0, b.y + (row_h - icon_sz) / 2.0, icon_sz);
            let tx = b.x + 24.0 + icon_sz;
            let sub = if i.group.trim().is_empty() {
                format!("{}, {}", describe(i), lower(&crate::lang::t(&ago(i.last_played))))
            } else {
                format!("{} · {} · {}", describe(i), i.group.trim(), lower(&crate::lang::t(&ago(i.last_played))))
            };
            if self.store.settings.compact_instances {
                u.text(&i.name, tx, b.y + 8.0, b.w - (tx - b.x) - 12.0, 15.0, true, t.ink);
                u.text(&sub, tx, b.y + 28.0, b.w - (tx - b.x) - 12.0, 12.5, false, t.soft);
            } else {
                u.text(&i.name, tx, b.y + 16.0, b.w - (tx - b.x) - 12.0, 17.0, true, t.ink);
                u.text(&sub, tx, b.y + 39.0, b.w - (tx - b.x) - 12.0, 14.0, false, t.soft);
            }
            self.row_progress(u, &i.id, b);
            u.focus_ring(k, b.grow(-3.0), 15.0);
            if chosen {
                self.select(&i.id);
            }
        }
        u.clip_to(None);

        let Some(i) = self.current().cloned() else { return };
        if self.manage.tab.is_some() {
            self.manage(u, g, r(p.x + p.w + 12.0, p.y, w - p.x - p.w - 40.0, p.h), &i);
            return;
        }
        let iw = (w - p.w - 84.0).min(640.0);
        // In a narrow window the name gets a row of its own above the buttons.
        let low = if iw < 560.0 { 52.0 } else { 0.0 };
        let c = r(w - 28.0 - iw, h - 28.0 - 188.0 - low, iw, 188.0 + low);
        u.panel(c, 28.0);
        let row = c.y + 24.0 + low;
        let pw = u.button_width("Play", true, false);
        let mut x = c.x + c.w - 24.0 - pw;
        if self.play_button(u, "play this", r(x, row, pw, 44.0), "play", "Play", Some(&i)) {
            self.start(&i.id, None);
        }
        let bw_build = u.button_width("Build island", false, false);
        x -= bw_build + 6.0;
        if u.button("build island", r(x, row, bw_build, 44.0), Kind::Quiet, None, "Build island", "Customize this island in 3D", self.textures) {
            self.open_island_editor(g);
        }
        if i.loader != Loader::Bedrock {
            x -= 50.0;
            if u.button("party this", r(x, row, 44.0, 44.0), Kind::Quiet, Some("friends"), "", "Play with friends", true) {
                self.open_party(&i.id);
            }
        }
        for (key, icon, tip) in [("manage", "gear", "Mods, worlds and options"), ("this folder", "folder", "Open folder"), ("remove", "trash", "Delete instance")] {
            x -= 50.0;
            if u.button(key, r(x, row, 44.0, 44.0), Kind::Quiet, Some(icon), "", tip, true) {
                if icon == "folder" { self.folder(&i.id) } else if icon == "gear" { self.tab(manage::Tab::Content) } else { self.open(Sheet::Remove(i.id.clone())) }
            }
        }
        let tw = if low > 0.0 { c.w - 48.0 } else { x - c.x - 38.0 };
        u.text(&i.name, c.x + 24.0, c.y + 20.0, tw, 22.0, true, t.ink);
        let m = i.total_seconds / 60;
        let total = if m == 0 { ago(i.last_played) } else if m < 60 { tf!("{0} played", count(m, "minute")) } else { tf!("{0} played", count(m / 60, "hour")) };
        u.text(&total, c.x + 24.0, c.y + 48.0, tw, 14.0, false, t.soft);
        let cw = (c.w - 48.0 - 30.0) / 6.0;
        for (n, (key, name)) in PLACES.iter().enumerate() {
            let b = r(c.x + 24.0 + n as f32 * (cw + 6.0), c.y + 88.0 + low, cw, 78.0);
            let k = id(key) ^ 11;
            let (hover, _, chosen) = u.hit(k, b);
            let on = i.biome == *key;
            if on || hover {
                u.fill(b, 16.0, t.sunk);
            }
            self.block_icon(u, key, b.x + cw / 2.0 - 20.0, b.y + 8.0, 40.0);
            let size = if cw < 84.0 { 11.5 } else { 13.0 };
            u.centred(name, r(b.x + 2.0, b.y + 51.0, b.w - 4.0, 20.0), size, on, if on { t.ink } else { t.soft });
            u.focus_ring(k, b, 16.0);
            if chosen && !on {
                self.record(|i| i.biome = key.to_string());
            }
        }
    }

    /// Opens the live log.
    fn watch(&mut self, name: String, what: Watch) {
        self.watching = Some(what);
        self.console_lines.clear();
        self.console_poll = Instant::now() - std::time::Duration::from_secs(5);
        self.console_cpu = (0, Instant::now(), 0.0);
        self.console_end = true;
        self.open(Sheet::Console(name));
    }
    /// The steps so far, and below them what the game itself says.
    fn read_console(&mut self, what: &Watch) {
        self.console_poll = Instant::now();
        let steps = match what {
            Watch::Game(l, ..) => l.steps(),
            Watch::Job(j) => j.steps.clone(),
        };
        self.console_lines.clone_from(&steps.lock().unwrap_or_else(|e| e.into_inner()));
        let Watch::Game(run, at, began) = what else { return };
        // A log from an earlier game is not news.
        let began = std::time::UNIX_EPOCH + std::time::Duration::from_secs(*began);
        let written = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).ok().filter(|t| *t >= began);
        let log = [self.store.game_dir(at).join("logs").join("latest.log"), self.store.log_path(at)].into_iter().find(|p| written(p).is_some());
        if let Some(mut f) = log.and_then(|p| std::fs::File::open(p).ok()) {
            use std::io::{Read, Seek};
            let len = f.metadata().map_or(0, |m| m.len());
            let _ = f.seek(std::io::SeekFrom::Start(len.saturating_sub(120 << 10)));
            let mut buf = Vec::new();
            let _ = f.read_to_end(&mut buf);
            self.console_lines.extend(String::from_utf8_lossy(&buf).lines().map(|l| l.replace('\t', "    ").chars().take(320).collect()));
        }
        if let Some(cpu_ms) = run.cpu_time_ms() {
            let elapsed_ms = self.console_cpu.1.elapsed().as_millis() as f32;
            if self.console_cpu.0 > 0 && elapsed_ms > 100.0 {
                self.console_cpu.2 = (cpu_ms.saturating_sub(self.console_cpu.0) as f32 / elapsed_ms * 100.0).clamp(0.0, 999.0);
            }
            (self.console_cpu.0, self.console_cpu.1) = (cpu_ms, Instant::now());
        }
    }
    fn console_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, end: f32) {
        let t = u.theme;
        let Some(what) = self.watching.clone() else { return };
        if self.console_poll.elapsed().as_secs_f32() >= 0.5 {
            self.read_console(&what);
        }
        let (stats, running, stop) = match &what {
            Watch::Game(run, ..) => {
                let s = run.status();
                match s.phase {
                    Phase::Playing => {
                        let ram = run.memory_mb().map_or_else(|| "--".into(), |m| format!("{m} MB"));
                        let up = run.seconds_played();
                        (tf!("Memory {0}, processor {1}%, open for {2}m {3}s", ram, format_args!("{:.0}", self.console_cpu.2), up / 60, up % 60), true, "Stop")
                    }
                    Phase::Preparing | Phase::Installing | Phase::Starting => (s.text, true, "Cancel"),
                    _ => (s.text, false, "Stop"),
                }
            }
            Watch::Job(j) => {
                let on = self.jobs.list.iter().any(|k| k.is(j));
                (if on { "Working" } else { "Finished" }.into(), on, "Cancel")
            }
        };
        u.fill(r(x, y, iw, 48.0), 15.0, t.sunk);
        let sw = u.button_width(stop, false, false);
        let cw = u.button_width("Copy", false, false);
        u.text(&stats, x + 14.0, y + 16.0, iw - sw - cw - 36.0, 13.5, true, t.ink);
        if u.button("console copy", r(x + iw - sw - cw - 14.0, y + 7.0, cw, 34.0), Kind::Quiet, None, "Copy", "", !self.console_lines.is_empty()) {
            let ok = win::copy(&crate::report::clean(&self.console_lines.join("\r\n")));
            self.say(if ok { "Copied, without your Windows user name." } else { "Another program is using the clipboard. Try again." });
        }
        if u.button("console stop", r(x + iw - sw - 8.0, y + 7.0, sw, 34.0), Kind::Quiet, None, stop, "", running) {
            match &what {
                Watch::Game(run, ..) => run.cancel(),
                Watch::Job(j) => j.cancel(),
            }
        }
        let log_box = r(x, y + 58.0, iw, end - (y + 58.0));
        u.fill(log_box, 15.0, t.sunk);
        let inner = r(log_box.x + 12.0, log_box.y + 10.0, log_box.w - 20.0, log_box.h - 20.0);
        const ROW: f32 = 18.0;
        let all = self.console_lines.len() as f32 * ROW;
        let last = (all - inner.h).max(0.0);
        if self.console_end {
            u.scroll_to("console lines", last);
        }
        let off = u.scroll("console lines", inner, all);
        // Scrolling up holds the page still; scrolling back to the end follows the log again.
        self.console_end = if u.wheel != 0.0 { u.wheel < 0.0 && last - off < 100.0 } else { self.console_end || last - off < 2.0 };
        u.clip_to(Some(inner));
        for (n, l) in self.console_lines.iter().enumerate().skip((off / ROW) as usize).take((inner.h / ROW) as usize + 2) {
            let bad = l.contains("ERROR") || l.contains("FATAL") || l.contains("Exception");
            u.text(l, inner.x, inner.y + n as f32 * ROW - off, inner.w - 8.0, 12.5, false, if bad { t.bad } else { t.ink });
        }
        u.clip_to(None);
    }
    fn launching(&mut self, u: &mut Ui) {
        let t = u.theme;
        if self.launch.is_none() {
            if self.background_runs.is_empty() {
                return;
            }
            (u.alpha, u.live) = (1.0, true);
            let mut open_console = None;
            for (idx, run) in self.background_runs.iter().enumerate() {
                let label = tf!("Playing {0}", run.name);
                let sw = u.button_width("Stop", false, false);
                let lw = u.measure(&label, 14.0, true).min(240.0);
                let pw = lw + sw + 52.0;
                let p = r(u.size[0] - 28.0 - pw, u.size[1] - 28.0 - 52.0 - idx as f32 * 60.0, pw, 52.0);
                u.panel(p, 20.0);
                let pill_key = id(&format!("bg pill {}", run.id));
                let (hover, _, chosen) = u.hit(pill_key, r(p.x, p.y, p.w - sw - 16.0, p.h));
                if hover {
                    u.fill(r(p.x + 4.0, p.y + 4.0, p.w - sw - 20.0, p.h - 8.0), 16.0, t.sunk);
                    u.tip(p, "Open live console & stats");
                }
                u.text(&label, p.x + 18.0, p.y + 18.0, lw + 4.0, 14.0, true, t.ink);
                if u.button(&format!("stop bg {idx}"), r(p.x + p.w - 12.0 - sw, p.y + 8.0, sw, 36.0), Kind::Quiet, None, "Stop", "", true) {
                    run.launch.cancel();
                } else if chosen {
                    open_console = Some((run.name.clone(), Watch::Game(run.launch.clone(), run.id.clone(), run.started)));
                }
            }
            if let Some((name, what)) = open_console {
                self.watch(name, what);
            }
            return;
        }
        let on = self.launch.is_some() && self.sheet.is_none();
        let a = u.ease(id("launching"), on as i32 as f32);
        if a < 0.02 {
            return;
        }
        (u.alpha, u.live) = (a.min(1.0), on);
        let s = self.launch.as_ref().map(|l| l.status());
        let playing = s.as_ref().is_some_and(|s| s.phase == Phase::Playing);
        let verb = match s.as_ref().map(|s| &s.phase) {
            Some(Phase::Playing) => "Playing",
            Some(Phase::Installing) => "Installing",
            _ => "Opening",
        };
        let title = format!("{} {}", crate::lang::t(verb), self.playing);
        let how = s.as_ref().and_then(|s| match s.phase {
            Phase::Preparing => Some(progress::How::Step(0, 3)),
            Phase::Installing => Some(progress::How::Share(s.progress / 0.9)),
            Phase::Starting => Some(progress::How::Step(2, 3)),
            _ => None,
        });
        let text = s.as_ref().map_or(String::new(), |s| s.text.clone());
        let words = if playing { tf!("{0}Overgrove rests until you come back.", self.playing_as) } else { progress::words(&text).to_string() };
        let th = u.block_height(&title, 372.0, 26.0, true);
        let ph = th + if how.is_some() { 122.0 + progress::HEIGHT + 8.0 } else { 122.0 };
        let p = r(28.0, u.size[1] - 28.0 - ph, 420.0, ph);
        u.panel(p, 26.0);
        u.block(&title, p.x + 24.0, p.y + 22.0, 372.0, 26.0, true, t.ink);
        u.text(&words, p.x + 24.0, p.y + 28.0 + th, 372.0, 15.0, false, t.soft);
        if let Some(how) = how {
            self.progress_bar(u, &format!("launch {}", self.launch_started), &title, how, &text, p.x + 24.0, p.y + 56.0 + th, 372.0);
        }
        let label = if playing { "Stop the game" } else { "Cancel" };
        let bw = u.button_width(label, false, false);
        if u.button("stop", r(p.x + 24.0, p.y + ph - 62.0, bw, 42.0), Kind::Quiet, None, label, "", true) {
            if let Some(l) = &self.launch {
                l.cancel();
            }
        }
        let mut x = p.x + 34.0 + bw;
        let lw = u.button_width("Logs", true, false);
        if u.button("logs", r(x, p.y + ph - 62.0, lw, 42.0), Kind::Quiet, Some("log"), "Logs", "", true) {
            if let Some(l) = self.launch.clone() {
                self.watch(self.playing.clone(), Watch::Game(l, self.playing_id.clone(), self.launch_started));
            }
        }
        x += lw + 10.0;
        if playing {
            let back_w = u.button_width("Back", true, false);
            if u.button("back", r(x, p.y + ph - 62.0, back_w, 42.0), Kind::Quiet, Some("back"), "Back", "", true) {
                if let Some(launch) = self.launch.take() {
                    self.background_runs.push(RunningInstance {
                        id: self.playing_id.clone(),
                        name: self.playing.clone(),
                        launch,
                        started: self.launch_started,
                        since: self.since.take(),
                    });
                    self.minimized_for_launch = false;
                    self.scene.act(Act::Idle);
                }
            }
        }
    }
    fn note(&mut self, u: &mut Ui) {
        if let Some(n) = &self.note {
            if *n != self.note_shown || self.note_left <= 0.0 {
                self.note_left = 5.0 + n.0.len() as f32 * 0.05;
            }
            self.note_shown = n.clone();
        }
        let on = self.note.is_some();
        let a = u.ease(id("note"), on as i32 as f32);
        if a < 0.02 {
            return;
        }
        (u.alpha, u.live) = (a.min(1.0), on && self.sheet.is_none());
        let (words, mut log) = self.note_shown.clone();
        // Bedrock keeps no log that could be shown.
        log.take_if(|l| self.store.instances.iter().any(|i| i.id == *l && i.loader == Loader::Bedrock));
        let t = u.theme;
        let lw = if log.is_some() { u.button_width("Open log", false, false) + 6.0 } else { 0.0 };
        let tw = u.measure(&words, 15.0, false).min(620.0 - lw - 86.0) + 1.0;
        let hh = (u.block_height(&words, tw, 15.0, false) + 34.0).max(60.0);
        let pw = tw + lw + 86.0;
        let lift = u.ease(id("note lift"), if self.jobs.list.is_empty() || self.launch.is_some() { 0.0 } else { 90.0 });
        let p = r((u.size[0] - pw) / 2.0, u.size[1] - (hh + 28.0) * a - lift, pw, hh);
        // A failure with a log stays until it is closed; the rest leave once they can have been read.
        if on && log.is_none() && !p.has(u.mouse) {
            self.note_left -= u.dt;
            if self.note_left <= 0.0 {
                self.note = None;
            }
        }
        u.fill(p.grow(6.0), 24.0, [t.ink[0], t.ink[1], t.ink[2], 0.10]);
        u.panel(p, 18.0);
        let text = u.block_height(&words, tw, 15.0, false);
        u.block(&words, p.x + 22.0, p.y + (hh - text) / 2.0, tw, 15.0, false, if log.is_some() { t.bad } else { t.ink });
        let y = p.y + (hh - 40.0) / 2.0;
        if let Some(i) = log {
            if u.button("log", r(p.x + pw - 54.0 - lw, y, lw - 6.0, 40.0), Kind::Quiet, None, "Open log", "", true) {
                let l = self.store.log_path(&i);
                if l.exists() { win::open(&l) } else { self.say("The game stopped before it wrote a log.") }
            }
        }
        if u.button("close note", r(p.x + pw - 50.0, y, 40.0, 40.0), Kind::Ghost, Some("close"), "", "Close", true) {
            self.note = None;
        }
    }

    fn sheet(&mut self, u: &mut Ui, g: &Gfx) {
        let on = self.sheet.is_some();
        let fresh = std::mem::replace(&mut self.sheet_fresh, false);
        let a = u.ease(id("sheet"), on as i32 as f32).clamp(0.0, 1.0);
        let Some(s) = self.sheet_shown.clone() else { return };
        if a < 0.02 {
            return;
        }
        let t = u.theme;
        let [w, h] = u.size;
        // Not on its first frame: the click that opened it would also press what is now under the mouse.
        (u.alpha, u.live) = (a, on && !fresh && self.menu.is_none());
        u.fill(r(0.0, 0.0, w, h), 0.0, [0.03, 0.05, 0.08, 0.38]);
        // The top row still moves the window.
        u.over |= !chrome::on() || u.mouse[1] > chrome::ROW;
        let ph = match s { Sheet::New => h - 48.0, Sheet::Copy(_) => (h - 60.0).min(700.0), Sheet::Versions | Sheet::Settings => (h - 60.0).min(620.0), Sheet::Accounts => (h - 60.0).min(540.0), Sheet::Console(..) | Sheet::Import | Sheet::Earlier | Sheet::Changes | Sheet::List(_) | Sheet::Version(_) => (h - 60.0).min(560.0), Sheet::Hunt => 380.0, Sheet::Danger => 280.0, Sheet::Doctor => 360.0, Sheet::Shared => 340.0, Sheet::Recap => (h - 60.0).min(72.0 + recap::CARD[1] + 92.0), Sheet::Report => (h - 60.0).min(580.0), Sheet::Optimize => 370.0, Sheet::Player => 212.0, Sheet::Server(_) => 306.0, Sheet::PublicServers | Sheet::Gallery => (h - 60.0).min(620.0), Sheet::Remove(_) => 206.0, Sheet::Needs(..) => 284.0, Sheet::Loader(..) => 256.0, Sheet::Invite => (h - 60.0).min(520.0), Sheet::Hosting => 230.0, Sheet::AddOn(_) => 224.0, Sheet::Friends => (h - 60.0).min(520.0), Sheet::News => (h - 60.0).min(620.0), Sheet::SafeStart(..) => 270.0, Sheet::Compare => self.compare.tall.max(452.0).min((h - 60.0).min(680.0)) };
        let pw = match s { Sheet::Console(..) => 640.0, Sheet::New | Sheet::Versions | Sheet::Settings | Sheet::Accounts | Sheet::Import | Sheet::Report | Sheet::Earlier | Sheet::Changes | Sheet::List(_) | Sheet::Version(_) | Sheet::Hunt | Sheet::Recap | Sheet::Invite | Sheet::Friends | Sheet::News => 540.0, Sheet::Compare => 640.0, Sheet::PublicServers | Sheet::Gallery => 640.0, _ => 480.0f32 }.min(w - 40.0);
        let p = r((w - pw) / 2.0, (h - ph) / 2.0 + 12.0 * (1.0 - a), pw, ph);
        u.panel(p, 28.0);
        let (x, iw) = (p.x + 24.0, pw - 48.0);
        let title = match &s {
            Sheet::New => "New instance",
            Sheet::Settings => "Settings",
            Sheet::Accounts => "Accounts",
            Sheet::Console(name) => name.as_str(),
            Sheet::Optimize => "Optimize",
            Sheet::Report => "Report a bug",
            Sheet::Import => "Bring in an instance",
            Sheet::Player => "Copy a player's skin",
            Sheet::Server(None) => "Add a server",
            Sheet::Server(Some(_)) => "Edit server",
            Sheet::PublicServers => "Public servers",
            Sheet::Gallery => "Island gallery",
            Sheet::Remove(_) => "Delete this instance?",
            Sheet::Needs(..) => "Sign in to use this",
            Sheet::Loader(..) => "Add a mod loader?",
            Sheet::Earlier => "Earlier mod setups",
            Sheet::Changes => "What's new",
            Sheet::News => "What's new",
            Sheet::SafeStart(..) => "Start without the client?",
            Sheet::List(None) => "New list",
            Sheet::List(Some(_)) => "Change this list",
            Sheet::Version(_) | Sheet::Versions => "Change Minecraft version",
            Sheet::Hunt => "Find the broken mod",
            Sheet::Danger => "This mod looks dangerous",
            Sheet::Doctor => "This world is damaged",
            Sheet::Shared => "A world you host in turns",
            Sheet::Recap => "Your time in Minecraft",
            Sheet::Invite => "A friend's invite",
            Sheet::Hosting => "Your server is running",
            Sheet::Copy(_) if self.copy.choose_from => "Copy from another instance",
            Sheet::Copy(_) => "Copy to another instance",
            Sheet::Compare => "Compare settings",
            Sheet::AddOn(_) => "Add this to Bedrock?",
            Sheet::Friends => "Play with friends",
        };
        u.text(title, x, p.y + 24.0, iw - 50.0, 24.0, true, t.ink);
        if u.button("close sheet", r(p.x + pw - 62.0, p.y + 18.0, 42.0, 42.0), Kind::Ghost, Some("close"), "", "Close", true) {
            self.sheet = None;
        }
        let foot = p.y + ph - 68.0;
        match s {
            Sheet::New => self.new_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Friends => self.friends_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Settings => self.settings_sheet(u, x, p.y + 72.0, iw, p.y + ph - 20.0),
            Sheet::Accounts => self.accounts_sheet(u, x, p.y + 72.0, iw, p.y + ph - 20.0),
            Sheet::AddOn(f) => self.add_on_sheet(u, &f, x, p.y + 72.0, iw, foot),
            Sheet::Copy(from) => self.copy_sheet(u, &from, x, p.y + 72.0, iw, foot),
            Sheet::Console(_) => self.console_sheet(u, x, p.y + 70.0, iw, p.y + ph - 24.0),
            Sheet::Optimize => self.optimize_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Report => self.report_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Import => self.import_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Earlier => self.earlier_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Changes => self.changes_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::List(at) => self.list_sheet(u, x, p.y + 72.0, iw, foot, at),
            Sheet::Versions => self.versions_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Version(to) => self.version_sheet(u, x, p.y + 72.0, iw, foot, &to),
            Sheet::Hunt => self.hunt_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Doctor => self.doctor_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Shared => self.shared_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Danger => self.danger_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Recap => self.recap_sheet(u, g, x, p.y + 72.0, iw, foot),
            Sheet::Invite => self.invite_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Hosting => self.hosting_sheet(u, x, p.y + 72.0, iw, foot),
            Sheet::Player => {
                let enter = u.field("player", r(x, p.y + 76.0, iw, 46.0), &mut self.name, "Minecraft name or skin URL", None);
                let ok = self.name.text.trim().len() >= 2;
                if u.button("get player", r(x, foot, iw, 48.0), Kind::Primary, None, "Copy the skin", "", ok) || enter && ok {
                    self.skin_by_player(self.name.text.trim().to_string());
                }
            }
            Sheet::PublicServers => self.servers_sheet(u, x, p.y + 72.0, iw, p.y + ph - 20.0),
            Sheet::Gallery => self.islands_sheet(u, x, p.y + 72.0, iw, p.y + ph - 20.0),
            Sheet::Server(at) => {
                u.field("server name", r(x, p.y + 76.0, iw, 44.0), &mut self.name, "Name", None);
                let enter = u.field("server address", r(x, p.y + 130.0, iw, 44.0), &mut self.address, "Address, such as play.example.com", None);
                let ok = !self.address.text.trim().is_empty() && !self.address.text.trim().contains(char::is_whitespace);
                u.text("Starts with the instance you have chosen now.", x, p.y + 188.0, iw, 13.0, false, t.soft);
                let bw = if at.is_some() { iw - 116.0 } else { iw - 150.0 };
                if at.is_none() && u.button("public list", r(x + iw - 140.0, foot, 140.0, 48.0), Kind::Quiet, None, "Public servers", "", true) {
                    self.open(Sheet::PublicServers);
                }
                if u.button("save server", r(x, foot, bw, 48.0), Kind::Primary, None, "Save", "", ok) || (enter && ok) {
                    let address = self.address.text.trim().to_string();
                    let name = if self.name.text.trim().is_empty() { address.clone() } else { self.name.text.trim().to_string() };
                    let s = Server { name, address, instance: self.store.settings.selected.clone() };
                    match at {
                        Some(i) if i < self.store.settings.servers.len() => self.store.settings.servers[i] = s,
                        _ => self.store.settings.servers.insert(0, s),
                    }
                    self.pinged = None;
                    self.sheet = None;
                    self.save();
                }
                if let Some(i) = at {
                    if u.button("forget server", r(x + iw - 106.0, foot, 106.0, 48.0), Kind::Quiet, None, "Remove", "", true) && i < self.store.settings.servers.len() {
                        self.store.settings.servers.remove(i);
                        self.sheet = None;
                        self.save();
                    }
                }
            }
            Sheet::Compare => self.compare_sheet(u, x, p.y + 68.0, iw, foot),
            Sheet::News => self.news_sheet(u, x, p.y + 68.0, iw, foot),
            Sheet::SafeStart(of, join) => self.safe_start_sheet(u, x, p.y + 72.0, iw, foot, of, join),
            Sheet::Loader(kind, project, title) => {
                let n = self.current().map_or(String::new(), |i| i.name.clone());
                u.block(&tf!("{0} runs Minecraft without mods. {1} needs a loader. Fabric suits most mods.", n, title), x, p.y + 72.0, iw, 15.0, false, t.soft);
                let mut bx = x;
                for l in &Loader::ALL[1..] {
                    let bw = u.measure(l.label(), 15.0, true) + 34.0;
                    if self.choice(u, l.label(), r(bx, p.y + 124.0, bw, 42.0), self.loader == *l) {
                        self.loader = *l;
                    }
                    bx += bw + 6.0;
                }
                if u.button("use loader", r(x, foot, iw, 48.0), Kind::Primary, None, &tf!("Use {0}", self.loader.label()), "", true) {
                    let l = self.loader;
                    self.record(|i| (i.loader, i.loader_version) = (l, None));
                    self.sheet = None;
                    self.install(kind, &project, &title, None);
                }
            }
            Sheet::Remove(i) => {
                let n = self.store.instances.iter().find(|x| x.id == i).map_or(String::new(), |i| i.name.clone());
                let bedrock = self.store.instances.iter().any(|x| x.id == i && x.loader == Loader::Bedrock);
                let words = if bedrock { tf!("{0} leaves Overgrove. The game, its worlds and its packs stay as they are.", n) } else { tf!("{0} moves to the Recycle Bin, with its worlds and mods.", n) };
                u.block(&words, x, p.y + 72.0, iw, 15.0, false, t.soft);
                let half = (iw - 8.0) / 2.0;
                if u.button("keep", r(x, foot, half, 48.0), Kind::Quiet, None, "Keep it", "", true) {
                    self.sheet = None;
                }
                if u.button("really remove", r(x + half + 8.0, foot, half, 48.0), Kind::Danger, None, "Delete", "", true) {
                    self.sheet = None;
                    if self.in_use(&i) {
                        return;
                    }
                    if let Err(e) = self.store.remove(&i) {
                        self.say(e);
                    }
                    let next = self.store.instances.first().map_or(String::new(), |i| i.id.clone());
                    if self.current().is_none() {
                        self.select(&next);
                    }
                }
            }
            Sheet::Needs(what, play) => {
                let play = play.filter(|p| self.store.instances.iter().any(|i| i.id == p.0 && has_demo(&i.version))).or_else(|| Some((self.demo_instance()?, None)));
                let words = tf!("{0} needs a Microsoft account that owns Minecraft. {1}", what, if play.is_some() { "Sign in, or try Minecraft's free demo, which has limits." } else { "Sign in to use it." });
                u.block(&words, x, p.y + 72.0, iw, 15.0, false, t.soft);
                let half = if play.is_some() { (iw - 8.0) / 2.0 } else { iw };
                if u.button("not now", r(x, foot, iw, 48.0), Kind::Ghost, None, "Not now", "", true) {
                    self.sheet = None;
                }
                let up = foot - 56.0;
                if u.button("prompt signin", r(x, up, half, 48.0), Kind::Primary, None, "Sign in with Microsoft", "", true) {
                    self.sheet = None;
                    self.open(Sheet::Accounts);
                    if !crate::config::MICROSOFT_APP.is_empty() {
                        self.sign_in();
                    }
                }
                if let Some((to, join)) = play && u.button("prompt demo", r(x + half + 8.0, up, half, 48.0), Kind::Quiet, None, "Try the demo", "", true) {
                    self.sheet = None;
                    self.start_confirmed(&to, join, true);
                }
            }
        }
        if !fresh && on && self.menu.is_none() && u.click.is_some_and(|began| !p.has(began) && !p.has(u.mouse)) {
            self.sheet = None;
        }
    }
    /// A box that shows a choice and opens where to make another.
    fn opens(&mut self, u: &mut Ui, key: &str, b: Rect, name: &str, words: &str) -> bool {
        let (k, t) = (id(key), u.theme);
        let (hover, _, chosen) = u.hit(k, b);
        u.fill(b, 13.0, if hover { t.hover } else { t.sunk });
        u.text(words, b.x + 14.0, b.y + (b.h - 19.0) / 2.0, b.w - 46.0, 15.0, true, t.ink);
        u.icon("down", b.x + b.w - 30.0, b.y + (b.h - 18.0) / 2.0, 18.0, t.soft);
        u.named(k, &format!("{name}: {words}"));
        u.focus_ring(k, b, 13.0);
        chosen
    }
    /// A button that opens a list. Gives the newly chosen place in it.
    fn dropdown(&mut self, u: &mut Ui, key: &str, b: Rect, name: &str, items: &[String], at: usize) -> Option<usize> {
        let k = id(key);
        if self.opens(u, key, b, name, items.get(at).map_or("", |i| i)) && !items.is_empty() {
            self.menu = Some(Menu { key: k, from: b, items: items.to_vec(), at, fresh: true, locked: usize::MAX });
        }
        self.picked.take_if(|p| p.0 == k).map(|p| p.1)
    }
    fn menu(&mut self, u: &mut Ui) {
        let Some(m) = &mut self.menu else { return };
        let fresh = std::mem::replace(&mut m.fresh, false);
        (u.alpha, u.live) = (1.0, !fresh);
        let t = u.theme;
        const ROW: f32 = 38.0;
        let (below, above) = (u.size[1] - m.from.y - m.from.h - 20.0, m.from.y - 20.0);
        let want = m.items.len() as f32 * ROW + 12.0;
        let room = if want > below && above > below { above } else { below };
        let h = want.min(room).min(420.0);
        let y = if room == below { m.from.y + m.from.h + 6.0 } else { m.from.y - 6.0 - h };
        let w = m.from.w.max(200.0);
        let p = r(m.from.x.min(u.size[0] - w - 10.0), y, w, h);
        u.fill(p.grow(7.0), 23.0, [0.0, 0.0, 0.0, 0.10]);
        u.panel(p, 17.0);
        u.over = true;
        let view = r(p.x + 6.0, p.y + 6.0, p.w - 12.0, p.h - 12.0);
        let (key, items, at, locked) = (m.key, m.items.clone(), m.at, m.locked);
        if fresh {
            let target = if at < items.len() { (at as f32 - 2.0).max(0.0) * ROW } else { 0.0 };
            u.scroll_to("menu", target);
        }
        let off = u.scroll("menu", view, items.len() as f32 * ROW);
        u.clip_to(Some(view));
        let first = (off / ROW) as usize;
        let mut done = None;
        for (n, i) in items.iter().enumerate().skip(first).take((view.h / ROW) as usize + 2) {
            let b = r(view.x, view.y + n as f32 * ROW - off, view.w, ROW);
            let k = key ^ (n as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15);
            let (hover, _, chosen) = u.hit(k, b);
            if hover || n == at {
                u.fill(b, 12.0, t.sunk);
            }
            u.text(i, b.x + 12.0, b.y + 10.0, b.w - 44.0, 15.0, n == at, t.ink);
            if n == at {
                u.icon("check", b.x + b.w - 28.0, b.y + 10.0, 18.0, t.leaf_ink);
                u.state(k, true);
            } else if n >= locked {
                u.icon("lock", b.x + b.w - 27.0, b.y + 11.0, 16.0, t.soft);
                u.named(k, &format!("{}. {}", crate::lang::t(i), crate::lang::t(LOCKED)));
            }
            u.focus_ring(k, b.grow(-3.0), 10.0);
            if chosen {
                done = Some(n);
            }
        }
        u.clip_to(None);
        if let Some(n) = done {
            self.picked = Some((key, n));
            self.menu = None;
        } else if !fresh && u.click.is_some() && !p.has(u.mouse) {
            self.menu = None;
        }
    }
    fn choice(&self, u: &mut Ui, n: &str, b: Rect, on: bool) -> bool {
        let t = u.theme;
        let k = id(n) ^ 31;
        let (hover, _, chosen) = u.hit(k, b);
        if on || hover {
            u.fill(b, 13.0, if on { t.ink } else { t.sunk });
        }
        u.state(k, on);
        u.centred(n, b, 15.0, true, if on { t.panel } else { t.ink });
        u.focus_ring(k, b, 13.0);
        chosen
    }
    /// A place no other instance has yet, so they are easy to tell apart.
    fn free_biome(&self) -> String {
        let used = |p: &str| self.store.instances.iter().any(|i| i.biome == p);
        PLACES.iter().map(|p| p.0).find(|p| !used(p)).unwrap_or(PLACES[self.store.instances.len() % 6].0).into()
    }
    /// Test steps, one a line: see main.rs.
    pub fn script(&mut self, step: &str) {
        let (a, b) = step.split_once(' ').unwrap_or((step, ""));
        match a {
            "home" => self.go(Page::Home),
            "friends" => self.friends_demo(b),
            "invite" => self.read_invite(b),
            "instances" => self.go(Page::Instances),
            "skins" => self.go(Page::Skins),
            "browse" => self.go(Page::Browse),
            "find" => self.browse.text.set(b),
            "tour" => self.start_tour(),
            "news" => self.open(Sheet::News),
            "safestart" => self.open(Sheet::SafeStart(self.store.settings.selected.clone(), None)),
            "map" => self.open_map(b),
            "maprow" => self.map_press(b),
            "update" => if let Some(n) = self.newer.clone() { self.update_now(n) },
            "borderless" => self.store.settings.borderless = b != "off",
            "performance" => self.store.settings.performance = b != "off",
            "accent" => {
                self.store.settings.accent = b.into();
                if let Some(c) = crate::ui::colour(b) {
                    self.accent.set(c);
                }
            }
            "button" => self.window_button = b.parse().unwrap_or(0),
            "remember" => self.remember_window(),
            "packs" => self.kind(crate::modrinth::Kind::ModPack),
            "kind" => self.kind(crate::modrinth::Kind::ALL[b.parse::<usize>().unwrap_or(0) % 5]),
            "detail" => self.first_detail(b.parse().unwrap_or(0)),
            "get" => self.first_install(),
            "play" => self.start(&self.store.settings.selected.clone(), None),
            "stop" => {
                if let Some(l) = &self.launch {
                    l.cancel()
                }
            }
            "new" => self.open(Sheet::New),
            "loader" => self.loader = Loader::ALL[b.parse::<usize>().unwrap_or(0) % Loader::ALL.len()],
            "versions" => self.open(Sheet::Versions),
            "group" => self.fresh.kind = b.parse().unwrap_or(0),
            "seek" => self.fresh.find.set(b),
            "import" => self.open(Sheet::Import),
            "optimize" => if b == "go" { self.optimize() } else if b == "undo" { self.unoptimize() } else { self.open(Sheet::Optimize) },
            "report" => self.report(None),
            "part" => self.part = [settings::Part::Game, settings::Part::Look, settings::Part::Island, settings::Part::Overgrove, settings::Part::About][b.parse::<usize>().unwrap_or(0) % 5],
            "tab" => self.tab([manage::Tab::Content, manage::Tab::Worlds, manage::Tab::Pictures, manage::Tab::Log, manage::Tab::Options, manage::Tab::Friends, manage::Tab::Client][b.parse::<usize>().unwrap_or(0) % 7]),
            "check" => self.check_updates(),
            "paint" => self.edit(Some(&self.store.settings.skin.clone())),
            "dab" => self.dab(),
            "rail" => self.rail = [Rail::Skins, Rail::Outfits, Rail::Capes][b.parse::<usize>().unwrap_or(0) % 3],
            "player" => self.skin_by_player(b.into()),
            "install" => self.begin_install(),
            "create" => self.create(),
            "version" => self.version = Some(b.into()),
            "wear" => { if let Some(k) = self.skins.get(b.parse::<usize>().unwrap_or(0)).map(|s| s.key.clone()) { self.wear(&k, None) } }
            "bring" => self.bring(b.into()),
            "pick" => self.select(b),
            "menu" => self.menu = Some(Menu { key: 1, from: r(500.0, 200.0, 240.0, 42.0), items: (1..40).map(|n| format!("Item {n}")).collect(), at: 4, fresh: true, locked: usize::MAX }),
            "text" => self.store.settings.text_size = b.into(),
            "asked" => {
                let (id, join) = b.split_once(' ').map_or((b, None), |(i, j)| (i, Some(j.to_string())));
                self.asked(desktop::Ask { id: id.into(), join });
            }
            "tray" => if b == "show" { desktop::show(self.hwnd) } else { desktop::hide(self.hwnd) },
            "realms" => self.realms = vec![Realm { id: 1, name: "Our Realm".into(), owner: "alex".into(), open: true, expired: false, version: "26.4.1".into() }],
            "earlier" => self.open(Sheet::Earlier),
            "hunt" => self.open(Sheet::Hunt),
            "demo" => self.start_confirmed(&self.store.settings.selected.clone(), None, true),
            "needs" => { self.may(b); }
            "logs" => match self.launch.clone() {
                Some(l) => self.watch(self.playing.clone(), Watch::Game(l, self.playing_id.clone(), self.launch_started)),
                None => if let Some((name, job)) = self.jobs.first() { self.watch(name, Watch::Job(job)) },
            },
            "recap" => self.open(Sheet::Recap),
            "year" => self.year_script(b),
            "search" => self.find_step(b),
            "copy" => self.copy_step(b),
            "copyfrom" => self.fresh.from = Some(b.into()),
            "compare" => { let (a, b) = b.split_once(' ').unwrap_or((b, "")); self.open_compare(a, Some(b).filter(|b| !b.is_empty())) }
            "bedrock" => self.bedrock_step(b),
            "card" => self.card_to = Some(b.into()),
            "mcto" => self.open(Sheet::Version(b.into())),
            "list" => self.open(Sheet::List(b.parse().ok())),
            "changes" => if let Some(i) = self.items.iter().find(|i| i.newer.is_some()).cloned() { self.show_changes(&i) },
            "settings" => {
                if b == "look" {
                    self.part = settings::Part::Look;
                }
                self.open(Sheet::Settings);
            }
            "accounts" => self.open(Sheet::Accounts),
            "server" => self.open(Sheet::Server(None)),
            "publicservers" => self.open(Sheet::PublicServers),
            "gallery" => self.open(Sheet::Gallery),
            "useisland" => self.use_listed(b.parse().unwrap_or(0)),
            "shareisland" => if let Some(f) = self.current().and_then(|i| island::load_island(&self.store.root, &i.id)) { self.share_island(&f) },
            "close" => (self.sheet, self.note) = (None, None),
            "biome" => self.record(|i| i.biome = b.into()),
            "act" => self.scene.act(match b { "build" => Act::Build, "light" => Act::Light, "enter" => Act::Enter, _ => Act::Idle }),
            "progress" => self.scene.progress = b.parse().unwrap_or(0.0),
            _ => {}
        }
    }
}
