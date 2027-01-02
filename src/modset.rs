//! A whole mod setup at once: earlier ones to go back to, moving to another Minecraft, and the search for the mod that breaks the game.
use crate::lang::tf;
use crate::{
    modrinth::{self, Block, Item, Kind, Lock, Place, Version},
    net,
};
use overgrove_core::{Instance, Loader, Store};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const KEEP: usize = 6;

/// The mods, packs and shaders of an instance as they were.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Setup {
    pub why: String,
    pub version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    items: Vec<(Item, bool)>,
    /// Its folder, named after the time it was made.
    #[serde(skip)]
    pub at: PathBuf,
}
impl Setup {
    pub fn made(&self) -> SystemTime {
        let ms = self.at.file_name().and_then(|n| n.to_str()?.parse().ok()).unwrap_or(0);
        UNIX_EPOCH + std::time::Duration::from_millis(ms)
    }
    pub fn count(&self) -> usize {
        self.items.len()
    }
}
/// The same file under a second name costs no space, and stays when the first is replaced or removed.
fn twin(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))
}
/// A setup can arrive inside someone else's instance, so its file names are not trusted.
fn inside(file: &str) -> bool {
    !file.is_empty() && !file.contains(['\\', ':']) && file.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
}
impl Place {
    fn setups_folder(&self) -> PathBuf {
        self.list.with_file_name("setups")
    }
    /// Newest first.
    pub fn setups(&self) -> Vec<Setup> {
        let mut all: Vec<Setup> = fs::read_dir(self.setups_folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|d| Some(Setup { at: d.path(), ..serde_json::from_slice(&fs::read(d.path().join("setup.json")).ok()?).ok()? }))
            .collect();
        all.sort_by_key(|s| std::cmp::Reverse(s.made()));
        all
    }
    /// Remembers everything in the folders as it is now.
    pub fn keep(&self, i: &Instance, why: &str) -> Result<(), String> {
        let items = self.items();
        if items.is_empty() {
            return Ok(());
        }
        let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        while self.setups_folder().join(ms.to_string()).exists() {
            ms += 1;
        }
        let at = self.setups_folder().join(ms.to_string());
        let saved = (|| {
            fs::create_dir_all(&at)?;
            for (n, i) in items.iter().enumerate() {
                twin(&self.path(i), &at.join(n.to_string()))?;
            }
            let s = Setup { why: why.into(), version: i.version.clone(), loader: i.loader, loader_version: i.loader_version.clone(), items: items.into_iter().map(|i| { let off = i.off; (i, off) }).collect(), at: PathBuf::new() };
            // Last, so a setup that broke off halfway is never offered.
            fs::write(at.join("setup.json"), serde_json::to_vec(&s)?)
        })();
        if let Err(e) = saved {
            let _ = fs::remove_dir_all(&at);
            return Err(tf!("The mods could not be saved first, so nothing was changed: {0}", e));
        }
        for old in self.setups().iter().skip(KEEP) {
            let _ = fs::remove_dir_all(&old.at);
        }
        Ok(())
    }
    /// Puts an earlier setup back. What is there now has to be kept first.
    pub fn go_back(&self, s: &Setup) -> Result<(), String> {
        let lost = |e: std::io::Error| tf!("Not everything could be put back: {0}. Close the game and try again. Nothing is lost.", e);
        for (n, (i, _)) in s.items.iter().enumerate() {
            if !inside(&i.file) || !s.at.join(n.to_string()).is_file() {
                return Err("That earlier setup is damaged, so nothing was changed.".into());
            }
        }
        for i in self.items() {
            fs::remove_file(self.path(&i)).map_err(lost)?;
        }
        let place = Place { game: self.game.clone(), list: self.list.clone(), lock: Lock { mc: s.version.clone(), loader: s.loader } };
        let mut back = vec![];
        for (n, (i, off)) in s.items.iter().enumerate() {
            let to = self.game.join(&i.file);
            // A data pack's world may be gone by now.
            if let Some((w, _)) = i.file.strip_prefix("saves/").and_then(|f| f.split_once('/')) && !self.game.join("saves").join(w).exists() {
                continue;
            }
            fs::create_dir_all(to.parent().unwrap_or(&self.game)).map_err(lost)?;
            twin(&s.at.join(n.to_string()), &to).map_err(lost)?;
            back.push((i, *off));
        }
        self.change(|l| *l = back.iter().filter(|b| !b.0.project.is_empty()).map(|b| b.0.clone()).collect())?;
        for i in place.items() {
            if back.iter().any(|b| b.0.file == i.file && b.1 != i.off) {
                place.toggle(&i)?;
            }
        }
        Ok(())
    }
    /// Switches what `want` has an opinion on.
    pub fn arrange(&self, want: &dyn Fn(&Item) -> Option<bool>) -> Result<(), String> {
        for i in self.items() {
            if want(&i).is_some_and(|on| on == i.off) {
                self.toggle(&i)?;
            }
        }
        Ok(())
    }
    /// Brings everything to the Minecraft version in `lock`. Mods that have nothing for it are switched off, and named.
    pub fn move_over(&self, tick: &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> {
        if self.lock.loader == Loader::Horizon {
            return Ok(vec![]);
        }
        let (all, mut late) = (self.check()?, vec![]);
        for (n, i) in all.iter().enumerate() {
            let step = |t: &str, p: f32| tick(t, (n as f32 + p) / all.len() as f32);
            let mut ready = i.fits;
            if let Some(v) = &i.newer {
                let world = i.file.strip_prefix("saves/").and_then(|f| f.split_once('/')).map(|f| f.0);
                ready = match self.install(i.kind, &i.project, Some((**v).clone()), world, &step) {
                    Ok(_) => true,
                    // Something it needs isn't there yet, so it can't run either.
                    Err(e) if modrinth::says(&e, modrinth::NOT_FOR) || modrinth::says(&e, modrinth::CLASH) => false,
                    Err(e) => return Err(e),
                };
            }
            if !ready && i.kind == Kind::Mod {
                late.push(i.title.clone());
                if let Some(now) = self.items().iter().find(|x| x.file == i.file && !x.off) {
                    self.toggle(now)?;
                }
            }
        }
        Ok(late)
    }

    fn hunt_file(&self) -> PathBuf {
        self.list.with_file_name("hunt.json")
    }
    pub fn hunt(&self) -> Option<Hunt> {
        serde_json::from_slice(&fs::read(self.hunt_file()).ok()?).ok()
    }
    /// Switches the mods as this step of the search needs them. Saved first, so the way back is never lost.
    pub fn follow(&self, h: &Hunt) -> Result<(), String> {
        fs::write(self.hunt_file(), serde_json::to_vec(h).unwrap_or_default()).map_err(|e| tf!("The search could not be saved: {0}", e))?;
        self.arrange(&|i| h.was_on.contains(&i.file).then(|| h.on.contains(&i.file)))
    }
    pub fn end_hunt(&self, h: &Hunt, leave_off: bool) -> Result<(), String> {
        if !leave_off {
            self.arrange(&|i| h.was_on.contains(&i.file).then_some(true))?;
        }
        fs::remove_file(self.hunt_file()).map_err(|e| tf!("The search could not be ended: {0}", e))
    }
    pub fn new_hunt(&self) -> Hunt {
        // Without the internet the search still works, only without knowing which mods need which.
        let items = if self.lock.loader == Loader::Horizon { self.items() } else { self.check().unwrap_or_else(|_| self.items()) };
        let on: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Mod && !i.off).collect();
        let mut needs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for v in self.lock.loader.ne(&Loader::Horizon).then(|| modrinth::by_ids(&on.iter().map(|i| i.version.as_str()).filter(|v| !v.is_empty()).collect::<Vec<_>>(), false).unwrap_or_default()).unwrap_or_default() {
            let Some(me) = on.iter().find(|i| i.version == v.id) else { continue };
            for d in v.dependencies.iter().filter(|d| d.dependency_type == "required") {
                if let Some(other) = on.iter().find(|i| Some(&i.project) == d.project_id.as_ref()) {
                    needs.entry(me.file.clone()).or_default().insert(other.file.clone());
                }
            }
        }
        Hunt::new(on.iter().map(|i| i.file.clone()).collect(), needs)
    }
}

