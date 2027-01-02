//! Mod packs: a few mods that belong together, switched as one. The list is `lists/packs.json`; the files come from Modrinth the usual way.
//! Overgrove only ever switches what a pack brought in. Mods the player added are left as they are.
use crate::lang::tf;
use crate::modrinth::{self, Item, Kind, Lock, Place, Version};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
pub struct Mod {
    pub slug: String,
    pub id: String,
    pub name: String,
    pub author: String,
    /// Its author has only test versions for this Minecraft so far.
    #[serde(default)]
    pub beta: bool,
}
#[derive(Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub about: String,
    #[serde(default)]
    pub note: Option<String>,
    pub mods: Vec<Mod>,
}
pub fn list() -> &'static [Pack] {
    static LIST: std::sync::LazyLock<Vec<Pack>> = std::sync::LazyLock::new(|| serde_json::from_str(include_str!("../lists/packs.json")).unwrap_or_default());
    &LIST
}

/// instances/<id>/packs.json. Mods are named by their Modrinth project.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub on: BTreeSet<String>,
    /// Switched off alone, inside a pack that stays on.
    pub alone: BTreeSet<String>,
    /// What packs put into the instance. Nothing else is ever switched.
    pub brought: BTreeSet<String>,
    pub needs: BTreeMap<String, Vec<String>>,
    pub sizes: BTreeMap<String, u64>,
    /// By pack: the mods that couldn't be added, by name.
    pub missing: BTreeMap<String, Vec<String>>,
}

