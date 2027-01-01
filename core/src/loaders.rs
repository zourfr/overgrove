//! The mod loaders: which versions exist, and Forge / NeoForge installation.

use crate::{
    meta::{self, Library, Version, maven_path, parse, safe_rel},
    net::{self, CANCELLED, Job},
    store::{Loader, check_id},
    sys,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread,
    time::Duration,
};

const FORGE: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const PROMOTIONS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged";

#[derive(Clone, Debug)]
pub struct LoaderVersion {
    pub id: String,
    pub stable: bool,
}

/// A version and the name its files have on the loader's Maven (empty for Fabric and Quilt).
struct Entry {
    version: LoaderVersion,
    full: String,
}

/// Sorts "1.2.10" after "1.2.9", and a release after its betas.
pub(crate) fn order(v: &str) -> (Vec<u64>, bool, Vec<u64>) {
    let numbers = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect();
    let (main, tail) = v.split_once('-').unwrap_or((v, ""));
    (numbers(main), tail.is_empty(), numbers(tail))
}

/// What NeoForge versions for a Minecraft version start with: 1.21 is "21.0.", 26.4 is "26.4.0.".
fn neoforge_prefix(mc: &str) -> Option<String> {
    let n = mc.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
    match n[..] {
        [1, minor] => Some(format!("{minor}.0.")),
        [1, minor, patch] => Some(format!("{minor}.{patch}.")),
        [year, drop] if year > 1 => Some(format!("{year}.{drop}.0.")),
        [year, drop, patch] if year > 1 => Some(format!("{year}.{drop}.{patch}.")),
        _ => None,
    }
}

fn maven_versions(url: &str, path: &Path) -> Result<Vec<String>, String> {
    let xml = String::from_utf8_lossy(&net::cached(url, path, None)?).into_owned();
    Ok(xml.split("<version>").skip(1).filter_map(|s| Some(s.split_once("</version>")?.0.to_string())).collect())
}

#[derive(Deserialize)]
struct MetaEntry {
    loader: MetaLoader,
}
#[derive(Deserialize)]
struct MetaLoader {
    version: String,
    #[serde(default)]
    stable: bool,
}
#[derive(Deserialize)]
struct Promotions {
    promos: HashMap<String, String>,
}

fn entries(root: &Path, loader: Loader, mc: &str) -> Result<Vec<Entry>, String> {
    check_id(mc)?;
    let meta_dir = root.join("meta");
    let entry = |id: &str, full: &str, stable: bool| Entry { version: LoaderVersion { id: id.into(), stable }, full: full.into() };
    let mut list: Vec<Entry> = match loader {
        Loader::Vanilla => Vec::new(),
        // Already in order.
        Loader::Horizon => return Ok(crate::launch::horizon::builds(root)?.iter().filter(|b| b.1 == mc).map(|b| entry(&b.0, &b.0, true)).collect()),
        Loader::Bedrock => return Ok(vec![]),
        Loader::Fabric | Loader::Quilt => {
            let api = if loader == Loader::Fabric { "https://meta.fabricmc.net/v2" } else { "https://meta.quiltmc.org/v3" };
            let path = meta_dir.join(format!("{}-loaders-{mc}.json", loader.slug()));
            let found: Vec<MetaEntry> = parse(&net::cached(&format!("{api}/versions/loader/{mc}"), &path, None)?, &path)?;
            // Fabric marks its recommended version; anything newer than that isn't stable yet.
            let marked = found.iter().find(|e| e.loader.stable).map(|e| order(&e.loader.version));
            found
                .iter()
                .map(|e| &e.loader.version)
                .map(|v| entry(v, "", !v.contains('-') && marked.as_ref().is_none_or(|m| order(v) <= *m)))
                .collect()
        }
        Loader::Forge => {
            let all = maven_versions(&format!("{FORGE}/maven-metadata.xml"), &meta_dir.join("forge-versions.xml"))?;
            let path = meta_dir.join("forge-promotions.json");
            let promos = parse::<Promotions>(&net::cached(PROMOTIONS, &path, None)?, &path)?.promos;
            let promoted = promos.get(&format!("{mc}-recommended")).or_else(|| promos.get(&format!("{mc}-latest")));
            let prefix = format!("{mc}-");
            all.iter()
                .filter_map(|full| {
                    let id = full.strip_prefix(&prefix)?.split('-').next()?;
                    Some(entry(id, full, promoted.is_some_and(|p| p == id)))
                })
                .collect()
        }
        Loader::NeoForge if mc == "1.20.1" => {
            let all = maven_versions(&format!("{NEOFORGE}/forge/maven-metadata.xml"), &meta_dir.join("neoforge-1.20.1-versions.xml"))?;
            all.iter().filter_map(|full| Some(entry(full.strip_prefix("1.20.1-")?, full, true))).collect()
        }
        Loader::NeoForge => {
            let Some(prefix) = neoforge_prefix(mc) else { return Ok(Vec::new()) };
            let all = maven_versions(&format!("{NEOFORGE}/neoforge/maven-metadata.xml"), &meta_dir.join("neoforge-versions.xml"))?;
            // "+" builds belong to snapshots.
            all.iter().filter(|v| v.starts_with(&prefix) && !v.contains('+')).map(|v| entry(v, v, !v.contains('-'))).collect()
        }
    };
    list.sort_by_cached_key(|e| std::cmp::Reverse(order(&e.version.id)));
    Ok(list)
}

