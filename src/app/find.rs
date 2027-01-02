//! Ctrl+K: one box over pages, instances, worlds, servers, settings and actions.
//! Everything is gathered when it opens and dropped when it closes.
use crate::lang::tf;
use super::{manage::Tab, settings::Part, *};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    NewInstance,
    Import,
    AddAccount,
    AddServer,
    PublicServers,
    Gallery,
    Dark,
    Light,
    Folder,
    Repair,
    Optimize,
    Report,
    Recap,
    Photo,
    Copy,
    Bedrock,
    AddOns,
    News,
    Tour,
    CopyFrom,
    Compare,
}

#[derive(Clone)]
enum Go {
    Page(Page),
    /// A label in Settings.
    Setting(Part, &'static str),
    /// The offline profile, which the accounts sheet locks by itself.
    Accounts(&'static str),
    /// A label in the chosen instance's options: the Java page or the general one.
    Instance(bool, &'static str),
    InstanceTab(Tab),
    /// The Client tab, on its mod packs.
    Packs,
    Act(Act),
    Open(String),
    World(String, String),
    Server(String, String),
}

/// Every page, setting and action: what it is called, other words for it, and where it goes.
/// A new page or setting is one line here.
const TABLE: &[(&str, &str, Go)] = &[
    ("Home", "start play island", Go::Page(Page::Home)),
    ("Instances", "my games installations profiles", Go::Page(Page::Instances)),
    ("Browse", "mods modpacks resource packs shaders download modrinth curseforge", Go::Page(Page::Browse)),
    ("Skins", "skin cape outfit wardrobe character namemc", Go::Page(Page::Skins)),
    ("Memory for Minecraft", "ram allocate gigabytes heap", Go::Setting(Part::Game, "Memory for Minecraft")),
    ("Default Java arguments", "jvm flags options", Go::Setting(Part::Game, "Default Java arguments")),
    ("While you play", "close minimize tray hide launcher after launch", Go::Setting(Part::Game, "While you play")),
    ("Start Minecraft in full screen", "fullscreen window", Go::Setting(Part::Game, "Start Minecraft in full screen")),
    ("Show my skin in Minecraft", "cape offline", Go::Setting(Part::Game, "Show my skin in Minecraft")),
    ("Check new mods for malware", "virus antivirus safety scan dangerous", Go::Setting(Part::Game, "Check new mods for malware")),
    ("Theme", "dark light mode appearance night new year 2027 party fireworks", Go::Setting(Part::Look, "Theme")),
    ("Text size", "font scale bigger smaller accessibility", Go::Setting(Part::Look, "Text size")),
    ("Accent colour", "color green blue pink", Go::Setting(Part::Look, "Accent colour")),
    ("Borderless window", "title bar frame", Go::Setting(Part::Look, "Borderless window")),
    ("Recent worlds on Home", "quick play cards", Go::Setting(Part::Look, "Recent worlds on Home")),
    ("Compact instance list", "small rows dense", Go::Setting(Part::Look, "Compact instance list")),
    ("Language", "translate translation vietnamese tieng viet", Go::Setting(Part::Look, "Language")),
    ("Sky time of day", "sunset night live clock island", Go::Setting(Part::Island, "Sky time of day")),
    ("Motion", "animations reduce accessibility", Go::Setting(Part::Island, "Motion")),
    ("Weather", "rain snow", Go::Setting(Part::Island, "Weather")),
    ("Animals", "pets mobs island", Go::Setting(Part::Island, "Animals")),
    ("Trophies", "achievements awards island", Go::Setting(Part::Island, "Trophies")),
    ("Island grows with you", "play time hours rewards island", Go::Setting(Part::Island, "Island grows with you")),
    ("Follow the seasons", "autumn winter spring snow halloween christmas hemisphere", Go::Setting(Part::Island, "Follow the seasons")),
    ("Performance mode", "launcher speed battery low power lighter optimization island off", Go::Setting(Part::Overgrove, "Performance mode")),
    ("Use the graphics card", "gpu hardware acceleration", Go::Setting(Part::Overgrove, "Use the graphics card")),
    ("Updates to Overgrove", "upgrade new version automatic", Go::Setting(Part::Overgrove, "Look for updates to Overgrove")),
    ("Beta versions", "early preview test unstable new", Go::Setting(Part::Overgrove, "Get beta versions")),
    ("Proxy", "network school work internet connection", Go::Setting(Part::Overgrove, "Proxy")),
    ("Show in Discord", "rich presence status", Go::Setting(Part::Overgrove, "Show in Discord")),
    ("Overgrove's files", "data folder logs backups", Go::Setting(Part::Overgrove, "Overgrove's files")),
    ("About Overgrove", "version source privacy licence", Go::Setting(Part::About, "Overgrove")),
    ("What's new", "update changes release notes news version", Go::Act(Act::News)),
    ("Take the tour", "help guide start tutorial introduction", Go::Act(Act::Tour)),
    ("Host a world in turns", "shared world friends take turns onedrive hosting", Go::InstanceTab(Tab::Worlds)),
    ("World doctor", "check repair damaged broken corrupt world", Go::InstanceTab(Tab::Worlds)),
    ("Cloud backups", "backup copy onedrive dropbox folder save worlds", Go::Setting(Part::Overgrove, "Copy world backups to a cloud folder")),
    ("Overgrove client", "hud coordinates zoom waypoints mod features", Go::InstanceTab(Tab::Client)),
    ("Mod packs", "sodium performance animations textures survival inventory builder litematica", Go::Packs),
    ("Offline profile", "local account username", Go::Accounts("Offline profile")),
    ("Instance name", "rename", Go::Instance(false, "Name")),
    ("Instance group", "folder category sort", Go::Instance(false, "Group")),
    ("Minecraft version", "change update downgrade", Go::Instance(false, "Minecraft version")),
    ("Mod loader", "fabric forge quilt neoforge", Go::Instance(false, "Mod loader")),
    ("Instance memory", "ram allocate", Go::Instance(false, "Its own amount of memory")),
    ("Instance full screen", "fullscreen", Go::Instance(false, "Start in full screen")),
    ("Back up before launch", "automatic auto backup safety", Go::Instance(false, "Auto-backup latest world before launch")),
    ("Window size", "resolution width height", Go::Instance(false, "Window size, if you want a fixed one")),
    ("Java runtime", "jdk jre", Go::Instance(true, "Java runtime. Leave Auto and Overgrove picks the right one")),
    ("Instance Java arguments", "jvm flags", Go::Instance(true, "Extra Java arguments, for people who know what they need")),
    ("Installed mods", "content resource packs shaders updates disable", Go::InstanceTab(Tab::Content)),
    ("Worlds and backups", "saves world map time machine restore timeline", Go::InstanceTab(Tab::Worlds)),
    ("Screenshots", "pictures photos images", Go::InstanceTab(Tab::Pictures)),
    ("Play with friends", "host server multiplayer invite code hosting lan", Go::InstanceTab(Tab::Friends)),
    ("Game log", "crash error fix problems console", Go::InstanceTab(Tab::Log)),
    ("Minecraft Bedrock", "windows pocket mcpe add-ons addons mcpack mcaddon mcworld edition", Go::Act(Act::Bedrock)),
    ("Find add-ons", "bedrock curseforge mcaddon mcpack download", Go::Act(Act::AddOns)),
    ("New instance", "create add install copy settings new instance same settings", Go::Act(Act::NewInstance)),
    ("Bring in an instance", "import mrpack zip modpack other launcher", Go::Act(Act::Import)),
    ("Add an account", "sign in log in microsoft login", Go::Act(Act::AddAccount)),
    ("Add a server", "multiplayer ip address", Go::Act(Act::AddServer)),
    ("Public servers", "server list multiplayer find join", Go::Act(Act::PublicServers)),
    ("Island gallery", "share download island community", Go::Act(Act::Gallery)),
    ("Dark mode", "theme night", Go::Act(Act::Dark)),
    ("Light mode", "theme day", Go::Act(Act::Light)),
    ("Open instance folder", "explorer files directory game folder", Go::Act(Act::Folder)),
    ("Repair game files", "fix broken verify crash", Go::Act(Act::Repair)),
    ("Optimize", "fps performance boost faster lag sodium", Go::Act(Act::Optimize)),
    ("Report a problem", "bug feedback help issue", Go::Act(Act::Report)),
    ("Your time in Minecraft", "playtime stats recap hours", Go::Act(Act::Recap)),
    ("Copy to another instance", "transfer worlds key bindings controls copy settings servers", Go::Act(Act::Copy)),
    ("Copy from another instance", "copy settings import keys options", Go::Act(Act::CopyFrom)),
    ("Compare settings", "difference diff two instances options keys", Go::Act(Act::Compare)),
    ("Photo mode", "picture pose screenshot wallpaper", Go::Act(Act::Photo)),
];

/// In the order ties are broken.
const GROUPS: [&str; 5] = ["Instances", "Worlds and servers", "Go to", "Settings", "Actions"];
const EACH: usize = 6;
const ROW: f32 = 46.0;
const HEAD: f32 = 28.0;

struct Item {
    title: String,
    sub: String,
    name: Vec<String>,
    more: Vec<String>,
    group: usize,
    go: Go,
}

#[derive(Default)]
pub struct Find {
    field: Field,
    items: Vec<Item>,
    hits: Vec<usize>,
    /// What the hits were worked out for.
    of: Option<String>,
    at: usize,
    mouse: [f32; 2],
    opened: u64,
}

/// What the pages underneath must not see while the box is open.
pub struct Held {
    keys: Vec<Key>,
    asked: Vec<u64>,
    typed: Vec<(u64, String)>,
    click: Option<[f32; 2]>,
    press: Option<[f32; 2]>,
    rclick: Option<[f32; 2]>,
    rpress: Option<[f32; 2]>,
    mouse: [f32; 2],
    wheel: f32,
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

fn item(group: usize, title: &str, sub: String, more: &str, go: Go) -> Item {
    // Under a setting the subtitle only says which instance, which is not what the setting is about.
    let mut found_by = if group < 2 { format!("{more} {sub}") } else { more.to_string() };
    // In another language, what is shown can be searched for too.
    if let Some(t) = crate::lang::tr(title).filter(|_| group >= 2) {
        found_by = format!("{found_by} {t}");
    }
    Item { name: words(title), more: words(&found_by), title: title.into(), sub, group, go }
}

fn group_of(go: &Go) -> usize {
    match go {
        Go::Page(_) | Go::InstanceTab(_) | Go::Packs => 2,
        Go::Act(_) => 4,
        _ => 3,
    }
}

/// One letter wrong, missing, extra or swapped.
fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[same..], &b[same..]);
    let tail = |i: usize, j: usize| x.get(i..).unwrap_or_default() == y.get(j..).unwrap_or_default();
    tail(1, 1) || tail(1, 0) || tail(0, 1) || x.len() > 1 && y.len() > 1 && x[0] == y[1] && x[1] == y[0] && tail(2, 2)
}

fn one(q: &str, w: &str) -> u32 {
    let n = q.chars().count();
    if w == q {
        10
    } else if w.starts_with(q) {
        8
    } else if n >= 3 && w.contains(q) {
        4
    } else if n >= 4 && (near(q, w) || near(q, &w.chars().take(n).collect::<String>())) {
        3
    } else {
        0
    }
}

/// Every word asked for must be found, in any order. The title counts double.
fn score(q: &[String], i: &Item) -> Option<u32> {
    let mut sum = 0;
    for (n, q) in q.iter().enumerate() {
        let best = |of: &[String]| of.iter().map(|w| one(q, w)).max().unwrap_or(0);
        let s = (best(&i.name) * 2).max(best(&i.more));
        if s == 0 {
            return None;
        }
        sum += s + u32::from(i.name.get(n).is_some_and(|w| w.starts_with(q.as_str()))) * 3;
    }
    Some(sum)
}

/// The best few of each group, the group with the best one first.
fn rank(query: &str, items: &[Item]) -> Vec<usize> {
    let q = words(query);
    let mut groups: Vec<Vec<(u32, usize)>> = vec![Vec::new(); GROUPS.len()];
    for (n, i) in items.iter().enumerate() {
        // Before anything is typed: the latest instances and the usual things to do.
        let s = if q.is_empty() { matches!(i.go, Go::Open(_) | Go::Act(Act::NewInstance | Act::AddAccount | Act::Dark | Act::Report)).then_some(1) } else { score(&q, i) };
        if let Some(s) = s {
            // The player's own things come before a setting that matches as well.
            groups[i.group].push((s + if !q.is_empty() && i.group < 2 { 5 } else { 0 }, n));
        }
    }
    for g in &mut groups {
        g.sort_by_key(|h| std::cmp::Reverse(h.0));
        g.truncate(EACH);
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.first().map_or(0, |h| h.0)));
    groups.into_iter().flatten().map(|h| h.1).collect()
}

/// Folder names of every world, latest played first.
// shortcut: the folder's name, not the one inside level.dat; read that if players rename worlds in game and can't find them.
fn worlds(games: &[(usize, PathBuf)]) -> Vec<(usize, String)> {
    let mut all = Vec::new();
    for (i, game) in games {
        for e in std::fs::read_dir(Path::new(game).join("saves")).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if let Ok(m) = e.path().join("level.dat").metadata() {
                if !name.starts_with(".overgrove-") {
                    all.push((m.modified().ok(), *i, name));
                }
            }
        }
    }
    all.sort_by_key(|w| std::cmp::Reverse(w.0));
    all.into_iter().map(|w| (w.1, w.2)).collect()
}