impl State {
    pub fn read(file: &Path) -> State {
        std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    fn write(&self, file: &Path) -> Result<(), String> {
        let temp = file.with_extension("tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(self).unwrap_or_default()).and_then(|()| std::fs::rename(&temp, file)).map_err(|e| tf!("Couldn't save the list of mods: {0}", e))
    }
    /// With everything these need.
    fn with_needs(&self, mut of: BTreeSet<String>) -> BTreeSet<String> {
        let mut next: Vec<String> = of.iter().cloned().collect();
        while let Some(m) = next.pop() {
            for n in self.needs.get(&m).into_iter().flatten() {
                if of.insert(n.clone()) {
                    next.push(n.clone());
                }
            }
        }
        of
    }
    /// What has to stay on: the mods of the packs that are on, what the player's own mods need, and what those need.
    pub fn wanted(&self, packs: &[Pack], theirs: &[String]) -> BTreeSet<String> {
        let roots = packs.iter().filter(|p| self.on.contains(&p.id)).flat_map(|p| &p.mods).map(|m| m.id.clone()).filter(|m| !self.alone.contains(m));
        self.with_needs(roots.chain(theirs.iter().cloned()).collect())
    }
    pub fn size(&self, p: &Pack) -> u64 {
        self.with_needs(p.mods.iter().map(|m| m.id.clone()).collect()).iter().filter_map(|m| self.sizes.get(m)).sum()
    }
}

/// What the mods the player added need, as Modrinth tells it.
fn theirs(items: &[Item], s: &State) -> Result<Vec<String>, String> {
    let ids: Vec<&str> = items.iter().filter(|i| i.kind == Kind::Mod && !i.off && !i.version.is_empty() && !s.brought.contains(&i.project)).map(|i| i.version.as_str()).collect();
    Ok(required(&ids)?.into_iter().flat_map(|v| v.1).collect())
}
/// For each of these versions: its project and the projects it can't do without.
fn required(versions: &[&str]) -> Result<Vec<(String, Vec<String>)>, String> {
    if versions.is_empty() {
        return Ok(vec![]);
    }
    Ok(modrinth::by_ids(versions, false)?.into_iter().map(|v: Version| (v.project_id, v.dependencies.into_iter().filter(|n| n.dependency_type == "required").filter_map(|n| n.project_id).collect())).collect())
}

/// Switches what packs brought: off when nothing wants it, on when it is in `back`.
fn apply(place: &Place, s: &State, theirs: &[String], back: &BTreeSet<String>) -> Result<(), String> {
    let wanted = s.wanted(list(), theirs);
    for i in place.items() {
        if i.kind == Kind::Mod && s.brought.contains(&i.project) && (i.off && back.contains(&i.project) || !i.off && !wanted.contains(&i.project)) {
            place.toggle(&i)?;
        }
    }
    Ok(())
}

/// Adds the pack's mods and switches them on. Gives back the names that couldn't be added, with why.
pub fn turn_on(place: &Place, file: &Path, pack: &Pack, tick: &dyn Fn(&str, f32) -> bool) -> Result<Vec<String>, String> {
    // Names the files the player dropped in, so that none of them is added a second time.
    let have: BTreeSet<String> = place.check()?.into_iter().map(|i| i.project).collect();
    let mut s = State::read(file);
    let lock: &Lock = &place.lock;
    let mut missing = vec![];
    let mut cancelled = false;
    for (n, m) in pack.mods.iter().enumerate() {
        if s.alone.contains(&m.id) || have.contains(&m.id) || have.contains(&m.slug) {
            continue;
        }
        let part = n as f32 / pack.mods.len() as f32;
        if !tick(&tf!("Checking {0}", m.name), part) {
            cancelled = true;
            break;
        }
        let done = modrinth::versions(&m.id, Kind::Mod, Some(lock)).and_then(|all| {
            let at = all.iter().position(|v| v.version_type == "release").or_else(|| all.iter().position(|v| m.beta && v.version_type == "beta"));
            let v = at.and_then(|i| all.into_iter().nth(i)).ok_or_else(|| tf!("{0} has no version for {1} {2}.", m.name, lock.loader.label(), lock.mc))?;
            place.install_releases(&m.id, v, &|t, q| tick(t, part + q / pack.mods.len() as f32))
        });
        match done {
            Ok(_) => {}
            Err(e) if e == crate::net::CANCELLED => {
                cancelled = true;
                break;
            }
            Err(e) => missing.push((m.name.clone(), e)),
        }
    }
    // Also after a failure or a cancel: what did arrive is the packs' to switch off again.
    let items = place.items();
    let new: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Mod && !i.project.is_empty() && !have.contains(&i.project)).collect();
    s.brought.extend(new.iter().map(|i| i.project.clone()));
    for i in items.iter().filter(|i| s.brought.contains(&i.project)) {
        s.sizes.insert(i.project.clone(), i.size);
    }
    s.write(file)?;
    let ids: Vec<&str> = items.iter().filter(|i| s.brought.contains(&i.project) && !i.version.is_empty()).map(|i| i.version.as_str()).collect();
    s.needs.extend(required(&ids)?);
    if cancelled {
        apply(place, &s, &theirs(&items, &s)?, &BTreeSet::new())?;
        s.write(file)?;
        return Err(crate::net::CANCELLED.into());
    }
    s.on.insert(pack.id.clone());
    s.missing.insert(pack.id.clone(), missing.iter().map(|m| m.0.clone()).collect());
    let back = s.with_needs(pack.mods.iter().map(|m| m.id.clone()).filter(|m| !s.alone.contains(m)).collect());
    apply(place, &s, &theirs(&items, &s)?, &back)?;
    s.write(file)?;
    Ok(missing.into_iter().map(|m| m.1).collect())
}

pub fn turn_off(place: &Place, file: &Path, pack: &str) -> Result<(), String> {
    let mut s = State::read(file);
    let theirs = theirs(&place.check()?, &s)?;
    s.on.remove(pack);
    s.missing.remove(pack);
    apply(place, &s, &theirs, &BTreeSet::new())?;
    s.write(file)
}

/// One mod of a pack that is on, by itself.
pub fn turn_one(place: &Place, file: &Path, project: &str, on: bool) -> Result<(), String> {
    let mut s = State::read(file);
    let theirs = theirs(&place.check()?, &s)?;
    let back = if on {
        s.alone.remove(project);
        s.with_needs([project.to_string()].into())
    } else {
        s.alone.insert(project.into());
        BTreeSet::new()
    };
    apply(place, &s, &theirs, &back)?;
    s.write(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_need_stays_until_nothing_asks_for_it() {
        let packs: Vec<Pack> = serde_json::from_str(r#"[{"id":"a","name":"","about":"","mods":[{"slug":"","id":"one","name":"","author":""}]},{"id":"b","name":"","about":"","mods":[{"slug":"","id":"two","name":"","author":""}]}]"#).unwrap();
        let mut s = State { on: ["a".into(), "b".into()].into(), ..Default::default() };
        s.needs.insert("one".into(), vec!["api".into()]);
        s.needs.insert("two".into(), vec!["api".into(), "lib".into()]);
        s.needs.insert("lib".into(), vec!["deep".into()]);
        let has = |s: &State, theirs: &[String]| s.wanted(&packs, theirs).into_iter().collect::<Vec<_>>();
        assert_eq!(has(&s, &[]), ["api", "deep", "lib", "one", "two"]);
        s.on.remove("b");
        assert_eq!(has(&s, &[]), ["api", "one"]);
        // The player's own mod needs the library.
        assert_eq!(has(&s, &["lib".into()]), ["api", "deep", "lib", "one"]);
        s.alone.insert("one".into());
        assert!(has(&s, &[]).is_empty());
    }

    #[test]
    fn the_list_is_whole() {
        assert_eq!(list().len(), 10);
        assert!(list().iter().all(|p| !p.mods.is_empty() && p.mods.iter().all(|m| !m.id.is_empty() && !m.author.is_empty())));
    }
}

#[cfg(test)]
mod real {
    use super::*;
    use overgrove_core::Loader;

    /// Downloads from Modrinth into OVERGROVE_PACK_TEST, an empty folder. Run with `--ignored`.
    #[test]
    #[ignore]
    fn all_arrive_and_leave() {
        let dir = std::path::PathBuf::from(std::env::var("OVERGROVE_PACK_TEST").expect("OVERGROVE_PACK_TEST")).join("instances/t");
        std::fs::create_dir_all(dir.join("minecraft/mods")).unwrap();
        let place = Place { game: dir.join("minecraft"), list: dir.join("content.json"), lock: Lock { mc: "26.4.1".into(), loader: Loader::Fabric } };
        let file = dir.join("packs.json");
        let quiet = |_: &str, _: f32| true;
        // One mod the player added: packs must leave it as it is.
        place.install(Kind::Mod, "aC3cM3Vq", None, None, &quiet).unwrap();
        let own: BTreeSet<String> = place.items().into_iter().map(|i| i.file).collect();
        for p in list() {
            println!("{}: {:?}", p.id, turn_on(&place, &file, p, &quiet).unwrap());
        }
        let items = place.items();
        for i in &items {
            assert!(!i.off && crate::net::sha1_of(&place.path(i)).as_deref() == Some(&i.sha1), "{}", i.file);
        }
        let s = State::read(&file);
        let sizes: Vec<String> = list().iter().map(|p| format!("{} {:.1} MB", p.id, s.size(p) as f32 / 1048576.0)).collect();
        println!("{} files, {sizes:?}", items.len());
        println!("issues: {:?}", place.check_issues().unwrap());
        let r = crate::scan::instance(&place, true, &|| ());
        println!("scan: off {:?} stuck {:?}", r.off, r.stuck);
        turn_off(&place, &file, "fps").unwrap();
        println!("after fps off: {:?}", place.items().iter().filter(|i| i.off).map(|i| &i.title).collect::<Vec<_>>());
        for p in list() {
            turn_off(&place, &file, &p.id).unwrap();
        }
        for i in place.items() {
            assert_eq!(i.off, !own.contains(&i.file), "{}", i.file);
        }
        for p in list() {
            turn_on(&place, &file, p, &quiet).unwrap();
        }
        assert!(place.items().iter().all(|i| !i.off));
    }
}
