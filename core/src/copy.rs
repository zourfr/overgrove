//! Worlds and chosen settings from one instance to another. Nothing in the target is overwritten without a copy.
use crate::{Progress, Store, options};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Debug)]
pub struct CopyWhat {
    pub worlds: Vec<String>,
    pub keys: bool,
    pub video: bool,
    pub sound: bool,
    /// Language, chat, accessibility and the rest of Minecraft's settings, and the Overgrove client's.
    pub other: bool,
    pub servers: bool,
}

#[derive(Default, Debug)]
pub struct Copied {
    /// Old folder name and the name it got.
    pub worlds: Vec<(String, String)>,
    pub settings: usize,
    pub servers: bool,
    /// Why something that was asked for was left out.
    pub notes: Vec<&'static str>,
}

const STAGE: &str = ".overgrove-copy";
const VIDEO: &[&str] = &["ao", "attackIndicator", "biomeBlendRadius", "bobView", "chunkSectionFadeInTime", "cloudRange", "cutoutLeaves", "enableVsync", "entityDistanceScaling", "entityShadows", "fancyGraphics", "fov", "fovEffectScale", "fullscreen", "gamma", "graphicsMode", "graphicsPreset", "guiScale", "improvedTransparency", "maxAnisotropyBit", "maxFps", "menuBackgroundBlurriness", "mipmapLevels", "particles", "prioritizeChunkUpdates", "renderClouds", "renderDistance", "screenEffectScale", "simulationDistance", "textureFiltering", "vignette", "weatherRadius"];

const CONTROLS: &[&str] = &["autoJump", "discrete_mouse_scroll", "invertXMouse", "invertYMouse", "mouseSensitivity", "mouseWheelSensitivity", "rawMouseInput", "sprintWindow", "toggleAttack", "toggleCrouch", "toggleSprint", "toggleUse"];
/// What belongs to one instance or one computer's driver, not to the player.
const OWN: &[&str] = &["version", "lastServer", "resourcePacks", "incompatibleResourcePacks", "startedCleanly", "preferredGraphicsBackend", "glDebugVerbosity", "syncChunkWrites", "useVbo"];
const CLIENT: &str = "config/overgrove-client.json";

fn chosen(key: &str, what: &CopyWhat) -> bool {
    if key.starts_with("key_") || CONTROLS.contains(&key) {
        what.keys
    } else if key.starts_with("soundCategory_") {
        what.sound
    } else if VIDEO.contains(&key) {
        what.video
    } else {
        what.other && !OWN.contains(&key)
    }
}

/// Which form these settings are in: what the file says, or the version of Minecraft, or how its keys are written.
fn form(text: &str, mc: &str) -> Option<i32> {
    let line = |start: &str| text.lines().find(|l| l.starts_with(start)).and_then(|l| l.split_once(':')).map(|l| l.1.trim());
    line("version:").and_then(|v| v.parse().ok()).or_else(|| options::number(mc)).or_else(|| line("key_")?.parse::<i32>().ok().map(|_| 0))
}