impl App {
    fn open_find(&mut self) {
        let mut mine: Vec<&Instance> = self.store.instances.iter().collect();
        mine.sort_by_key(|i| std::cmp::Reverse(i.last_played));
        let mut items: Vec<Item> = mine.iter().map(|i| item(0, &i.name, describe(i), &format!("instance {}", i.group), Go::Open(i.id.clone()))).collect();
        for s in &self.store.settings.servers {
            let of = if s.instance.is_empty() { self.current().map(|i| i.id.clone()).unwrap_or_default() } else { s.instance.clone() };
            items.push(item(1, &s.name, tf!("Server · {0}", s.address), "join multiplayer", Go::Server(of, s.address.clone())));
        }
        let chosen = self.current().map(|i| i.name.clone());
        let bedrock = self.bedrock_now().is_some();
        for (title, more, go) in TABLE {
            let sub = match go {
                Go::InstanceTab(_) | Go::Packs | Go::Instance(..) | Go::Act(Act::Folder | Act::Repair | Act::Optimize | Act::Copy | Act::CopyFrom | Act::Compare) => chosen.clone().unwrap_or_default(),
                _ => String::new(),
            };
            // What belongs to an instance needs one.
            if chosen.is_none() && matches!(go, Go::InstanceTab(_) | Go::Packs | Go::Instance(..) | Go::Act(Act::Folder | Act::Repair | Act::Optimize | Act::Copy | Act::CopyFrom | Act::Compare)) {
                continue;
            }
            // The client's tab is only there for some instances.
            if matches!(go, Go::InstanceTab(Tab::Client)) && !self.current().is_some_and(crate::client::fits) {
                continue;
            }
            let fits = match go {
                Go::InstanceTab(t) => super::bedrock::has_tab(*t),
                Go::Instance(_, words) => matches!(*words, "Name" | "Group"),
                Go::Packs => false,
                Go::Act(Act::Repair | Act::Optimize | Act::Copy | Act::CopyFrom | Act::Compare) => false,
                _ => true,
            };
            if bedrock && !fits {
                continue;
            }
            items.push(item(group_of(go), title, sub, more, go.clone()));
        }
        let games: Vec<(usize, PathBuf)> = mine.iter().enumerate().map(|(n, i)| (n, self.store.game_dir(&i.id))).collect();
        let of: Vec<(String, String)> = mine.iter().map(|i| (i.id.clone(), i.name.clone())).collect();
        // Worlds that arrive after the box was closed and opened again are not for this one.
        static OPENED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let opened = OPENED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.finder = Some(Box::new(Find { items, opened, mouse: [-1.0; 2], ..Default::default() }));
        self.later(
            move || worlds(&games),
            move |a, found| {
                let Some(f) = a.finder.as_mut().filter(|f| f.opened == opened) else { return };
                f.items.extend(found.into_iter().map(|(n, w)| item(1, &w, tf!("World in {0}", of[n].1), "join play", Go::World(of[n].0.clone(), w.clone()))));
                f.of = None;
            },
        );
    }