/// Newest first; empty when the loader doesn't support this Minecraft version.
pub fn loader_versions(root: &Path, loader: Loader, mc: &str) -> Result<Vec<LoaderVersion>, String> {
    Ok(entries(root, loader, mc)?.into_iter().map(|e| e.version).collect())
}

fn unsupported(loader: Loader, mc: &str) -> String {
    format!("{} doesn't support Minecraft {mc} yet. Pick another version or loader.", loader.label())
}

/// The newest stable versions, best first; the newest of all if none is called stable.
pub(crate) fn recommended(root: &Path, loader: Loader, mc: &str) -> Result<Vec<String>, String> {
    let list = loader_versions(root, loader, mc)?;
    let mut picks: Vec<String> = list.iter().filter(|v| v.stable).take(3).map(|v| v.id.clone()).collect();
    if picks.is_empty() {
        picks.extend(list.first().map(|v| v.id.clone()));
    }
    if picks.is_empty() {
        return Err(unsupported(loader, mc));
    }
    Ok(picks)
}

#[derive(Deserialize)]
struct Processor {
    sides: Option<Vec<String>>,
    jar: String,
    classpath: Vec<String>,
    args: Vec<String>,
    #[serde(default)]
    outputs: HashMap<String, String>,
}
#[derive(Deserialize)]
struct Data {
    client: String,
}

/// What a Forge or NeoForge installer still has to do once the files are downloaded.
pub(crate) struct Install {
    name: String,
    mc: String,
    pub(crate) installer: PathBuf,
    /// Libraries the processors run with.
    pub libraries: Vec<Library>,
    data: HashMap<String, Data>,
    processors: Vec<Processor>,
}

type Zip = zip::ZipArchive<fs::File>;

fn open_installer(path: &Path) -> Result<Zip, String> {
    let bad = || format!("{} is damaged. Delete it and try again.", path.display());
    zip::ZipArchive::new(fs::File::open(path).map_err(|_| bad())?).map_err(|_| bad())
}

/// Unpacks one installer entry, unless a file of that size is already there.
fn unpack(zip: &mut Zip, name: &str, to: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("Couldn't unpack {name} from the installer: {e}");
    let mut entry = zip.by_name(name).map_err(|e| fail(&e))?;
    if fs::metadata(to).is_ok_and(|m| m.len() == entry.size()) {
        return Ok(());
    }
    to.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|_| fs::File::create(to))
        .and_then(|mut f| std::io::copy(&mut entry, &mut f))
        .map_err(|e| fail(&e))?;
    Ok(())
}

fn text(zip: &mut Zip, name: &str) -> Result<String, String> {
    let mut s = String::new();
    zip.by_name(name)
        .map_err(|e| e.to_string())
        .and_then(|mut f| f.read_to_string(&mut s).map_err(|e| e.to_string()))
        .map_err(|e| format!("The installer has no readable {name}: {e}"))?;
    Ok(s)
}

fn from_json<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("This installer is in a format Overgrove doesn't know ({e}). Pick another loader version."))
}