/// What changed in each version since the one an instance has, newest first.
pub fn changes(i: &Item, lock: &Lock) -> Result<Vec<Block>, String> {
    let to = i.newer.as_ref().ok_or("There is no newer version.")?;
    let all = modrinth::versions(&i.project, i.kind, Some(lock)).unwrap_or_default();
    let since = all.iter().find(|v| v.id == i.version).map(|v| v.date_published.clone());
    let mut ids = vec![to.id.as_str()];
    // Without the date of the old one, only the version it would become is sure to be news.
    if let Some(since) = &since {
        ids.extend(all.iter().filter(|v| v.id != to.id && v.date_published > *since && v.date_published < to.date_published).map(|v| v.id.as_str()).take(7));
    }
    let mut found = modrinth::by_ids(&ids, true)?;
    found.sort_by(|a: &Version, b| b.date_published.cmp(&a.date_published));
    let mut out = vec![];
    for v in found {
        out.push(Block::Title(v.version_number.clone()));
        let said = modrinth::plain(v.changelog.as_deref().unwrap_or(""));
        if said.is_empty() {
            out.push(Block::Text("Its author wrote nothing about this version.".into()));
        }
        // Their headings stay below the version's own.
        out.extend(said);
    }
    Ok(out)
}

/// The search for one mod that breaks the game: half of those still in question run, the rest are off.
/// shortcut: finds a single culprit; two mods that only break together end as "not one mod", and the player is told so.
#[derive(Clone, Serialize, Deserialize, Debug, Default, PartialEq)]
pub struct Hunt {
    pub round: u32,
    was_on: BTreeSet<String>,
    needs: BTreeMap<String, BTreeSet<String>>,
    pub suspects: BTreeSet<String>,
    cleared: BTreeSet<String>,
    pub on: BTreeSet<String>,
    /// `suspects` is the answer. The next game shows whether it is right.
    pub found: bool,
    /// The game broke without them too.
    pub wrong: bool,
}
impl Hunt {
    fn new(on: BTreeSet<String>, needs: BTreeMap<String, BTreeSet<String>>) -> Hunt {
        let mut h = Hunt { suspects: on.clone(), was_on: on, needs, ..Default::default() };
        h.next();
        h
    }
    pub fn total(&self) -> usize {
        self.was_on.len()
    }
    /// Starts still to come, about.
    pub fn left(&self) -> u32 {
        (self.suspects.len().max(1) as f32).log2().ceil() as u32
    }
    fn with_needs(&self, m: &str) -> BTreeSet<String> {
        let (mut all, mut todo) = (BTreeSet::new(), vec![m.to_string()]);
        while let Some(m) = todo.pop() {
            if all.insert(m.clone()) {
                todo.extend(self.needs.get(&m).into_iter().flatten().cloned());
            }
        }
        all
    }
    fn next(&mut self) {
        self.round += 1;
        let half = (self.suspects.len() / 2).max(1);
        let mut groups: Vec<BTreeSet<String>> = self.suspects.iter().map(|s| self.with_needs(s)).collect();
        groups.sort_by_key(|g| g.intersection(&self.suspects).count());
        let mut run: BTreeSet<String> = BTreeSet::new();
        for g in groups {
            let more: BTreeSet<String> = run.union(&g).cloned().collect();
            if run.is_empty() || more.intersection(&self.suspects).count() <= half {
                run = more;
            }
        }
        // Mods that all need each other can't be told apart.
        self.found = self.suspects.is_subset(&run);
        self.on = if self.found {
            self.was_on.iter().filter(|m| self.with_needs(m).is_disjoint(&self.suspects)).cloned().collect()
        } else {
            run.union(&self.cleared).cloned().collect()
        };
    }
    /// What the last game did.
    pub fn answer(&mut self, broke: bool) {
        if self.found {
            self.wrong = broke;
            return;
        }
        let ran: BTreeSet<String> = self.suspects.intersection(&self.on).cloned().collect();
        if broke {
            self.suspects = ran;
        } else {
            self.suspects.retain(|s| !ran.contains(s));
            self.cleared.extend(ran);
        }
        self.next();
    }
}

