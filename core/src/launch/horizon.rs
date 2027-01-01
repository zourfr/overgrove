//! Horizon's builds: which there are, the Minecraft each one is, and preparing those from before its launch API.
use super::*;
use crate::{loaders::order, store::Loader};

const TAGS: &str = "https://api.github.com/repos/horizon-rust/horizon/git/matching-refs/tags";
const SOURCE: &str = "https://raw.githubusercontent.com/horizon-rust/horizon";
/// The build that is made again every night.
pub(crate) const NIGHTLY: &str = "nightly";
/// The last Minecraft whose builds have no launch API: they want their files in folders and their sign-in in a file.
const OLD: &str = "26.3";

/// "v0.2.47" is the first release with a Windows download. Every nightly has one.
fn for_windows(tag: &str) -> bool {
    tag.starts_with("nightly-") || order(tag).0 >= vec![0, 2, 47]
}

fn version_in(source: &str) -> Option<String> {
    let id = source.split_once("VERSION_ID: &str = \"")?.1.split_once('"')?.0;
    check_id(id).ok().map(|()| id.to_string())
}

/// The Minecraft a build is. Only the nightly one ever changes.
fn minecraft_of(root: &Path, tag: &str) -> Option<String> {
    if tag.starts_with('v') && (vec![0, 2, 47]..=vec![0, 2, 97]).contains(&order(tag).0) {
        return Some(OLD.into());
    }
    let path = root.join("meta/horizon").join(format!("{tag}.txt"));
    let known = || fs::read_to_string(&path).ok();
    if tag != NIGHTLY && let Some(id) = known() {
        return Some(id);
    }
    let Some(id) = net::text(&format!("{SOURCE}/{tag}/crates/horizon-core/src/version.rs")).ok().and_then(|s| version_in(&s)) else { return known() };
    let _ = path.parent().map(fs::create_dir_all);
    let _ = fs::write(&path, &id);
    Some(id)
}

/// Every build there is a Windows download of, newest first, with its Minecraft version.
pub(crate) fn builds(root: &Path) -> Result<Vec<(String, String)>, String> {
    #[derive(Deserialize)]
    struct Tag {
        #[serde(rename = "ref")]
        name: String,
    }
    let mut tags = vec![NIGHTLY.to_string()];
    for (start, file) in [("nightly-2", "horizon-nightlies.json"), ("v0.", "horizon-releases.json")] {
        let path = root.join("meta").join(file);
        // GitHub answers an address 60 times an hour, so the list is asked for once in that time.
        let fresh = fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() < 3600));
        let raw = if fresh { fs::read(&path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))? } else { net::cached(&format!("{TAGS}/{start}"), &path, None)? };
        let found: Vec<Tag> = parse(&raw, &path)?;
        let mut found: Vec<String> = found.iter().filter_map(|t| t.name.strip_prefix("refs/tags/")).filter(|t| check_id(t).is_ok() && for_windows(t)).map(String::from).collect();
        found.sort_by_cached_key(|t| std::cmp::Reverse(order(t)));
        tags.extend(found);
    }
    // One that can't be asked about is left out until it can.
    Ok(tags.into_iter().filter_map(|t| minecraft_of(root, &t).map(|mc| (t, mc))).collect())
}

/// The Minecraft versions Horizon can be, newest first.
pub fn horizon_versions(root: &Path) -> Result<Vec<String>, String> {
    let mut all: Vec<String> = Vec::new();
    for (_, mc) in builds(root)? {
        if !all.contains(&mc) {
            all.push(mc);
        }
    }
    if all.is_empty() { Err("Couldn't reach Horizon's list of versions. Check your internet connection and try again.".into()) } else { Ok(all) }
}

/// The version for an instance that becomes a Horizon one: its own if there can be a build of it.
/// Overgrove used to play 26.4.1 whatever the instance said.
pub fn horizon_fit(version: &str) -> String {
    let (n, plain, _) = order(version);
    if plain && n >= vec![26, 3] && n != [26, 4] { version.into() } else { "26.4.1".into() }
}

/// The Minecraft an unpacked build is, from the list it brings along.
pub(super) fn built_for(exe: &Path) -> Option<String> {
    lock_of(exe.parent()?).ok()?["minecraft"]["version"].as_str().map(String::from)
}
fn lock_of(dir: &Path) -> Result<serde_json::Value, String> {
    let path = dir.join("research-lock.json");
    fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| "This build of Horizon is damaged. Pick another in Options.".into())
}

pub(super) fn is_old(exe: &Path) -> bool {
    built_for(exe).as_deref() == Some(OLD)
}

/// The same file in a second place, without taking its room twice where the disk can do that.
fn link(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Ok(());
    }
    let made = to.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(drop)));
    made.map_err(|e| format!("Couldn't put {} in place for Horizon: {e}", to.display()))
}