fn installer_path(root: &Path, loader: Loader, full: &str) -> PathBuf {
    root.join("meta/installers").join(format!("{}-{full}-installer.jar", loader.slug()))
}

fn fetch_installer(root: &Path, loader: Loader, mc: &str, full: &str, cancel: &AtomicBool) -> Result<PathBuf, String> {
    check_id(full)?;
    let path = installer_path(root, loader, full);
    if !path.is_file() {
        let (repo, artifact) = match loader {
            Loader::Forge => (FORGE.to_string(), "forge"),
            _ if mc == "1.20.1" => (format!("{NEOFORGE}/forge"), "forge"),
            _ => (format!("{NEOFORGE}/neoforge"), "neoforge"),
        };
        let url = format!("{repo}/{full}/{artifact}-{full}-installer.jar");
        let sha1 = net::text(&format!("{url}.sha1"))?.trim().to_string();
        net::download(&Job { url, path: path.clone(), sha1: Some(sha1), size: 0 }, cancel, &|_| {})?;
    }
    Ok(path)
}

/// The loader's version json (to merge over vanilla) and what is left to install.
pub(crate) fn forge(root: &Path, loader: Loader, mc: &str, wanted: Option<&str>, cancel: &AtomicBool) -> Result<(Version, Install), String> {
    let list = entries(root, loader, mc)?;
    let pick = match wanted {
        Some(w) => list.iter().find(|e| e.version.id == w || e.full == w),
        None => list.iter().find(|e| e.version.stable).or(list.first()),
    };
    let mut pick = pick.ok_or_else(|| match wanted {
        Some(w) => format!("{} {w} doesn't exist for Minecraft {mc}.", loader.label()),
        None => unsupported(loader, mc),
    })?;
    let installer = match fetch_installer(root, loader, mc, &pick.full, cancel) {
        // Offline with a newer version listed than installed: start the one that's here.
        Err(e) if wanted.is_none() && e != CANCELLED => {
            pick = list.iter().find(|x| installer_path(root, loader, &x.full).is_file()).ok_or(e)?;
            installer_path(root, loader, &pick.full)
        }
        other => other?,
    };

    let mut zip = open_installer(&installer)?;
    let profile: Value = serde_json::from_str(&text(&mut zip, "install_profile.json")?).map_err(|_| "The installer's profile is damaged. Delete it and try again.")?;
    let libraries = root.join("libraries");
    let name = format!("{}-{}", loader.slug(), pick.full);
    let mut install = Install { name, mc: mc.into(), installer, libraries: Vec::new(), data: HashMap::new(), processors: Vec::new() };
    let version = if profile.get("versionInfo").is_some() {
        // 1.6 to 1.12: a ready version json plus one jar.
        let (file, at) = (profile["install"]["filePath"].as_str(), profile["install"]["path"].as_str().and_then(maven_path));
        let (file, at) = file.zip(at).ok_or("This old installer is in a format Overgrove doesn't know. Pick another loader version.")?;
        unpack(&mut zip, file, &libraries.join(safe_rel(&at)?))?;
        let mut info = profile["versionInfo"].clone();
        for library in info["libraries"].as_array_mut().into_iter().flatten() {
            if library["url"].as_str().is_some_and(|u| u.contains("files.minecraftforge.net")) {
                library["url"] = "https://maven.minecraftforge.net/".into();
            }
        }
        from_json(info)?
    } else {
        let json = profile["json"].as_str().unwrap_or("/version.json").trim_start_matches('/').to_string();
        let version: Value = serde_json::from_str(&text(&mut zip, &json)?).map_err(|_| "The installer's version file is damaged.")?;
        let bundled: Vec<String> = zip.file_names().flatten().filter(|n| n.starts_with("maven/") && !n.ends_with('/')).map(|n| n.to_string()).collect();
        for name in bundled {
            unpack(&mut zip, &name, &libraries.join(safe_rel(&name["maven/".len()..])?))?;
        }
        install.libraries = from_json(profile.get("libraries").cloned().unwrap_or_else(|| Value::Array(Vec::new())))?;
        install.data = from_json(profile.get("data").cloned().unwrap_or_else(|| Value::Object(Default::default())))?;
        install.processors = from_json(profile.get("processors").cloned().unwrap_or_else(|| Value::Array(Vec::new())))?;
        from_json(version)?
    };
    Ok((version, install))
}

