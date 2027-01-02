//! Overgrove's own small in-game mod: the jar is built into the launcher and switched on per instance.
use overgrove_core::{Instance, Loader};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{fs, io, path::Path, sync::LazyLock};

const JAR: &[u8] = include_bytes!("../client/overgrove-client.jar");
const NAME: &str = "overgrove-client.jar";
pub static SHA1: LazyLock<String> = LazyLock::new(|| Sha1::digest(JAR).iter().map(|b| format!("{b:02x}")).collect());

pub fn fits(i: &Instance) -> bool {
    i.loader == Loader::Fabric && i.version == "26.4.1"
}

pub fn is_on(game: &Path) -> bool {
    game.join("mods").join(NAME).is_file()
}

pub fn turn_on(game: &Path) -> io::Result<()> {
    let mods = game.join("mods");
    let at = mods.join(NAME);
    if fs::read(&at).is_ok_and(|b| b == JAR) {
        return Ok(());
    }
    fs::create_dir_all(&mods)?;
    // written aside first, so the game never sees half a jar
    let part = mods.join("overgrove-client.jar.part");
    fs::write(&part, JAR)?;
    fs::rename(part, at)
}

pub fn turn_off(game: &Path) -> io::Result<()> {
    match fs::remove_file(game.join("mods").join(NAME)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Before a game: our jar is brought up to date, or taken out where it would stop Fabric from starting.
pub fn refresh(i: &Instance, game: &Path) -> io::Result<()> {
    match (is_on(game), fits(i)) {
        (false, _) => Ok(()),
        (true, true) => turn_on(game),
        (true, false) => turn_off(game),
    }
}

/* The Client tab: what features.json lists, and the instance's config/overgrove-client.json, which the mod shares. */
const FEATURES: &str = include_str!("../client/features.json");
const RULES: &[u8] = include_bytes!("../lists/rules.json");
/// Names the mod used before 0.3.1 in its config, and what they are called now.
const OLD: [(&str, &str); 6] = [("fps", "FPS"), ("keys", "Keys"), ("coords", "Coordinates"), ("zoom", "Zoom"), ("waypoints", "Waypoints"), ("friends", "Friends")];

#[derive(serde::Deserialize)]
pub struct Feature {
    pub id: String,
    pub name: String,
    pub about: String,
    pub category: String,
    default: bool,
    #[serde(default = "yes")]
    ready: bool,
}
fn yes() -> bool {
    true
}
#[derive(serde::Deserialize, Default)]
pub struct Features {
    pub categories: Vec<String>,
    pub features: Vec<Feature>,
}
/// Only what this version of the mod can do.
pub fn features() -> Features {
    let mut all: Features = serde_json::from_str(FEATURES).unwrap_or_default();
    all.features.retain(|f| f.ready);
    // The menu in the game shows these two as one.
    all.features.iter_mut().filter(|f| f.category == "Servers").for_each(|f| f.category = "Comfort".into());
    all.categories.retain(|c| all.features.iter().any(|f| f.category == *c));
    all
}

fn config_path(game: &Path) -> std::path::PathBuf {
    game.join("config").join("overgrove-client.json")
}
/// An empty one when there is none yet. None when there is one that can't be read: it is then left alone.
pub fn config(game: &Path) -> Option<Value> {
    match fs::read(config_path(game)) {
        Ok(b) => serde_json::from_slice(&b).ok().filter(Value::is_object),
        Err(e) => (e.kind() == io::ErrorKind::NotFound).then(|| Value::Object(Default::default())),
    }
}
pub fn enabled(config: &Value, f: &Feature) -> bool {
    let old = OLD.iter().find(|o| o.0 == f.id).and_then(|o| config.get(o.1)?.get("on"));
    config.get("features").and_then(|a| a.get(&f.id)?.get("on")).or(old).and_then(Value::as_bool).unwrap_or(f.default)
}
/// Sets one switch, and keeps everything else the file says.
pub fn set_enabled(game: &Path, id: &str, on: bool) -> io::Result<()> {
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    let mut all = config(game).ok_or_else(bad)?;
    let mut at = all.as_object_mut().ok_or_else(bad)?;
    for key in ["features", id] {
        let next = at.entry(key).or_insert_with(|| Value::Object(Default::default()));
        if !next.is_object() {
            *next = Value::Object(Default::default());
        }
        at = next.as_object_mut().ok_or_else(bad)?;
    }
    at.insert("on".into(), on.into());
    write(&config_path(game), &serde_json::to_vec_pretty(&all)?)
}
/// Written aside first, so the game never reads half a file.
fn write(at: &Path, data: &[u8]) -> io::Result<()> {
    fs::create_dir_all(at.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let part = at.with_extension("part");
    fs::write(&part, data)?;
    fs::rename(part, at)
}

fn is_rules(d: &[u8]) -> bool {
    d.len() <= 1 << 20 && serde_json::from_slice::<Value>(d).is_ok_and(|v| v.get("servers").is_some_and(Value::is_array))
}
/// What servers don't allow, put where the mod reads it: the downloaded list, else the last good one, else the built-in one.
pub fn put_rules(game: &Path, kept: &Path, online: Option<Vec<u8>>) -> io::Result<()> {
    let data = match online.filter(|d| is_rules(d)) {
        Some(d) => {
            crate::lists::keep(kept, &d);
            d
        }
        None => crate::lists::read(kept, 1 << 20).filter(|d| is_rules(d)).unwrap_or_else(|| RULES.to_vec()),
    };
    write(&game.join("config").join("overgrove-rules.json"), &data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_jar_is_written_and_removed() {
        let game = std::env::temp_dir().join(format!("overgrove-client-test-{}", std::process::id()));
        let mods = game.join("mods");
        fs::create_dir_all(&mods).unwrap();
        fs::write(mods.join("other.jar"), b"theirs").unwrap();
        fs::write(mods.join(NAME), b"an older copy").unwrap();
        turn_on(&game).unwrap();
        assert!(is_on(&game) && fs::read(mods.join(NAME)).unwrap() == JAR);
        turn_off(&game).unwrap();
        turn_off(&game).unwrap();
        assert!(!is_on(&game));
        assert_eq!(fs::read_dir(&mods).unwrap().count(), 1);
        fs::remove_dir_all(game).unwrap();
    }

    fn spot(name: &str) -> std::path::PathBuf {
        let at = std::env::temp_dir().join(format!("overgrove-{name}-{}", std::process::id()));
        fs::create_dir_all(&at).unwrap();
        at
    }

    #[test]
    fn a_switch_keeps_what_else_the_config_says() {
        let game = spot("config");
        let all = features();
        let fps = all.features.iter().find(|f| f.id == "fps").unwrap();
        assert!(enabled(&config(&game).unwrap(), fps));
        write(&config_path(&game), br#"{"theme":"x","FPS":{"on":false},"features":{"fps":{"x":0.5}}}"#).unwrap();
        assert!(!enabled(&config(&game).unwrap(), fps));
        set_enabled(&game, "fps", true).unwrap();
        let now = config(&game).unwrap();
        assert!(enabled(&now, fps) && now["theme"] == "x" && now["features"]["fps"]["x"] == 0.5);
        fs::write(config_path(&game), b"{broken").unwrap();
        assert!(set_enabled(&game, "fps", false).is_err() && fs::read(config_path(&game)).unwrap() == b"{broken");
        fs::remove_dir_all(game).unwrap();
    }

    #[test]
    fn the_last_good_rules_are_used_without_internet() {
        let game = spot("rules");
        let (kept, to) = (game.join("rules.json"), game.join("config").join("overgrove-rules.json"));
        put_rules(&game, &kept, None).unwrap();
        assert_eq!(fs::read(&to).unwrap(), RULES);
        let new = br#"{"servers":[]}"#.to_vec();
        put_rules(&game, &kept, Some(new.clone())).unwrap();
        put_rules(&game, &kept, Some(b"<html>".to_vec())).unwrap();
        assert_eq!(fs::read(&to).unwrap(), new);
        fs::remove_dir_all(game).unwrap();
    }
}