    pub(super) fn find_button(&mut self, u: &mut Ui, b: Rect) {
        u.panel(b, 16.0);
        if u.button("find", b.grow(-4.0), Kind::Ghost, Some("search"), "", "Find anything (Ctrl+K)", true) {
            self.open_find();
        }
    }

    /// Before the pages are drawn: Ctrl+K, and keeping input from them while the box is open.
    pub(super) fn find_hold(&mut self, u: &mut Ui) -> Option<Held> {
        let touring = self.notes.tour.is_some();
        if self.welcome.is_none() && !touring && u.keys.contains(&Key::Find) {
            u.keys.retain(|k| *k != Key::Find);
            if self.finder.take().is_none() {
                self.open_find();
            } else {
                u.focus = None;
            }
        }
        (self.finder.is_some() || touring).then(|| Held {
            keys: std::mem::take(&mut u.keys),
            asked: std::mem::take(&mut u.asked),
            typed: std::mem::take(&mut u.typed),
            click: u.click.take(),
            press: u.press.take(),
            rclick: u.rclick.take(),
            rpress: u.rpress.take(),
            mouse: std::mem::replace(&mut u.mouse, [-1.0; 2]),
            wheel: std::mem::take(&mut u.wheel),
        })
    }

    /// After the pages: the box itself.
    pub(super) fn find_ui(&mut self, u: &mut Ui, held: Option<Held>) {
        let fresh = held.is_none();
        if let Some(h) = held {
            (u.keys, u.asked, u.typed, u.click, u.press, u.rclick, u.rpress, u.mouse, u.wheel) = (h.keys, h.asked, h.typed, h.click, h.press, h.rclick, h.rpress, h.mouse, h.wheel);
        }
        let Some(mut f) = self.finder.take() else { return };
        let t = u.theme;
        let [w, h] = u.size;
        // Not on its first frame: the click that opened it would also press what is now under the mouse.
        (u.alpha, u.live) = (1.0, !fresh);
        u.cover();
        u.over = true;
        u.fill(r(0.0, 0.0, w, h), 0.0, [0.03, 0.05, 0.08, 0.38]);

        let (mut up, mut down, mut enter, mut second, mut leave) = (0, 0, false, false, false);
        if !fresh {
            u.keys.retain(|k| {
                match k {
                    Key::Up => up += 1,
                    Key::Down => down += 1,
                    Key::Enter => enter = true,
                    Key::Second => second = true,
                    Key::Escape => leave = true,
                    Key::Tab(back) => *(if *back { &mut up } else { &mut down }) += 1,
                    _ => return true,
                }
                false
            });
        }

        let pw = 640.0_f32.min(w - 40.0);
        let (x, y) = ((w - pw) / 2.0, 84.0);
        let heads = |f: &Find| f.hits.iter().enumerate().filter(|(n, i)| *n == 0 || f.items[f.hits[n - 1]].group != f.items[**i].group).count();
        let tall = f.hits.len() as f32 * ROW + heads(&f) as f32 * HEAD;
        let room = (h - y - 110.0).max(ROW);
        let vh = if f.hits.is_empty() { ROW } else { tall.min(room) };
        let p = r(x, y, pw, 74.0 + vh + 10.0);
        u.panel(p, 24.0);
        u.focus = Some(id("find box"));
        u.field("find box", r(x + 14.0, y + 14.0, pw - 28.0, 46.0), &mut f.field, "Find anything", Some("search"));
        if f.of.as_deref() != Some(f.field.text.as_str()) {
            // Worlds arriving must not move the choice away from what is being pointed at.
            let typed = f.of.as_ref().is_some_and(|of| *of != f.field.text);
            f.hits = rank(&f.field.text, &f.items);
            f.of = Some(f.field.text.clone());
            if typed {
                f.at = 0;
                u.scroll_to("find list", 0.0);
            }
        }
        let count = f.hits.len();
        f.at = f.at.min(count.saturating_sub(1));
        if count > 0 && up + down > 0 {
            f.at = (f.at + down + count * up - up) % count;
        }

        let view = r(x + 8.0, y + 72.0, pw - 16.0, vh);
        let content = f.hits.len() as f32 * ROW + heads(&f) as f32 * HEAD;
        let mut off = u.scroll("find list", view, content);
        u.clip_to(Some(view));
        let moved = u.mouse != f.mouse;
        f.mouse = u.mouse;
        let mut run = None;
        let mut line = view.y - off;
        let mut group = usize::MAX;
        for n in 0..f.hits.len() {
            let i = &f.items[f.hits[n]];
            if i.group != group {
                group = i.group;
                u.text(GROUPS[group], view.x + 14.0, line + 7.0, view.w - 28.0, 12.5, true, t.soft);
                line += HEAD;
            }
            let b = r(view.x, line, view.w - 8.0, ROW - 2.0);
            line += ROW;
            if n == f.at && up + down > 0 {
                if b.y < view.y {
                    off -= view.y - b.y + HEAD;
                    u.scroll_to("find list", off.max(0.0));
                } else if b.y + b.h > view.y + view.h {
                    off += b.y + b.h - view.y - view.h;
                    u.scroll_to("find list", off);
                }
            }
            let other = match i.go {
                Go::Open(_) => Some("Play"),
                Go::World(..) => Some("Map"),
                _ => None,
            };
            let mut inner = b;
            if let Some(words) = other {
                inner.w -= 76.0;
                if u.button(&format!("find second {n}"), r(b.x + b.w - 70.0, b.y + 5.0, 64.0, 34.0), Kind::Quiet, None, words, if words == "Play" { "Ctrl+Enter" } else { "World map (Ctrl+Enter)" }, true) {
                    run = Some((i.go.clone(), true));
                }
            }
            let k = id(&format!("find row {n}"));
            let (hover, _, chosen) = u.hit(k, inner);
            u.named(k, &format!("{}, {}, {}", i.title, i.sub, GROUPS[i.group]));
            u.state(k, n == f.at);
            if hover && moved {
                f.at = n;
            }
            if n == f.at {
                u.fill(b, 12.0, t.sunk);
            }
            let (name, sub) = (i.title.clone(), i.sub.clone());
            if sub.is_empty() {
                u.text(&name, b.x + 14.0, b.y + 12.0, inner.w - 28.0, 15.0, true, t.ink);
            } else {
                u.text(&name, b.x + 14.0, b.y + 4.0, inner.w - 28.0, 15.0, true, t.ink);
                u.text(&sub, b.x + 14.0, b.y + 24.0, inner.w - 28.0, 12.5, false, t.soft);
            }
            if chosen {
                run = Some((i.go.clone(), false));
            }
        }
        u.clip_to(None);
        if f.hits.is_empty() {
            u.text("Nothing found. Try another word.", view.x + 14.0, view.y + 10.0, view.w - 28.0, 14.0, false, t.soft);
        }
        if (enter || second) && count > 0 {
            let go = f.items[f.hits[f.at]].go.clone();
            let has = matches!(go, Go::Open(_) | Go::World(..));
            run = Some((go, second && has));
        }
        // The click that opened the box was outside it.
        leave |= !fresh && u.click.is_some_and(|began| !p.has(began) && !p.has(u.mouse));
        // Nothing drawn after this may act on the same input.
        u.keys.clear();
        if leave || run.is_some() {
            u.focus = None;
        } else {
            self.finder = Some(f);
        }
        if let Some((go, second)) = run {
            self.found(u, go, second);
        }
    }

