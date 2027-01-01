use crate::sys;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Loader {
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    Horizon,
    /// Not a loader but the other edition: Microsoft Store's game. `version` is then "Release" or "Preview".
    Bedrock,
}

impl Loader {
    /// Those for Java Edition.
    pub const ALL: [Loader; 6] = [Loader::Vanilla, Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::NeoForge, Loader::Horizon];

    /// The name used in download APIs; empty for vanilla.
    pub fn slug(self) -> &'static str {
        match self {
            Loader::Vanilla => "",
            Loader::Fabric => "fabric",
            Loader::Quilt => "quilt",
            Loader::Forge => "forge",
            Loader::NeoForge => "neoforge",
            Loader::Horizon => "horizon",
            Loader::Bedrock => "bedrock",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Loader::Vanilla => "Minecraft",
            Loader::Fabric => "Fabric",
            Loader::Quilt => "Quilt",
            Loader::Forge => "Forge",
            Loader::NeoForge => "NeoForge",
            Loader::Horizon => "Horizon",
            Loader::Bedrock => "Bedrock",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisualProfile {
    pub name: String,
    #[serde(default)]
    pub disabled_files: Vec<String>,
}

/// Things that are turned on and off together, such as "PvP".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModList {
    pub name: String,
    /// Modrinth project ids, or file names for what isn't from there: both outlive an update.
    #[serde(default)]
    pub holds: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub started: u64,
    pub seconds: u64,
    pub crashed: bool,
    #[serde(default)]
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub version: String,
    pub loader: Loader,
    pub loader_version: Option<String>,
    #[serde(default)]
    pub biome: String,
    #[serde(default)]
    pub group: String,
    /// Unix seconds, 0 = never.
    #[serde(default)]
    pub last_played: u64,
    #[serde(default)]
    pub total_seconds: u64,
    #[serde(default)]
    pub sessions: Vec<SessionRecord>,
    /// Seconds played on each day, counted from 1970.
    #[serde(default)]
    pub days: std::collections::BTreeMap<u32, u32>,
    /// None = use Settings.
    #[serde(default)]
    pub memory_mb: Option<u32>,
    /// A javaw.exe / java.exe or its folder; None = Mojang's.
    #[serde(default)]
    pub java: Option<String>,
    /// Extra Java arguments, written like a command line.
    #[serde(default)]
    pub jvm_args: String,
    /// Width and height of the game window.
    #[serde(default)]
    pub window: Option<[u32; 2]>,
    #[serde(default)]
    pub fullscreen: bool,
    #[serde(default)]
    pub profiles: Vec<VisualProfile>,
    #[serde(default)]
    pub active_profile: String,
    #[serde(default)]
    pub auto_backup: bool,
    #[serde(default)]
    pub lists: Vec<ModList>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
    pub instance: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub memory_mb: u32,
    pub motion: bool,
    pub selected: String,
    pub skin: String,
    /// Worn while no Microsoft account is chosen, so `skin` can wait there for its return.
    pub offline_skin: String,
    pub servers: Vec<Server>,
    /// Show "Playing" in Discord.
    pub discord: bool,
    /// Look for a new Overgrove on GitHub when it opens.
    pub updates: bool,
    /// Put the chosen skin into the game with a small resource pack, seen only on this PC.
    pub skin_in_game: bool,
    /// "auto", "light", or "dark"
    pub theme_mode: String,
    /// The New Year look, over `theme_mode`, while there is one.
    pub party: bool,
    /// The last New Year look that was offered.
    pub party_offered: String,
    /// "forest", "ocean", "cherry", "amber", or "violet"
    pub accent: String,
    /// "live", "day", "sunset", or "night"
    pub time_of_day: String,
    pub show_recent_worlds: bool,
    pub compact_instances: bool,
    pub default_jvm_args: String,
    pub default_fullscreen: bool,
    /// "keep", "minimize" or "tray"
    pub after_launch: String,
    pub discord_username: bool,
    pub discord_standby: bool,
    pub gpu_acceleration: bool,
    /// Give memory back, slow down and stand still while nobody uses Overgrove.
    pub optimize: bool,
    /// "tiny", "small", "normal", "large" or "huge"
    pub text_size: String,
    pub weather: bool,
    pub animals: bool,
    pub trophies: bool,
    /// Keep a copy before an instance moves to another Minecraft version.
    pub back_up_first: bool,
    /// Overgrove's own buttons in its top row, in place of Windows' title bar.
    pub borderless: bool,
    /// Where the window was left: left, top, right, bottom.
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            memory_mb: default_memory(),
            motion: true,
            selected: String::new(),
            skin: "entity/player/wide/steve".into(),
            offline_skin: String::new(),
            servers: Vec::new(),
            discord: true,
            updates: true,
            skin_in_game: true,
            theme_mode: "auto".into(),
            party: false,
            party_offered: String::new(),
            accent: "forest".into(),
            time_of_day: "live".into(),
            show_recent_worlds: true,
            compact_instances: false,
            default_jvm_args: String::new(),
            default_fullscreen: false,
            after_launch: "keep".into(),
            discord_username: true,
            discord_standby: true,
            gpu_acceleration: true,
            optimize: true,
            text_size: "normal".into(),
            weather: true,
            animals: true,
            trophies: true,
            back_up_first: true,
            borderless: true,
            window: None,
            maximized: false,
        }
    }
}