fn main_class(jar: &Path) -> Result<String, String> {
    let manifest = text(&mut open_installer(jar)?, "META-INF/MANIFEST.MF")?;
    // Long manifest lines continue on the next one after a space.
    let manifest = manifest.replace("\r\n ", "").replace("\n ", "");
    let class = manifest.lines().find_map(|l| l.strip_prefix("Main-Class:"));
    class.map(|c| c.trim().to_string()).ok_or_else(|| format!("{} can't be run.", jar.display()))
}

impl Install {
    fn marker(&self, root: &Path) -> PathBuf {
        root.join("meta/installed").join(format!("{}.json", self.name))
    }

    /// What the last successful run built: size and SHA-1 per file.
    fn built(&self, root: &Path) -> Option<HashMap<PathBuf, (u64, String)>> {
        serde_json::from_slice(&fs::read(self.marker(root)).ok()?).ok()
    }

    /// Everything was built before and is still there.
    pub fn done(&self, root: &Path) -> bool {
        let same_size = |(p, (size, _)): (&PathBuf, &(u64, String))| fs::metadata(p).is_ok_and(|m| m.len() == *size);
        self.processors.is_empty() || self.built(root).is_some_and(|m| m.iter().all(same_size))
    }

    /// Like `done`, but reads every file.
    pub fn intact(&self, root: &Path) -> bool {
        self.processors.is_empty() || self.built(root).is_some_and(|m| m.iter().all(|(p, (_, sha1))| net::matches_sha1(p, sha1)))
    }

    /// Removes what was built wrongly, so the next run makes it again.
    pub fn forget(&self, root: &Path) {
        for (file, (_, sha1)) in self.built(root).unwrap_or_default() {
            if !net::matches_sha1(&file, &sha1) {
                let _ = fs::remove_file(file);
            }
        }
        let _ = fs::remove_file(self.marker(root));
    }

    /// Runs the installer's client steps with Mojang's Java, without any window.
    pub fn run(&self, root: &Path, java: &Path, cancel: &AtomicBool, step: &dyn Fn(usize, usize)) -> Result<(), String> {
        let label = if self.name.starts_with("neoforge") { "NeoForge" } else { "Forge" };
        let libraries = root.join("libraries");
        let library = |coordinates: &str| -> Result<PathBuf, String> {
            let rel = maven_path(coordinates).ok_or_else(|| format!("Unreadable library name: {coordinates}"))?;
            Ok(libraries.join(safe_rel(&rel)?))
        };
        let work = root.join("meta/installed").join(&self.name);
        fs::create_dir_all(&work).map_err(|e| format!("Couldn't create {}: {e}", work.display()))?;
        let path = |p: &Path| p.to_string_lossy().into_owned();
        let mut vars: HashMap<String, String> = HashMap::from([
            ("SIDE".into(), "client".into()),
            ("MINECRAFT_JAR".into(), path(&meta::jar_path(root, &self.mc))),
            ("MINECRAFT_VERSION".into(), self.mc.clone()),
            ("ROOT".into(), path(root)),
            ("INSTALLER".into(), path(&self.installer)),
            ("LIBRARY_DIR".into(), path(&libraries)),
        ]);
        let mut zip = open_installer(&self.installer)?;
        let mut produced = Vec::new();
        for (key, data) in &self.data {
            let v = data.client.as_str();
            let value = if let Some(c) = v.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                let file = library(c)?;
                produced.push((key.clone(), file.clone()));
                path(&file)
            } else if let Some(literal) = v.strip_prefix('\'') {
                literal.trim_end_matches('\'').to_string()
            } else {
                let name = v.trim_start_matches('/');
                let to = work.join(safe_rel(name)?);
                unpack(&mut zip, name, &to)?;
                path(&to)
            };
            vars.insert(key.clone(), value);
        }
        let fill = |arg: &str| -> Result<String, String> {
            if let Some(c) = arg.strip_prefix('[').and_then(|a| a.strip_suffix(']')) {
                return Ok(path(&library(c)?));
            }
            Ok(vars.iter().fold(arg.to_string(), |a, (k, v)| a.replace(&format!("{{{k}}}"), v)))
        };