/// The target's options with the chosen lines of the source, in the form the target's version reads. None when nothing would change.
/// `mc` is the two versions of Minecraft, for files that don't name theirs.
pub fn merge_options(from: &str, to: Option<&str>, what: &CopyWhat, mc: [&str; 2]) -> Option<(String, usize)> {
    let old = form(from, mc[0]).unwrap_or(options::NAMED_KEYS);
    let new = form(to.unwrap_or_default(), mc[1]).unwrap_or(old);
    // A new file keeps the older form and its number: Minecraft itself then brings it up to date.
    let new = if to.is_none() { new.min(old) } else { new };
    // Forge adds a held key after a second colon, and other games stop reading there.
    let forge = to.is_some_and(|t| t.lines().any(|l| l.starts_with("key_") && l.matches(':').count() > 1));
    let lines = from.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| chosen(k, what)).map(|(k, v)| {
        let v = if k.starts_with("key_") && !forge { v.split(':').next().unwrap_or(v) } else { v };
        (k.to_string(), v.to_string())
    });
    let lines = options::convert(lines.collect(), old, new);
    let mut wanted: Vec<(&str, &str)> = lines.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    if wanted.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut n = 0;
    match to {
        // Without a version line Minecraft takes the file for a very old one and converts it.
        None => out += &format!("version:{new}\n"),
        Some(to) => {
            for line in to.split_inclusive('\n') {
                let text = line.trim_end_matches(['\r', '\n']);
                let at = text.split_once(':').and_then(|(k, _)| wanted.iter().position(|w| w.0 == k));
                match at.map(|i| wanted.remove(i)) {
                    Some((k, v)) => {
                        n += usize::from(text.split_once(':').is_some_and(|(_, old)| old != v));
                        out += &format!("{k}:{v}{}", &line[text.len()..]);
                    }
                    None => out += line,
                }
            }
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    for (k, v) in wanted {
        n += 1;
        out += &format!("{k}:{v}\n");
    }
    (n > 0).then_some((out, n))
}

/// One setting that is not the same in two instances. None: that game has no such setting, or hasn't saved it.
#[derive(Clone, Debug, PartialEq)]
pub struct Difference {
    pub key: String,
    pub a: Option<String>,
    pub b: Option<String>,
}

/// What differs between two options files, both told in the newer one's form, so that only real differences show.
pub fn compare_options(a: &str, b: &str, mc: [&str; 2]) -> Vec<Difference> {
    let all = CopyWhat { keys: true, video: true, sound: true, other: true, ..Default::default() };
    let forms = [form(a, mc[0]), form(b, mc[1])].map(|f| f.unwrap_or(options::NAMED_KEYS));
    let new = forms[0].max(forms[1]);
    let [a, b] = [(a, forms[0]), (b, forms[1])].map(|(text, old)| {
        let lines = text.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| chosen(k, &all)).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        options::convert(lines, old, new).into_iter().filter(|(k, _)| !options::other_name(k, new)).map(|(k, v)| (k, v.trim_matches('"').to_string())).collect::<std::collections::BTreeMap<_, _>>()
    });
    let same = |x: &str, y: &str| x == y || matches!((x.parse::<f64>(), y.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() < 1e-6);
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter().filter(|k| !matches!((a.get(*k), b.get(*k)), (Some(x), Some(y)) if same(x, y))).map(|k| Difference { key: k.clone(), a: a.get(k).cloned(), b: b.get(k).cloned() }).collect()
}

pub fn compare(store: &Store, a: &str, b: &str) -> Vec<Difference> {
    let of = |id: &str| (fs::read_to_string(store.game_dir(id).join("options.txt")).unwrap_or_default(), store.instances.iter().find(|i| i.id == id).map(|i| i.version.clone()).unwrap_or_default());
    let (a, b) = (of(a), of(b));
    compare_options(&a.0, &b.0, [&a.1, &b.1])
}

/// Copies only these settings, by their names in the newer form.
pub fn copy_settings(store: &Store, from: &str, to: &str, keys: &[String]) -> Result<usize, String> {
    let of = |id: &str| (store.game_dir(id), store.instances.iter().find(|i| i.id == id).map(|i| i.version.clone()).unwrap_or_default());
    let ((from, old), (to, new)) = (of(from), of(to));
    let source = fs::read_to_string(from.join("options.txt")).map_err(|e| failed("options.txt", e))?;
    let options = to.join("options.txt");
    let target = match fs::read_to_string(&options) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(failed("options.txt", e)),
    };
    // Told in the newer form first, where the names come from.
    let (sf, tf) = (form(&source, &old).unwrap_or(options::NAMED_KEYS), form(target.as_deref().unwrap_or_default(), &new).unwrap_or(options::NAMED_KEYS));
    let lines = source.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let picked: Vec<String> = options::convert(lines, sf, sf.max(tf)).into_iter().filter(|(k, _)| keys.contains(k)).map(|(k, v)| format!("{k}:{v}")).collect();
    let picked = format!("version:{}\n{}\n", sf.max(tf), picked.join("\n"));
    let all = CopyWhat { keys: true, video: true, sound: true, other: true, ..Default::default() };
    let Some((text, n)) = merge_options(&picked, target.as_deref(), &all, [&old, &new]) else { return Ok(0) };
    fs::create_dir_all(&to).map_err(|e| failed("options.txt", e))?;
    let stage = to.join("options.txt.new");
    fs::write(&stage, text).map_err(|e| failed("options.txt", e))?;
    if options.exists() {
        fs::copy(&options, to.join(free(&to, "options.txt.before-copy"))).map_err(|e| failed("options.txt", e))?;
    }
    fs::rename(&stage, &options).map_err(|e| failed("options.txt", e))?;
    Ok(n)
}