/* ---------- share codes ---------- */
/// Everything a friend needs to build the same instance: what it runs on, and which Modrinth versions are in it.
#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Shared {
    n: String,
    v: String,
    l: Loader,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lv: Option<String>,
    /// Nine letters each: what it is (a capital for one that is off), then Modrinth's version id.
    #[serde(default)]
    m: String,
    /// Horizon's own mods, by name; a minus for one that is off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    h: Vec<String>,
    /// Lines of Minecraft's options.txt, only those in SHARED.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    o: Vec<String>,
}
const CODE: &str = "OGM1:";
const KINDS: [(char, Kind); 3] = [('m', Kind::Mod), ('r', Kind::ResourcePack), ('s', Kind::Shader)];
/// How the game looks and feels. Nothing about the player, their servers or their keys. "version" says how to read the rest.
const SHARED: [&str; 16] = ["version", "renderDistance", "simulationDistance", "graphicsMode", "graphicsPreset", "ao", "biomeBlendRadius", "maxFps", "enableVsync", "guiScale", "fov", "gamma", "renderClouds", "particles", "mipmapLevels", "entityShadows"];
/// These end up in folder names and web addresses.
fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() < 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c)) && !s.contains("..")
}
fn shareable(line: &str) -> bool {
    line.split_once(':').is_some_and(|(k, v)| SHARED.contains(&k) && v.len() < 24 && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_\"".contains(c)))
}