    fn found(&mut self, u: &mut Ui, go: Go, second: bool) {
        (self.menu, self.sheet, self.map) = (None, None, None);
        if self.island_editor.take().is_some() {
            self.scene.island_edit = false;
        }
        let chosen = self.current().cloned();
        match go {
            Go::Page(p) => self.go(p),
            Go::Setting(part, words) => {
                self.part = part;
                self.open(Sheet::Settings);
                u.scroll_to("settings part", 0.0);
                u.mark = Some(Mark { words, left: 2.0 });
            }
            Go::Accounts(words) => {
                self.open(Sheet::Accounts);
                u.mark = Some(Mark { words, left: 2.0 });
            }
            Go::Instance(java, words) => {
                self.show_instance(u, chosen.map(|i| i.id), Tab::Options);
                self.manage.java_page = java;
                u.mark = Some(Mark { words, left: 2.0 });
            }
            Go::InstanceTab(tab) => self.show_instance(u, chosen.map(|i| i.id), tab),
            Go::Packs => {
                self.client.category = crate::client::features().categories.len() + 1;
                self.show_instance(u, chosen.map(|i| i.id), Tab::Client);
            }
            Go::Open(of) if second => self.start(&of, None),
            Go::Open(of) => self.show_instance(u, Some(of), Tab::Content),
            Go::World(of, world) if second => {
                self.show_instance(u, Some(of), Tab::Worlds);
                self.open_map(&world);
            }
            Go::World(of, world) => self.start(&of, Some(format!("world:{world}"))),
            Go::Server(of, address) => self.start(&of, Some(address)),
            Go::Act(a) => match (a, chosen) {
                (Act::NewInstance, _) => self.open(Sheet::New),
                (Act::Import, _) => self.open(Sheet::Import),
                (Act::Bedrock, _) => self.bedrock_go(),
                (Act::AddOns, _) => self.find_add_ons(),
                (Act::AddAccount, _) => self.open(Sheet::Accounts),
                (Act::AddServer, _) => self.open(Sheet::Server(None)),
                (Act::PublicServers, _) => self.open(Sheet::PublicServers),
                (Act::Gallery, _) => self.open(Sheet::Gallery),
                (Act::Dark | Act::Light, _) => {
                    self.store.settings.theme_mode = if a == Act::Dark { "dark" } else { "light" }.into();
                    self.store.settings.party = false;
                    self.save();
                }
                (Act::Report, _) => self.report(None),
                (Act::News, _) => self.open(Sheet::News),
                (Act::Tour, _) => self.start_tour(),
                (Act::Recap, _) => self.open(Sheet::Recap),
                (Act::Photo, _) => self.open_photo(),
                (Act::Folder, Some(i)) => self.folder(&i.id),
                (Act::Repair, Some(i)) => self.repair(&i),
                (Act::Optimize, Some(_)) => self.open(Sheet::Optimize),
                (Act::Copy, Some(i)) => self.open_copy(&i.id),
                (Act::CopyFrom, Some(i)) => self.open_copy_from(&i.id),
                (Act::Compare, Some(i)) => self.open_compare(&i.id, None),
                _ => {}
            },
        }
    }