/// A name that is not taken: "World", then "World (2)".
fn free(dir: &Path, name: &str) -> String {
    (1..).map(|n| if n == 1 { name.to_string() } else { format!("{name} ({n})") }).find(|n| !dir.join(n).exists()).unwrap_or_default()
}

/// Links are left alone: a world from elsewhere must not pull in other folders.
fn list(dir: &Path, rel: &Path, out: &mut Vec<(PathBuf, u64)>, dirs: &mut Vec<PathBuf>) -> std::io::Result<()> {
    dirs.push(rel.into());
    for e in fs::read_dir(dir.join(rel))? {
        let e = e?;
        let (kind, rel) = (e.file_type()?, rel.join(e.file_name()));
        if kind.is_dir() {
            list(dir, &rel, out, dirs)?;
        } else if kind.is_file() && e.file_name() != "session.lock" {
            out.push((rel, e.metadata()?.len()));
        }
    }
    Ok(())
}

fn failed(what: &str, e: std::io::Error) -> String {
    format!("Couldn't copy {what}: {e}. Check the disk has room and close other programs using these files.")
}

pub fn copy_between(store: &Store, from: &str, to: &str, what: &CopyWhat, progress: Progress) -> Result<Copied, String> {
    if from == to {
        return Err("Choose a different instance to copy to.".into());
    }
    let mc = [from, to].map(|id| store.instances.iter().find(|i| i.id == id).map(|i| i.version.clone()).unwrap_or_default());
    let (from, to) = (store.game_dir(from), store.game_dir(to));
    let stage = to.join(STAGE);
    // Ours alone, and left only by a copy that was cut off.
    let _ = fs::remove_dir_all(&stage);
    let done = staged(&from, &to, &stage, what, [&mc[0], &mc[1]], progress);
    let _ = fs::remove_dir_all(&stage);
    done
}