/// A quarter of the PC's RAM, kept between 2 and 4 GB.
fn default_memory() -> u32 {
    let total = sys::total_memory_mb();
    if total == 0 {
        return 2048;
    }
    // The amount on hand is rounded down, so aim a little high: to the next 256 MB.
    let quarter = total >> 2;
    ((quarter + 128) / 256 * 256).clamp(2048, 4096)
}

pub struct Store {
    pub root: PathBuf,
    pub instances: Vec<Instance>,
    pub settings: Settings,
}

impl Store {
    pub fn open() -> Store {
        let root = std::env::var_os("OVERGROVE_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| sys::data_root());
        // Absolute and whole: Java is given paths as they are, and nothing moves across drives.
        let root: PathBuf = std::path::absolute(&root).unwrap_or(root).components().collect();
        let settings = read_json(&root.join("settings.json")).unwrap_or_default();
        let mut instances: Vec<Instance> = fs::read_dir(root.join("instances"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let file = e.path().join("instance.json");
                // An older Overgrove sets aside an instance of a kind it doesn't know yet.
                let aside = e.path().join("instance.json.broken");
                if !file.exists() && fs::read(&aside).is_ok_and(|b| serde_json::from_slice::<Instance>(&b).is_ok()) {
                    let _ = fs::rename(&aside, &file);
                }
                let mut i: Instance = read_json(&file)?;
                i.id = e.file_name().into_string().ok()?;
                Some(i)
            })
            .collect();
        instances.sort_by(|a, b| a.id.cmp(&b.id));
        Store { root, instances, settings }
    }

    pub fn save_settings(&self) -> Result<(), String> {
        write_json(&self.root.join("settings.json"), &self.settings)
    }

    pub fn save_instance(&self, i: &Instance) -> Result<(), String> {
        check_id(&i.id)?;
        write_json(&self.root.join("instances").join(&i.id).join("instance.json"), i)
    }

    pub fn create(&mut self, name: &str, version: &str, loader: Loader) -> Result<Instance, String> {
        let base = slug(name);
        let dir = self.root.join("instances");
        fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
        let mut id = base.clone();
        for n in 2.. {
            // create_dir (not _all) fails if the folder is taken, so ids stay unique.
            match fs::create_dir(dir.join(&id)) {
                Ok(()) => break,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => id = format!("{base}-{n}"),
                Err(e) => return Err(format!("Couldn't create a folder for \"{name}\": {e}")),
            }
        }
        let i = Instance {
            id,
            name: name.trim().to_string(),
            version: version.to_string(),
            loader,
            loader_version: None,
            biome: "plains".into(),
            group: String::new(),
            last_played: 0,
            total_seconds: 0,
            sessions: Vec::new(),
            days: Default::default(),
            memory_mb: None,
            java: None,
            jvm_args: String::new(),
            window: None,
            fullscreen: false,
            profiles: Vec::new(),
            active_profile: String::new(),
            auto_backup: false,
            lists: Vec::new(),
        };
        self.save_instance(&i)?;
        self.instances.push(i.clone());
        Ok(i)
    }

    /// Moves the instance folder out of sight: to the recycle bin, the trash, or set aside beside Overgrove's files.
    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        check_id(id)?;
        let dir = self.root.join("instances").join(id);
        if dir.exists() {
            if let Err(why) = sys::trash(&dir, &self.root.join("trash")) {
                return Err(format!("It {why}. Close the game and any open files in its folder, then try again."));
            }
        }
        self.instances.retain(|i| i.id != id);
        Ok(())
    }

