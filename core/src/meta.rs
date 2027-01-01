//! Mojang / Fabric / Quilt metadata: versions, rules, libraries, arguments.

use crate::{
    kinds,
    loaders::{self, Install},
    net::{self, Job},
    store::{Loader, check_id},
    sys,
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

const MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Clone, Debug)]
pub struct VersionInfo {
    pub id: String,
    pub release: bool,
    /// One of `KINDS`.
    pub kind: &'static str,
}

#[derive(Deserialize)]
struct Manifest {
    latest: Latest,
    versions: Vec<ManifestVersion>,
}
#[derive(Deserialize)]
struct Latest {
    release: String,
}
#[derive(Deserialize)]
struct ManifestVersion {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    url: String,
    sha1: String,
}

pub(crate) fn parse<T: DeserializeOwned>(bytes: &[u8], path: &Path) -> Result<T, String> {
    serde_json::from_slice(bytes).map_err(|_| {
        // A damaged cache file is fetched again next time.
        let _ = fs::remove_file(path);
        format!("{} was damaged. Try again.", path.file_name().unwrap_or_default().to_string_lossy())
    })
}

fn cached_json<T: DeserializeOwned>(url: &str, path: &Path, sha1: Option<&str>) -> Result<T, String> {
    parse(&net::cached(url, path, sha1)?, path)
}

fn manifest(root: &Path) -> Result<Manifest, String> {
    cached_json(MANIFEST, &root.join("meta/version_manifest_v2.json"), None)
}

/// Newest first.
pub fn versions(root: &Path) -> Result<Vec<VersionInfo>, String> {
    let mut all = manifest(root)?.versions.into_iter().map(|v| VersionInfo { release: v.kind == "release", kind: kinds::kind_of(&v.id, &v.kind), id: v.id }).collect();
    kinds::add_experiments(&mut all);
    Ok(all)
}

pub(crate) fn jar_path(root: &Path, id: &str) -> PathBuf {
    root.join("versions").join(id).join(format!("{id}.jar"))
}