        let client: Vec<&Processor> = self.processors.iter().filter(|p| p.sides.as_ref().is_none_or(|s| s.iter().any(|s| s == "client"))).collect();
        for (i, p) in client.iter().enumerate() {
            if cancel.load(Relaxed) {
                return Err(CANCELLED.into());
            }
            step(i, client.len());
            let mut outputs = Vec::new();
            for (file, sha1) in &p.outputs {
                outputs.push((PathBuf::from(fill(file)?), fill(sha1)?.trim_matches('\'').to_string()));
            }
            if !outputs.is_empty() && outputs.iter().all(|(f, sha1)| net::matches_sha1(f, sha1)) {
                continue;
            }
            let jar = library(&p.jar)?;
            let mut classpath = vec![path(&jar)];
            for c in &p.classpath {
                classpath.push(path(&library(c)?));
            }
            let args = p.args.iter().map(|a| fill(a)).collect::<Result<Vec<_>, _>>()?;
            let log = work.join("processor.log");
            let out = fs::File::create(&log).map_err(|e| format!("Couldn't write {}: {e}", log.display()))?;
            let err = out.try_clone().map_err(|e| e.to_string())?;
            let mut child = Command::new(java);
            child
                .arg("-Djava.awt.headless=true")
                .arg("-cp")
                .arg(classpath.join(sys::CLASS_SEP))
                .arg(main_class(&jar)?)
                .args(args)
                .current_dir(&work)
                .stdin(Stdio::null())
                .stdout(out)
                .stderr(err);
            sys::hide(&mut child); // no window of its own
            let mut child = child
                .spawn()
                .map_err(|e| format!("Couldn't start Java to set up {label}: {e}"))?;
            let status = loop {
                if cancel.load(Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CANCELLED.into());
                }
                match child.try_wait() {
                    Ok(None) => thread::sleep(Duration::from_millis(100)),
                    Ok(Some(s)) => break s,
                    Err(e) => return Err(format!("Lost track of the {label} setup: {e}")),
                }
            };
            let wrong = outputs.iter().any(|(f, sha1)| !net::matches_sha1(f, sha1));
            if !status.success() || wrong {
                let said = fs::read(&log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                let why = said.lines().rev().find(|l| l.contains("Exception") || l.contains("Error")).unwrap_or("");
                let why: String = why.trim().chars().take(200).collect();
                return Err(format!("Setting up {label} failed at step {} of {}. {why}", i + 1, client.len()));
            }
        }
        let mut built = HashMap::new();
        for (key, file) in &produced {
            let Ok(info) = fs::metadata(file) else { continue };
            // The installer also says what some results must look like.
            if let Some(sha1) = self.data.get(&format!("{key}_SHA"))
                && !net::matches_sha1(file, sha1.client.trim_matches('\''))
            {
                return Err(format!("{label} was set up wrongly ({key} doesn't match). Try again."));
            }
            let sha1 = net::sha1_of(file).ok_or_else(|| format!("Couldn't read {}.", file.display()))?;
            built.insert(file.clone(), (info.len(), sha1));
        }
        let bytes = serde_json::to_vec(&built).map_err(|e| e.to_string())?;
        fs::write(self.marker(root), bytes).map_err(|e| format!("Couldn't save the {label} setup: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order_and_neoforge_numbers() {
        let mut v = vec!["0.20.0-beta.9", "0.30.2", "0.9.0", "0.31.0-beta.10", "0.31.0-beta.9", "0.31.0"];
        v.sort_by_key(|v| std::cmp::Reverse(order(v)));
        assert_eq!(v, ["0.31.0", "0.31.0-beta.10", "0.31.0-beta.9", "0.30.2", "0.20.0-beta.9", "0.9.0"]);
        assert_eq!(neoforge_prefix("1.21").unwrap(), "21.0.");
        assert_eq!(neoforge_prefix("1.21.1").unwrap(), "21.1.");
        assert_eq!(neoforge_prefix("26.4").unwrap(), "26.4.0.");
        assert_eq!(neoforge_prefix("26.4.1").unwrap(), "26.4.1.");
        assert!(neoforge_prefix("25w14a").is_none());
    }
}