    pub(super) fn show_instance(&mut self, u: &mut Ui, of: Option<String>, tab: Tab) {
        let Some(of) = of else { return };
        self.select(&of);
        self.go(Page::Instances);
        u.scroll_to("managed", 0.0);
        self.manage.java_page = false;
        self.tab(tab);
    }

    /// For test scripts: "search words".
    pub(super) fn find_step(&mut self, ui_keys: &str) {
        if self.finder.is_none() {
            self.open_find();
        }
        if let Some(f) = self.finder.as_mut() {
            f.field.set(ui_keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Vec<Item> {
        TABLE.iter().map(|(t, m, g)| item(group_of(g), t, String::new(), m, g.clone())).collect()
    }
    fn first(q: &str, items: &[Item]) -> String {
        rank(q, items).first().map_or_else(String::new, |n| items[*n].title.clone())
    }

    #[test]
    fn typos_word_order_and_other_words() {
        let all = table();
        assert_eq!(first("ram", &all), "Memory for Minecraft");
        assert_eq!(first("memroy", &all), "Memory for Minecraft");
        assert_eq!(first("fps", &all), "Optimize");
        assert_eq!(first("mode dark", &all), "Dark mode");
        assert_eq!(first("cape", &all), "Skins");
        assert_eq!(first("trofies", &all), "");
        assert_eq!(first("trophis", &all), "Trophies");
        assert_eq!(first("zzzz", &all), "");
    }

    #[test]
    fn every_setting_in_the_table_is_on_its_page() {
        let (settings, options) = (concat!(include_str!("settings.rs"), include_str!("cloud.rs")), include_str!("manage.rs"));
        for (title, _, go) in TABLE {
            let (page, words) = match go {
                Go::Setting(_, w) | Go::Accounts(w) => (settings, w),
                Go::Instance(_, w) => (options, w),
                _ => continue,
            };
            assert!(page.contains(&format!("\"{words}\"")), "{title}: no label {words}");
        }
    }

    #[test]
    fn quick_with_two_thousand_worlds() {
        let root = std::env::temp_dir().join(format!("overgrove-find-test-{}", std::process::id()));
        let games: Vec<(usize, PathBuf)> = (0..100).map(|i| (i, root.join(i.to_string()))).collect();
        for (_, g) in &games {
            for w in 0..20 {
                std::fs::create_dir_all(g.join(format!("saves/World {w}"))).unwrap();
                std::fs::write(g.join(format!("saves/World {w}/level.dat")), "").unwrap();
            }
        }
        let start = std::time::Instant::now();
        let found = worlds(&games);
        let gathered = start.elapsed();
        assert_eq!(found.len(), 2000);
        let mut all = table();
        let start = std::time::Instant::now();
        all.extend(found.iter().map(|(i, w)| item(1, w, format!("World in {i}"), "join", Go::World(i.to_string(), w.clone()))));
        let built = start.elapsed();
        let start = std::time::Instant::now();
        assert!(!rank("wrold 1", &all).is_empty());
        println!("gathered {gathered:?} in the background, built {built:?}, one search {:?}", start.elapsed());
        let _ = std::fs::remove_dir_all(&root);
    }
}