    pub fn game_dir(&self, id: &str) -> PathBuf {
        game_dir(&self.root, id)
    }

    pub fn log_path(&self, id: &str) -> PathBuf {
        log_path(&self.root, id)
    }
}

pub(crate) fn game_dir(root: &Path, id: &str) -> PathBuf {
    root.join("instances").join(id).join("minecraft")
}

pub(crate) fn log_path(root: &Path, id: &str) -> PathBuf {
    root.join("instances").join(id).join("latest.log")
}

/// Rejects names that would escape their folder.
pub(crate) fn check_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id == "." || id.contains("..") || id.contains(['/', '\\', ':']) {
        return Err(format!("\"{id}\" isn't a valid name."));
    }
    Ok(())
}

fn slug(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let mut s = words.join("-");
    s.truncate(40);
    let s = s.trim_end_matches('-');
    let reserved = matches!(s, "con" | "prn" | "aux" | "nul")
        || (s.len() == 4 && (s.starts_with("com") || s.starts_with("lpt")) && s.ends_with(|c: char| c.is_ascii_digit()));
    match s {
        "" => "world".into(),
        _ if reserved => format!("{s}-world"),
        _ => s.into(),
    }
}

/// None if the file is missing or unreadable; a corrupt one is kept aside as `.broken`.
fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes)
        .map_err(|_| {
            // An earlier broken file may be the one worth saving, so none is written over.
            let aside = (1..100).map(|n| PathBuf::from(format!("{}.broken{}", path.display(), if n == 1 { String::new() } else { format!("-{n}") }))).find(|p| !p.exists());
            let _ = fs::rename(path, aside.unwrap_or_else(|| PathBuf::from(format!("{}.broken", path.display()))));
        })
        .ok()
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't save {}: {e}. Check that the disk isn't full.", path.display());
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| fail(e.into()))?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(fail)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp).map_err(fail)?;
    std::io::Write::write_all(&mut f, &bytes).and_then(|_| f.sync_all()).map_err(fail)?;
    drop(f);
    fs::rename(&tmp, path).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_safe_ids() {
        assert_eq!(slug("My  World!"), "my-world");
        assert_eq!(slug("../..\\etc"), "etc");
        assert_eq!(slug("???"), "world");
        assert_eq!(slug("CON"), "con-world");
        assert_eq!(slug("com1"), "com1-world");
        assert!(check_id("..").is_err() && check_id("a\\b").is_err() && check_id("ok-1").is_ok());
    }

    #[test]
    fn store_round_trip() {
        let root = std::env::temp_dir().join(format!("overgrove-test-{}", std::process::id()));
        let mut s = Store { root: root.clone(), instances: vec![], settings: Settings::default() };
        assert_eq!(s.create("Same", "1.0", Loader::Vanilla).unwrap().id, "same");
        assert_eq!(s.create("same", "1.0", Loader::Fabric).unwrap().id, "same-2");
        s.save_settings().unwrap();
        fs::write(root.join("settings.json"), "{nonsense").unwrap();
        assert!(read_json::<Settings>(&root.join("settings.json")).is_none());
        assert!(root.join("settings.json.broken").exists());
        s.remove("same-2").unwrap();
        assert!(!root.join("instances/same-2").exists() && s.instances.len() == 1);
        s.remove("same").unwrap();
    }
}