pub fn client_jar(root: &Path, version: Option<&str>, tick: &dyn Fn(f32, u64)) -> Result<PathBuf, String> {
    if version.is_none() {
        // The biggest one is the newest, near enough, and has the most textures.
        let any = fs::read_dir(root.join("versions"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| jar_path(root, &e.file_name().to_string_lossy()))
            .filter(|p| p.is_file())
            .max_by_key(|p| fs::metadata(p).map_or(0, |m| m.len()));
        if let Some(jar) = any {
            return Ok(jar);
        }
    }
    let id = match version {
        Some(v) => v.to_string(),
        None => manifest(root)?.latest.release,
    };
    check_id(&id)?;
    let jar = jar_path(root, &id);
    if !jar.is_file() {
        let v = vanilla(root, &id)?;
        let job = v.client_job(root, &id)?;
        // A broken-off try takes its bytes back.
        let got = std::cell::Cell::new(0i64);
        net::download(&job, &AtomicBool::new(false), &|n| {
            let all = got.get() + n;
            got.set(all);
            tick((all as f32 / job.size.max(1) as f32).clamp(0.0, 1.0), job.size);
        })?;
    }
    Ok(jar)
}

fn vanilla(root: &Path, id: &str) -> Result<Version, String> {
    check_id(id)?;
    let path = root.join("meta/versions").join(format!("{id}.json"));
    if let Some(json) = kinds::experiment(root, id) {
        return parse(&json?, &path);
    }
    match manifest(root) {
        Ok(m) => match m.versions.into_iter().find(|v| v.id == id) {
            Some(v) => cached_json(&v.url, &path, Some(&v.sha1)),
            None if path.is_file() => cached_json("", &path, None),
            None => Err(format!("Minecraft {id} doesn't exist. Pick another version.")),
        },
        Err(e) => fs::read(&path).map_err(|_| e).and_then(|b| parse(&b, &path)),
    }
}

/// The version json for an instance, with the loader's profile merged over vanilla.
pub(crate) fn resolve(root: &Path, mc: &str, loader: Loader, loader_version: Option<&str>, cancel: &AtomicBool) -> Result<(Version, Option<Install>), String> {
    let base = vanilla(root, mc)?;
    let api = match loader {
        Loader::Vanilla | Loader::Horizon | Loader::Bedrock => return Ok((base, None)),
        Loader::Fabric => "https://meta.fabricmc.net/v2",
        Loader::Quilt => "https://meta.quiltmc.org/v3",
        Loader::Forge | Loader::NeoForge => {
            let (profile, install) = loaders::forge(root, loader, mc, loader_version, cancel)?;
            return Ok((merge(profile, base), Some(install)));
        }
    };
    let wanted = match loader_version {
        Some(v) => vec![v.to_string()],
        None => loaders::recommended(root, loader, mc)?,
    };
    let fetch = |lv: &String| -> Result<Version, String> {
        check_id(lv)?;
        let path = root.join(format!("meta/{}-{mc}-{lv}.json", loader.slug()));
        if path.is_file() {
            parse(&fs::read(&path).map_err(|e| e.to_string())?, &path)
        } else {
            cached_json(&format!("{api}/versions/loader/{mc}/{lv}/profile/json"), &path, None)
        }
    };
    // A listed version sometimes has no profile (or isn't downloaded and we're offline).
    let mut profile = Err(String::new());
    for lv in &wanted {
        profile = fetch(lv);
        if profile.is_ok() {
            break;
        }
    }
    let profile = profile?;
    Ok((merge(profile, base), None))
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Version {
    pub id: String,
    pub release_time: String,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub main_class: Option<String>,
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub libraries: Vec<Library>,
    pub downloads: Option<VersionDownloads>,
    pub asset_index: Option<AssetIndex>,
    pub java_version: Option<JavaVersion>,
    pub logging: Option<Logging>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct Arguments {
    pub game: Vec<Value>,
    pub jvm: Vec<Value>,
    #[serde(rename = "default-user-jvm")]
    pub user_jvm: Vec<Value>,
}

#[derive(Deserialize)]
pub(crate) struct VersionDownloads {
    pub client: Option<Artifact>,
    pub server: Option<Artifact>,
}
#[derive(Deserialize, Clone)]
pub(crate) struct Artifact {
    pub url: String,
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
    pub path: Option<String>,
    pub id: Option<String>,
}
#[derive(Deserialize)]
pub(crate) struct AssetIndex {
    pub id: String,
    pub url: String,
    pub sha1: String,
}
#[derive(Deserialize)]
pub(crate) struct JavaVersion {
    pub component: String,
}
#[derive(Deserialize)]
pub(crate) struct Logging {
    pub client: Option<LogClient>,
}
#[derive(Deserialize)]
pub(crate) struct LogClient {
    pub argument: String,
    pub file: Artifact,
}

#[derive(Deserialize, Clone)]
pub(crate) struct Library {
    pub name: String,
    pub url: Option<String>,
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
    pub rules: Option<Vec<Value>>,
    pub natives: Option<HashMap<String, String>>,
    pub downloads: Option<LibraryDownloads>,
    pub extract: Option<Extract>,
}
#[derive(Deserialize, Clone)]
pub(crate) struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    pub classifiers: Option<HashMap<String, Artifact>>,
}
#[derive(Deserialize, Clone)]
pub(crate) struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

/// group:artifact[:classifier], i.e. the coordinates without the version.
fn library_key(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    let keep = |i: usize| parts.get(i).copied().unwrap_or("");
    format!("{}:{}:{}", keep(0), keep(1), keep(3))
}

/// The child (a loader profile) wins over its parent.
pub(crate) fn merge(child: Version, mut parent: Version) -> Version {
    let ours: HashSet<String> = child.libraries.iter().map(|l| library_key(&l.name)).collect();
    parent.libraries.retain(|l| !ours.contains(&library_key(&l.name)));
    let mut libraries = child.libraries;
    libraries.append(&mut parent.libraries);
    parent.libraries = libraries;
    parent.id = child.id;
    parent.main_class = child.main_class.or(parent.main_class);
    parent.kind = child.kind.or(parent.kind);
    parent.minecraft_arguments = child.minecraft_arguments.or(parent.minecraft_arguments);
    if let Some(mut c) = child.arguments {
        let p = parent.arguments.get_or_insert_default();
        p.game.append(&mut c.game);
        p.jvm.append(&mut c.jvm);
    }
    parent
}

/// What rules are judged against.
pub(crate) struct Env {
    pub features: Vec<&'static str>,
    /// The operating system Mojang's rules name: "windows" or "linux".
    pub os: &'static str,
    /// The operating system's version as numbers, e.g. [10, 0, 26100].
    pub os_version: Vec<u32>,
}

impl Env {
    /// The environment this PC really answers with.
    pub(crate) fn standard(features: &[&'static str]) -> Env {
        Env { features: features.to_vec(), os: sys::RULE_OS, os_version: sys::os_version() }
    }
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

fn rule_applies(rule: &Value, env: &Env) -> bool {
    if let Some(os) = rule.get("os") {
        if os["name"].as_str().is_some_and(|n| n != env.os) {
            return false;
        }
        if os["arch"].as_str().is_some_and(|a| !sys::arch_ok(a)) {
            return false;
        }
        // Old files use a regex, only ever "^10\." and the like.
        if let Some(v) = os["version"].as_str() {
            let major: String = v.trim_start_matches('^').chars().take_while(char::is_ascii_digit).collect();
            if major.parse().ok() != env.os_version.first().copied() {
                return false;
            }
        }
        let range = &os["versionRange"];
        if range["min"].as_str().is_some_and(|m| env.os_version < numbers(m)) {
            return false;
        }
        if range["max"].as_str().is_some_and(|m| env.os_version >= numbers(m)) {
            return false;
        }
    }
    rule.get("features").and_then(Value::as_object).is_none_or(|f| {
        f.iter().all(|(name, want)| want.as_bool() == Some(env.features.contains(&name.as_str())))
    })
}

/// No rules means allowed; otherwise the last matching rule decides.
pub(crate) fn allowed(rules: Option<&[Value]>, env: &Env) -> bool {
    let Some(rules) = rules else { return true };
    rules.iter().rfind(|r| rule_applies(r, env)).is_some_and(|r| r["action"] == "allow")
}

/// Flattens the `arguments` format (strings, or {rules, value}).
pub(crate) fn arguments(list: &[Value], env: &Env) -> Vec<String> {
    let mut out = Vec::new();
    for a in list {
        let value = match a {
            Value::Object(o) if allowed(o.get("rules").and_then(Value::as_array).map(Vec::as_slice), env) => &a["value"],
            Value::Object(_) => continue,
            _ => a,
        };
        match value {
            Value::String(s) => out.push(s.clone()),
            Value::Array(many) => out.extend(many.iter().filter_map(Value::as_str).map(String::from)),
            _ => {}
        }
    }
    out
}

/// Replaces `${name}`; unknown names become empty.
pub(crate) fn substitute(arg: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::new();
    let mut rest = arg;
    while let Some((before, after)) = rest.split_once("${") {
        out.push_str(before);
        let Some((name, tail)) = after.split_once('}') else {
            out.push_str("${");
            rest = after;
            continue;
        };
        out.push_str(vars.get(name).map_or("", String::as_str));
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// "g:a:v[:classifier][@ext]" to "g/a/v/a-v[-classifier].ext".
pub(crate) fn maven_path(name: &str) -> Option<String> {
    let (name, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let p: Vec<&str> = name.split(':').collect();
    if p.len() < 3 || ext.contains(['/', '\\', '.', ':']) || p.iter().any(|s| s.contains("..") || s.contains(['/', '\\'])) {
        return None;
    }
    let classifier = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{}/{}/{}-{}{classifier}.{ext}", p[0].replace('.', "/"), p[1], p[2], p[1], p[2]))
}

/// A relative path from a server that can't leave its folder.
pub(crate) fn safe_rel(path: &str) -> Result<&str, String> {
    if path.contains(':') || path.starts_with(['/', '\\']) || path.split(['/', '\\']).any(|p| p == "..") {
        return Err("The download list contains an unsafe file path, so nothing was installed.".into());
    }
    Ok(path)
}

#[derive(Default)]
pub(crate) struct Libraries {
    pub jobs: Vec<Job>,
    pub classpath: Vec<PathBuf>,
    /// Old-style native jars to unpack, with their excluded prefixes.
    pub natives: Vec<(PathBuf, Vec<String>)>,
    /// Files a Forge installer provides instead of a download, with their checksums.
    pub local: Vec<(PathBuf, Option<String>)>,
}

impl Version {
    pub fn client_job(&self, root: &Path, mc: &str) -> Result<Job, String> {
        let a = self.downloads.as_ref().and_then(|d| d.client.as_ref());
        let a = a.ok_or_else(|| format!("Minecraft {mc} has no downloadable game file."))?;
        Ok(Job { url: a.url.clone(), path: jar_path(root, mc), sha1: a.sha1.clone(), size: a.size })
    }

    pub fn libraries(&self, root: &Path, env: &Env) -> Result<Libraries, String> {
        let dir = root.join("libraries");
        let mut out = Libraries::default();
        let job = |a: &Artifact, rel: Option<String>| -> Result<Job, String> {
            let rel = a.path.clone().or(rel).ok_or("A game library has no file name.")?;
            Ok(Job { url: a.url.clone(), path: dir.join(safe_rel(&rel)?), sha1: a.sha1.clone(), size: a.size })
        };
        for lib in self.libraries.iter().filter(|l| allowed(l.rules.as_deref(), env)) {
            if let Some(classifier) = lib.natives.as_ref().and_then(|n| n.get(env.os)) {
                let classifier = classifier.replace("${arch}", "64");
                if let Some(a) = lib.downloads.as_ref().and_then(|d| d.classifiers.as_ref()?.get(&classifier)) {
                    let j = job(a, maven_path(&format!("{}:{classifier}", lib.name)))?;
                    let exclude = lib.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default();
                    out.natives.push((j.path.clone(), exclude));
                    out.jobs.push(j);
                }
            }
            let j = match &lib.downloads {
                Some(d) => match &d.artifact {
                    Some(a) if !a.url.is_empty() => job(a, maven_path(&lib.name))?,
                    // No url: a Forge installer puts this file there itself.
                    Some(a) => {
                        let file = job(a, maven_path(&lib.name))?;
                        out.local.push((file.path.clone(), file.sha1));
                        out.classpath.push(file.path);
                        continue;
                    }
                    None => continue,
                },
                // Fabric/Quilt and very old entries: a maven coordinate and a repository.
                None if lib.natives.is_none() => {
                    let rel = maven_path(&lib.name).ok_or_else(|| format!("Unreadable library name: {}", lib.name))?;
                    let repo = lib.url.as_deref().unwrap_or("https://libraries.minecraft.net/");
                    let url = format!("{}/{rel}", repo.trim_end_matches('/'));
                    Job { url, path: dir.join(rel), sha1: lib.sha1.clone(), size: lib.size }
                }
                None => continue,
            };
            out.classpath.push(j.path.clone());
            out.jobs.push(j);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn env(features: &[&'static str]) -> Env {
        Env { features: features.to_vec(), os: "windows", os_version: vec![10, 0, 26100] }
    }

    #[test]
    fn rules() {
        let ok = |r: Value, f: &[&'static str]| allowed(r.as_array().map(Vec::as_slice), &env(f));
        assert!(allowed(None, &env(&[])));
        assert!(!ok(json!([{"action":"allow","os":{"name":"osx"}}]), &[]));
        assert!(ok(json!([{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]), &[]));
        assert!(!ok(json!([{"action":"allow"},{"action":"disallow","os":{"name":"windows"}}]), &[]));
        assert!(!ok(json!([{"action":"allow","os":{"arch":"x86"}}]), &[]));
        assert!(ok(json!([{"action":"allow","os":{"name":"windows","version":"^10\\."}}]), &[]));
        assert!(ok(json!([{"action":"allow","os":{"versionRange":{"min":"10.0.17134"}}}]), &[]));
        assert!(!ok(json!([{"action":"allow","os":{"versionRange":{"max":"10.0.17134"}}}]), &[]));
        let demo = json!([{"action":"allow","features":{"is_demo_user":true}}]);
        assert!(!ok(demo.clone(), &[]));
        assert!(ok(demo, &["is_demo_user"]));
    }

    #[test]
    fn substitution() {
        let vars = HashMap::from([("a", "1".to_string()), ("dir", "C:\\x y".to_string())]);
        assert_eq!(substitute("--g=${dir}", &vars), "--g=C:\\x y");
        assert_eq!(substitute("${a}${a}-${nope}|${open", &vars), "11-|${open");
        let list = [json!("-a"), json!({"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}), json!({"value":["x","y"]})];
        assert_eq!(arguments(&list, &env(&[])), ["-a", "x", "y"]);
        assert_eq!(arguments(&list, &env(&["is_demo_user"])), ["-a", "--demo", "x", "y"]);
    }

    #[test]
    fn merging_profiles() {
        let parent: Version = serde_json::from_value(json!({"id":"1.0","mainClass":"Main","arguments":{"game":["g"]},
            "libraries":[{"name":"org.ow2.asm:asm:1"},{"name":"a:b:1"},{"name":"a:b:1:natives-windows"}]})).unwrap();
        let child: Version = serde_json::from_value(json!({"id":"fabric","mainClass":"Knot","arguments":{"jvm":["-Dx"]},
            "libraries":[{"name":"org.ow2.asm:asm:9"}]})).unwrap();
        let m = merge(child, parent);
        let names: Vec<&str> = m.libraries.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["org.ow2.asm:asm:9", "a:b:1", "a:b:1:natives-windows"]);
        assert_eq!(m.main_class.as_deref(), Some("Knot"));
        let a = m.arguments.unwrap();
        assert_eq!((a.game.len(), a.jvm.len()), (1, 1));
    }

    #[test]
    fn maven_and_unsafe_paths() {
        assert_eq!(maven_path("net.a:b:1.2").unwrap(), "net/a/b/1.2/b-1.2.jar");
        assert_eq!(maven_path("a:b:1:win@zip").unwrap(), "a/b/1/b-1-win.zip");
        assert!(maven_path("a:..:1").is_none());
        assert!(safe_rel("a/../../b").is_err() && safe_rel("C:\\x").is_err() && safe_rel("a/b..c").is_ok());
    }
}