impl Shared {
    /// The instance an invite describes: these Modrinth mod versions and nothing else.
    pub fn of_mods(n: String, v: String, l: Loader, lv: Option<String>, versions: &[String]) -> Shared {
        Shared { n, v, l, lv, m: versions.iter().map(|x| format!("m{x}")).collect(), h: vec![], o: vec![] }
    }
    /// The code, and how many things it can't carry because they aren't from Modrinth or Horizon's library.
    pub fn code(i: &Instance, place: &Place) -> Result<(String, usize), String> {
        let horizon = i.loader == Loader::Horizon;
        let items = if horizon { place.items() } else { place.check().unwrap_or_else(|_| place.items()) };
        let mut s = Shared { n: i.name.clone(), v: i.version.clone(), l: i.loader, lv: i.loader_version.clone(), m: String::new(), h: vec![], o: vec![] };
        let mut left = 0;
        for x in &items {
            let kind = KINDS.iter().find(|k| k.1 == x.kind);
            match kind {
                Some(_) if horizon && !x.project.is_empty() => s.h.push(format!("{}{}", if x.off { "-" } else { "" }, x.project)),
                Some((c, _)) if !horizon && x.version.len() == 8 => {
                    s.m.push(if x.off { c.to_ascii_uppercase() } else { *c });
                    s.m += &x.version;
                }
                _ => left += 1,
            }
        }
        s.o = fs::read_to_string(place.game.join("options.txt")).unwrap_or_default().lines().filter(|l| shareable(l)).map(String::from).collect();
        let json = serde_json::to_vec(&s).map_err(|e| tf!("The code could not be made: {0}", e))?;
        Ok((format!("{CODE}{}", crate::world::letters(&json)), left))
    }
    /// Anyone can write a code, so every part of it is checked before it is used.
    pub fn read(code: &str) -> Result<Shared, String> {
        let body = code.trim().strip_prefix(CODE).ok_or("Copy a friend's code first. It begins with OGM1.")?;
        let bad = "That code is damaged or incomplete. Ask your friend to copy it again.";
        let mut s: Shared = serde_json::from_slice(&net::base64(body)).map_err(|_| bad)?;
        s.n = s.n.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().into();
        if s.n.is_empty() {
            s.n = "Shared instance".into();
        }
        let ids = s.m.is_ascii() && s.m.len().is_multiple_of(9) && s.m.len() <= 9 * 1000 && s.m.chars().all(|c| c.is_ascii_alphanumeric());
        let ok = s.l != Loader::Bedrock && plain(&s.v) && s.lv.as_deref().is_none_or(plain) && ids && s.h.len() <= 1000 && s.o.iter().all(|l| shareable(l));
        if ok { Ok(s) } else { Err(bad.into()) }
    }
    /// A new instance with everything in it, and how many things Modrinth no longer has.
    pub fn build(&self, store: &mut Store, biome: String, place_of: &dyn Fn(&Store, &Instance) -> Place, tick: &dyn Fn(&str, f32) -> bool) -> Result<(Instance, usize), String> {
        let mut i = store.create(&self.n, &self.v, self.l)?;
        (i.biome, i.loader_version) = (biome, self.lv.clone());
        let made = (|| {
            store.save_instance(&i)?;
            let place = place_of(store, &i);
            let mut gone = 0;
            fs::create_dir_all(&place.game).map_err(|e| tf!("The instance's folder could not be made: {0}", e))?;
            if !self.o.is_empty() {
                fs::write(place.game.join("options.txt"), self.o.join("\n") + "\n").map_err(|e| tf!("The settings could not be saved: {0}", e))?;
            }
            if self.l == Loader::Horizon && !self.h.is_empty() {
                let index = crate::horizon_mods::fetch_index(&place)?;
                for h in &self.h {
                    let id = h.trim_start_matches('-');
                    if !index.iter().any(|p| p.id == id) {
                        gone += 1;
                        continue;
                    }
                    crate::horizon_mods::install(&place, &index, id, tick)?;
                    if h.starts_with('-') {
                        place.arrange(&|x| (x.project == id).then_some(false))?;
                    }
                }
            }
            let want: Vec<(char, &str)> = (0..self.m.len() / 9).map(|n| (self.m.as_bytes()[n * 9] as char, &self.m[n * 9 + 1..n * 9 + 9])).collect();
            let found = modrinth::by_ids(&want.iter().map(|w| w.1).collect::<Vec<_>>(), false)?;
            for (n, (c, id)) in want.iter().enumerate() {
                let (Some(v), Some((_, kind))) = (found.iter().find(|v| v.id == *id), KINDS.iter().find(|k| k.0 == c.to_ascii_lowercase())) else {
                    gone += 1;
                    continue;
                };
                place.install(*kind, &v.project_id, Some(v.clone()), None, &|t, p| tick(t, (n as f32 + p) / want.len() as f32))?;
                if c.is_ascii_uppercase() {
                    place.arrange(&|x| (x.project == v.project_id).then_some(false))?;
                }
            }
            Ok(gone)
        })();
        match made {
            Ok(gone) => Ok((i, gone)),
            Err(e) => {
                let _ = store.remove(&i.id);
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_whichever_mod_is_broken() {
        let name = |n: usize| format!("mods/{n}.jar");
        let all: BTreeSet<String> = (0..23).map(name).collect();
        // 1 to 6 need 0, and 7 needs 6.
        let mut needs: BTreeMap<String, BTreeSet<String>> = (1..7).map(|n| (name(n), [name(0)].into())).collect();
        needs.insert(name(7), [name(6)].into());
        for bad in 0..23 {
            let mut h = Hunt::new(all.clone(), needs.clone());
            while !h.found {
                for m in &h.on {
                    assert!(h.with_needs(m).is_subset(&h.on), "{m} runs without what it needs");
                }
                assert!(h.round < 12);
                h.answer(h.on.contains(&name(bad)));
            }
            assert_eq!(h.suspects, [name(bad)].into());
            assert!(!h.on.contains(&name(bad)) && h.on.len() >= 15);
            h.answer(true);
            assert!(h.wrong);
        }
        let two: BTreeSet<String> = [name(0), name(1)].into();
        let ring = [(name(0), [name(1)].into()), (name(1), [name(0)].into())].into();
        assert!(Hunt::new(two, ring).found);
    }

    /// Real mods from Modrinth: cargo test real_mods -- --ignored
    #[test]
    #[ignore]
    fn real_mods_move_and_come_back() {
        let dir = std::env::temp_dir().join(format!("overgrove-move-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // The only test that opens a store, and it runs alone.
        unsafe { std::env::set_var("OVERGROVE_HOME", &dir) };
        let mut store = Store::open();
        assert_eq!(store.root, dir);
        let place_of = crate::app::place_of;
        let i = store.create("Old", "1.20.1", Loader::Fabric).unwrap();
        let place = place_of(&store, &i);
        let go = |_: &str, _: f32| true;
        for m in ["sodium", "jei", "modmenu"] {
            let id = modrinth::project(m).unwrap().id;
            place.install(Kind::Mod, &id, None, None, &go).unwrap();
        }
        place.arrange(&|i| i.title.contains("Mod Menu").then_some(false)).unwrap();
        let list = |p: &Place| p.items().iter().map(|i| (i.file.clone(), i.off)).collect::<BTreeSet<_>>();
        let before = list(&place);
        println!("{before:?}");

        let h = place.new_hunt();
        place.follow(&h).unwrap();
        println!("{h:?}");
        assert!(!h.needs.is_empty() && place.items().iter().filter(|i| !i.off).count() < before.iter().filter(|b| !b.1).count());
        place.end_hunt(&place.hunt().unwrap(), false).unwrap();
        assert_eq!(list(&place), before);

        place.keep(&i, "Before").unwrap();
        let next = Place { lock: Lock { mc: "1.21.8".into(), loader: Loader::Fabric }, game: place.game.clone(), list: place.list.clone() };
        let late = next.move_over(&go).unwrap();
        println!("late {late:?} {:?}", list(&next));
        assert!(late.iter().any(|l| l.contains("JEI")) && list(&next).iter().any(|f| f.0.contains("sodium") && f.0.contains("1.21")));
        assert!(next.items().iter().find(|i| i.title.contains("Mod Menu")).unwrap().off, "what was off stays off");
        place.go_back(&place.setups()[0]).unwrap();
        assert_eq!(list(&place), before);

        fs::write(place.game.join("options.txt"), "version:3465\nfov:0.5\nlastServer:secret\n").unwrap();
        let (code, left) = Shared::code(&i, &place).unwrap();
        println!("{} letters", code.len());
        assert_eq!(left, 0);
        let (friend, gone) = Shared::read(&code).unwrap().build(&mut store, "snow".into(), &place_of, &go).unwrap();
        assert_eq!((gone, friend.version.as_str(), list(&place_of(&store, &friend))), (0, "1.20.1", before));
        assert_eq!(fs::read_to_string(store.game_dir(&friend.id).join("options.txt")).unwrap(), "version:3465\nfov:0.5\n");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn share_codes_carry_only_what_is_safe() {
        let code = |s: &Shared| format!("{CODE}{}", crate::world::letters(&serde_json::to_vec(s).unwrap()));
        let mut s = Shared { n: "Survival".into(), v: "1.21.8".into(), l: Loader::Fabric, lv: Some("0.17.2".into()), m: "mAbCdEfGhSaBcDeFgH".into(), h: vec![], o: vec!["fov:0.5".into(), "graphicsMode:1".into()] };
        assert_eq!(Shared::read(&code(&s)).unwrap(), s);
        for bad in ["../../x", "1.21/8", ""] {
            s.v = bad.into();
            assert!(Shared::read(&code(&s)).is_err());
        }
        s.v = "1.21.8".into();
        s.m = "m/../abcd".into();
        assert!(Shared::read(&code(&s)).is_err());
        assert!(!shareable("lastServer:play.example.com") && !shareable("fov:0.5\nlastServer:x") && Shared::read("hello").is_err());
    }

    #[test]
    fn an_earlier_setup_comes_back() {
        let dir = std::env::temp_dir().join(format!("overgrove-setup-{}", std::process::id()));
        let place = Place { game: dir.join("minecraft"), list: dir.join("content.json"), lock: Lock { mc: "1.21.8".into(), loader: Loader::Fabric } };
        let mods = place.game.join("mods");
        fs::create_dir_all(&mods).unwrap();
        let i: Instance = serde_json::from_value(serde_json::json!({"id": "a", "name": "A", "version": "1.21.8", "loader": "Fabric", "biome": "forest"})).unwrap();
        fs::write(mods.join("a-1.jar"), "one").unwrap();
        fs::write(mods.join("b.jar.disabled"), "b").unwrap();
        place.keep(&i, "Before updating").unwrap();
        fs::remove_file(mods.join("a-1.jar")).unwrap();
        fs::write(mods.join("a-2.jar"), "two").unwrap();
        fs::rename(mods.join("b.jar.disabled"), mods.join("b.jar")).unwrap();
        let s = &place.setups()[0];
        assert_eq!((s.count(), s.why.as_str()), (2, "Before updating"));
        place.go_back(s).unwrap();
        let mut now: Vec<String> = fs::read_dir(&mods).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        now.sort();
        assert_eq!(now, ["a-1.jar", "b.jar.disabled"]);
        assert_eq!(fs::read(mods.join("a-1.jar")).unwrap(), b"one");
        for _ in 0..KEEP + 2 {
            place.keep(&i, "again").unwrap();
        }
        assert_eq!(place.setups().len(), KEEP);
        assert!(!inside("../a.jar") && !inside("C:/a.jar") && !inside("/a") && inside("mods/a.jar"));
        fs::remove_dir_all(dir).unwrap();
    }
}