/// Makes the files an old build plays from, out of Mojang's own. Takes about a minute, once for each build.
pub(super) fn prepare_old(s: &Shared, root: &Path, dir: &Path, prepare: &Path) -> Result<PathBuf, String> {
    let lock = lock_of(dir)?;
    let local = dir.join(".local");
    let made = local.join("horizon-client").join(OLD);
    let done = made.join("overgrove-ready");
    if done.is_file() {
        return Ok(made);
    }
    let failed = |e: std::io::Error| format!("Couldn't prepare Horizon: {e}");
    let staged = dir.join("mc");
    for d in [&local, &staged] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(failed)?;
        }
    }
    s.set(Phase::Installing, format!("Preparing Minecraft {OLD} for Horizon"), 0.1);
    // It only takes the version file it was made with, which Mojang has replaced since.
    let sha1 = lock["minecraft"]["manifest_sha1"].as_str().filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("This build of Horizon is damaged. Pick another in Options.")?;
    let json = root.join("meta/versions").join(format!("{OLD}-{sha1}.json"));
    let raw = net::cached(&format!("https://piston-meta.mojang.com/v1/packages/{sha1}/{OLD}.json"), &json, Some(sha1))?;
    let mut version: Version = parse(&raw, &json)?;
    // Minecraft itself has a newer list of sounds under the same name.
    let index = version.asset_index.as_mut().ok_or("Minecraft has no list of sounds.")?;
    let id = std::mem::take(&mut index.id);
    check_id(&id)?;
    index.id = format!("{id}-{}", index.sha1);
    let assets = asset_list(root, &version, OLD)?;
    let client = version.client_job(root, OLD)?;
    let client_jar = client.path.clone();
    let mut files: Vec<Job> = version.libraries(root, &Env::standard(&[]))?.jobs;
    files.extend(assets.jobs);
    files.push(client);
    let linked: Vec<PathBuf> = files.iter().map(|j| j.path.clone()).collect();
    let server = server_job(root, OLD, &raw).ok_or("Mojang's list has no Minecraft server, which Horizon needs.")?;
    let server_jar = server.path.clone();
    files.push(server);
    let (java, java_jobs) = java_files(root, version.java_version.as_ref().map_or("jre-legacy", |j| j.component.as_str()))?;
    files.extend(java_jobs);
    let missing = net::missing(files);
    let total: u64 = missing.iter().map(|j| j.size).sum();
    let got = AtomicU64::new(0);
    net::download_all(&missing, &s.cancel, &|add| {
        let cur = got.fetch_add(add.max(0) as u64, Relaxed) + add.max(0) as u64;
        s.set(Phase::Installing, format!("Downloading Minecraft {OLD} for Horizon"), 0.15 + 0.35 * (cur as f32 / total.max(1) as f32).min(1.0));
    })?;

    s.set(Phase::Installing, "Laying out Minecraft's files", 0.5);
    for f in &linked {
        s.check()?;
        let rel = f.strip_prefix(root).map_err(|_| "A game file is outside Overgrove's folder.")?;
        link(f, &staged.join(rel))?;
    }
    link(&client_jar, &staged.join(format!("versions/{OLD}/{OLD}.jar")))?;
    link(&json, &staged.join(format!("versions/{OLD}/{OLD}.json")))?;
    link(&assets.path, &staged.join(format!("assets/indexes/{id}.json")))?;

    let home = java.parent().and_then(Path::parent).unwrap_or(root);
    let (output, input) = std::io::pipe().map_err(failed)?;
    let mut command = Command::new(prepare);
    command.arg("--root").arg(dir).arg("--prepare").arg("--server-jar").arg(&server_jar).arg("--minecraft-dir").arg(&staged);
    command.env("JAVA_HOME", home).env("HORIZON_HOME", &staged).stdin(Stdio::null());
    sys::hide(&mut command);
    let mut child = command.stdout(input.try_clone().map_err(failed)?).stderr(input).spawn().map_err(failed)?;
    drop(command);
    // Its lines come seconds apart, so they are read elsewhere and Cancel is answered here.
    let (say, said) = mpsc::channel::<String>();
    thread::spawn(move || BufReader::new(output).lines().map_while(Result::ok).try_for_each(|l| say.send(l)));
    let (mut last, mut steps) = (String::new(), 0);
    let status = loop {
        if s.cancel.load(Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        match said.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => {
                steps += 1;
                last = l;
                let words = last.split(" (").next().unwrap_or_default();
                if ["Exporting", "Running", "Writing", "Copying"].iter().any(|w| words.starts_with(w)) {
                    s.set(Phase::Installing, format!("Preparing Horizon: {}", words.to_lowercase()), 0.52 + 0.4 * (steps as f32 / 26.0).min(1.0));
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break child.wait().map_err(failed)?,
        }
    };
    if !status.success() {
        return Err(format!("Horizon couldn't prepare Minecraft {OLD}. {}", last.chars().take(200).collect::<String>()));
    }
    s.set(Phase::Installing, "Adding Minecraft's sounds", 0.94);
    for (name, hash) in sound_files(&fs::read(&assets.path).map_err(failed)?)? {
        link(&root.join("assets/objects").join(&hash[..2]).join(&hash), &made.join("assets").join(safe_rel(&name)?))?;
    }
    // What it needed only for this: 640 MB.
    let _ = fs::remove_dir_all(&staged);
    for e in fs::read_dir(&local).into_iter().flatten().flatten().filter(|e| e.file_name() != "horizon-client" && e.path().is_dir()) {
        let _ = fs::remove_dir_all(e.path());
    }
    fs::write(&done, "").map_err(failed)?;
    Ok(made)
}

fn sound_files(index: &[u8]) -> Result<Vec<(String, String)>, String> {
    let index: serde_json::Value = serde_json::from_slice(index).map_err(|_| "The list of game assets is damaged.")?;
    let all = index["objects"].as_object().into_iter().flatten();
    Ok(all
        .filter(|(n, _)| *n == "minecraft/sounds.json" || n.starts_with("minecraft/sounds/"))
        .filter_map(|(n, o)| Some((n.clone(), o["hash"].as_str().filter(|h| h.len() == 40 && h.bytes().all(|b| b.is_ascii_hexdigit()))?.to_string())))
        .collect())
}

pub(super) fn server_job(root: &Path, mc: &str, version_json: &[u8]) -> Option<Job> {
    let v: serde_json::Value = serde_json::from_slice(version_json).ok()?;
    let s = &v["downloads"]["server"];
    Some(Job { url: s["url"].as_str()?.into(), path: root.join("versions").join(mc).join("server.jar"), sha1: s["sha1"].as_str().map(Into::into), size: s["size"].as_u64().unwrap_or(0) })
}

/// Builds an instance still asks for, so tidying leaves them.
pub(super) fn chosen(root: &Path, folder: &Path) -> bool {
    let (name, mc) = (folder.file_name().unwrap_or_default().to_string_lossy().into_owned(), find_horizon_exe(folder).and_then(|e| built_for(&e)));
    fs::read_dir(root.join("instances")).into_iter().flatten().flatten().any(|e| {
        let i: Option<Instance> = fs::read(e.path().join("instance.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        i.is_some_and(|i| i.loader == Loader::Horizon && match &i.loader_version { Some(v) => *v == name, None => mc.as_ref() == Some(&i.version) })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_know_their_minecraft() {
        assert!(for_windows("v0.2.47") && for_windows("v0.2.100") && for_windows("nightly-2026-12-28"));
        assert!(!for_windows("v0.2.46") && !for_windows("v0.1.99"));
        let nowhere = Path::new("nowhere");
        assert_eq!((minecraft_of(nowhere, "v0.2.47"), minecraft_of(nowhere, "v0.2.97")), (Some("26.3".into()), Some("26.3".into())));
        assert_eq!(version_in("pub const VERSION_ID: &str = \"26.4.1\";\n").as_deref(), Some("26.4.1"));
        assert_eq!(version_in("VERSION_ID: &str = \"../x\""), None);
        assert_eq!(["1.21.11", "26.4-rc-1", "26.4", "26.3", "26.5"].map(horizon_fit), ["26.4.1", "26.4.1", "26.4.1", "26.3", "26.5"]);
    }

    #[test]
    fn only_sounds_are_added() {
        let h = "a".repeat(40);
        let index = serde_json::json!({"objects": {"minecraft/sounds.json": {"hash": h}, "minecraft/sounds/a.ogg": {"hash": h}, "minecraft/lang/de.json": {"hash": h}, "minecraft/sounds/b.ogg": {"hash": "short"}}});
        let got: Vec<String> = sound_files(index.to_string().as_bytes()).unwrap().into_iter().map(|f| f.0).collect();
        assert_eq!(got, ["minecraft/sounds.json", "minecraft/sounds/a.ogg"]);
    }

    /// Asks GitHub.
    #[test]
    #[ignore]
    fn real_horizon_builds() {
        let dir = std::env::temp_dir().join(format!("overgrove-hz-{}", std::process::id()));
        let all = builds(&dir).unwrap();
        println!("{all:?}");
        assert!(all.len() > 50 && all[0].0 == NIGHTLY && all.iter().any(|b| b.1 == "26.3"));
        fs::remove_dir_all(dir).unwrap();
    }
}