/// Everything is made beside its place first, then moved in by renaming.
fn staged(from: &Path, to: &Path, stage: &Path, what: &CopyWhat, mc: [&str; 2], progress: Progress) -> Result<Copied, String> {
    let stopped = || "Cancelled".to_string();
    let mut done = Copied::default();
    let mut worlds = Vec::new();
    let mut total = 0;
    for name in &what.worlds {
        let plain = Path::new(name).file_name().is_some_and(|f| f == name.as_str());
        let dir = from.join("saves").join(name);
        if !plain || !dir.join("level.dat").is_file() {
            return Err(format!("The world {name} is no longer there. Open this again."));
        }
        let (mut files, mut dirs) = (Vec::new(), Vec::new());
        list(&dir, Path::new(""), &mut files, &mut dirs).map_err(|e| failed(name, e))?;
        total += files.iter().map(|f| f.1).sum::<u64>();
        worlds.push((name, dir, files, dirs));
    }
    fs::create_dir_all(stage).map_err(|e| failed("the files", e))?;
    let mut copied = 0;
    for (i, (name, dir, files, dirs)) in worlds.iter().enumerate() {
        let tmp = stage.join(i.to_string());
        for d in dirs {
            fs::create_dir_all(tmp.join(d)).map_err(|e| failed(name, e))?;
        }
        for (rel, size) in files {
            if !progress(&format!("Copying {name}"), copied as f32 / total.max(1) as f32) {
                return Err(stopped());
            }
            fs::copy(dir.join(rel), tmp.join(rel)).map_err(|e| failed(name, e))?;
            copied += size;
        }
    }

    let options = to.join("options.txt");
    let mut merged = None;
    if what.keys || what.video || what.sound || what.other {
        let read = |p: &Path| match fs::read_to_string(p) {
            Ok(s) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(failed("options.txt", e)),
        };
        match read(&from.join("options.txt"))? {
            Some(source) => merged = merge_options(&source, read(&options)?.as_deref(), what, mc),
            None => done.notes.push("No settings were copied: start the first instance once so it saves them."),
        }
        if let Some((text, _)) = &merged {
            fs::write(stage.join("options.txt"), text).map_err(|e| failed("options.txt", e))?;
        }
    }
    let client = what.other && from.join(CLIENT).is_file() && !to.join(CLIENT).exists();
    if client {
        fs::copy(from.join(CLIENT), stage.join("client.json")).map_err(|e| failed("the client's settings", e))?;
    }
    let mut servers = false;
    if what.servers {
        if !from.join("servers.dat").is_file() {
            done.notes.push("There is no server list to copy.");
        } else if to.join("servers.dat").exists() {
            // shortcut: no merge of the two lists, add an NBT writer if players ask for it
            done.notes.push("The server list was left alone: the other instance already has its own.");
        } else {
            fs::copy(from.join("servers.dat"), stage.join("servers.dat")).map_err(|e| failed("the server list", e))?;
            servers = true;
        }
    }
    if !progress("Finishing", 1.0) {
        return Err(stopped());
    }

    let saves = to.join("saves");
    for (i, (name, ..)) in worlds.iter().enumerate() {
        fs::create_dir_all(&saves).map_err(|e| failed(name, e))?;
        let new = free(&saves, name);
        fs::rename(stage.join(i.to_string()), saves.join(&new)).map_err(|e| failed(name, e))?;
        done.worlds.push((name.to_string(), new));
    }
    if let Some((_, n)) = merged {
        if options.exists() {
            fs::copy(&options, to.join(free(to, "options.txt.before-copy"))).map_err(|e| failed("options.txt", e))?;
        }
        fs::rename(stage.join("options.txt"), &options).map_err(|e| failed("options.txt", e))?;
        done.settings = n;
    }
    if client && !to.join(CLIENT).exists() {
        fs::create_dir_all(to.join("config")).and_then(|_| fs::rename(stage.join("client.json"), to.join(CLIENT))).map_err(|e| failed("the client's settings", e))?;
        done.settings += 1;
    }
    if servers && !to.join("servers.dat").exists() {
        fs::rename(stage.join("servers.dat"), to.join("servers.dat")).map_err(|e| failed("the server list", e))?;
        done.servers = true;
    }
    Ok(done)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> CopyWhat {
        CopyWhat { worlds: vec![], keys: true, video: true, sound: true, other: false, servers: true }
    }

    #[test]
    fn only_chosen_lines_change() {
        let from = "version:4000\nkey_key.jump:key.keyboard.j\nrenderDistance:20\nsoundCategory_master:0.5\nlang:fr_fr\n";
        let to = "version:3000\r\nlang:en_us\r\nrenderDistance:8\r\nkey_key.jump:key.keyboard.space\r\n";
        let what = CopyWhat { keys: true, video: true, ..Default::default() };
        let (new, n) = merge_options(from, Some(to), &what, ["", ""]).unwrap();
        assert_eq!(new, "version:3000\r\nlang:en_us\r\nrenderDistance:20\r\nkey_key.jump:key.keyboard.j\r\n");
        assert_eq!(n, 2);
        let (fresh, _) = merge_options(from, None, &what, ["", ""]).unwrap();
        assert!(fresh.starts_with("version:4000\n") && !fresh.contains("lang") && !fresh.contains("sound"));
        // Into a game from before 1.13, and everything into a new one.
        let keys = CopyWhat { keys: true, ..Default::default() };
        assert_eq!(merge_options(from, Some("key_key.jump:57\n"), &keys, ["", ""]).unwrap().0, "key_key.jump:36\n");
        let every = CopyWhat { keys: true, video: true, sound: true, other: true, ..Default::default() };
        let source = "version:5141\nkey_key.jump:key.keyboard.j:CONTROL\nlang:fr_fr\nlastServer:secret\nao:true\n";
        assert_eq!(merge_options(source, None, &every, ["26.4.1", "1.8.9"]).unwrap().0, "version:0\nkey_key.jump:36\nlang:fr_FR\nao:2\n");
        assert_eq!(merge_options("key_key.jump:36\nlang:fr_FR\n", None, &every, ["1.8.9", "26.4.1"]).unwrap().0, "version:0\nkey_key.jump:36\nlang:fr_FR\n");
    }

    #[test]
    fn only_real_differences_show_and_one_can_be_taken_over() {
        let (old, new) = ("key_key.jump:57\nkey_key.sneak:42\nao:2\nrenderDistance:8\nfov:0\n", "version:5141\nkey_key.jump:key.keyboard.space\nkey_key.sneak:key.keyboard.c\nao:true\nrenderDistance:16\nfov:0.0\nlastServer:secret\nlang:en_us\n");
        let d = compare_options(old, new, ["1.8.9", "26.4.1"]);
        let got: Vec<_> = d.iter().map(|d| (d.key.as_str(), d.a.as_deref(), d.b.as_deref())).collect();
        assert_eq!(got, [("key_key.sneak", Some("key.keyboard.left.shift"), Some("key.keyboard.c")), ("lang", None, Some("en_us")), ("renderDistance", Some("8"), Some("16"))]);

        // A renamed key is no difference, also when an earlier copy left both names.
        let (a, b) = ("version:5141\nkey_key.swapOffhand:key.keyboard.f\n", "key_key.swapHands:33\nkey_key.swapOffhand:33\n");
        assert_eq!(compare_options(a, b, ["26.4.1", "1.12.2"]), []);

        let root = std::env::temp_dir().join(format!("overgrove-compare-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store { root: root.clone(), instances: Vec::new(), settings: Default::default() };
        for (id, text) in [("a", new), ("b", old)] {
            fs::create_dir_all(store.game_dir(id)).unwrap();
            fs::write(store.game_dir(id).join("options.txt"), text).unwrap();
        }
        assert_eq!(copy_settings(&store, "a", "b", &["key_key.sneak".into()]), Ok(1));
        assert_eq!(fs::read_to_string(store.game_dir("b").join("options.txt")).unwrap(), old.replace("sneak:42", "sneak:46"));
        assert!(!compare(&store, "a", "b").iter().any(|d| d.key == "key_key.sneak"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn copies_beside_what_is_there_and_cancel_leaves_nothing() {
        let root = std::env::temp_dir().join(format!("overgrove-copy-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let store = Store { root: root.clone(), instances: Vec::new(), settings: Default::default() };
        let (a, b) = (store.game_dir("a"), store.game_dir("b"));
        for d in [a.join("saves/World/region"), b.join("saves/World")] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(a.join("saves/World/level.dat"), "new").unwrap();
        fs::write(a.join("saves/World/region/r.mca"), "chunks").unwrap();
        fs::write(b.join("saves/World/level.dat"), "old").unwrap();
        fs::write(a.join("options.txt"), "version:2\nrenderDistance:20\n").unwrap();
        fs::write(b.join("options.txt"), "version:1\nrenderDistance:8\n").unwrap();
        fs::write(a.join("servers.dat"), "list").unwrap();
        let what = CopyWhat { worlds: vec!["World".into()], ..all() };
        assert!(copy_between(&store, "a", "b", &what, &|_, p| p < 0.1).is_err());
        assert!(!b.join(STAGE).exists() && !b.join("saves/World (2)").exists() && !b.join("servers.dat").exists());
        let done = copy_between(&store, "a", "b", &what, &|_, _| true).unwrap();
        assert_eq!(done.worlds, [("World".to_string(), "World (2)".to_string())]);
        assert_eq!(fs::read_to_string(b.join("saves/World/level.dat")).unwrap(), "old");
        assert_eq!(fs::read_to_string(b.join("saves/World (2)/region/r.mca")).unwrap(), "chunks");
        assert_eq!(fs::read_to_string(b.join("options.txt")).unwrap(), "version:1\nrenderDistance:20\n");
        assert_eq!(fs::read_to_string(b.join("options.txt.before-copy")).unwrap(), "version:1\nrenderDistance:8\n");
        assert!(done.servers && !b.join(STAGE).exists());
        assert!(copy_between(&store, "a", "b", &CopyWhat { worlds: vec!["..".into()], ..Default::default() }, &|_, _| true).is_err());
        let _ = fs::remove_dir_all(&root);
    }
}
