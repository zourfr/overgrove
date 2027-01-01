//! Checks every file of a profile and fetches damaged ones again. Worlds, mods, config and
//! other files of the player are never looked at.

use crate::{
    launch,
    meta::{self, Env, Version},
    net::{self, CANCELLED, Job},
    store::{Instance, check_id},
    transfer::Progress,
};
use std::{fs, path::Path, sync::atomic::AtomicBool, sync::atomic::Ordering::Relaxed};

#[derive(Clone, Copy, Debug)]
pub struct Repair {
    pub checked: usize,
    pub fixed: usize,
}

/// A jar without a checksum is fine if every entry in it can be read.
fn readable_jar(path: &Path) -> bool {
    let Ok(mut zip) = fs::File::open(path).map_err(drop).and_then(|f| zip::ZipArchive::new(f).map_err(drop)) else { return false };
    (0..zip.len()).all(|i| zip.by_index(i).is_ok_and(|mut e| std::io::copy(&mut e, &mut std::io::sink()).is_ok()))
}

fn intact(job: &Job) -> bool {
    job.present()
        && match &job.sha1 {
            Some(sha1) => net::matches_sha1(&job.path, sha1),
            None => job.path.extension().is_none_or(|e| e != "jar") || readable_jar(&job.path),
        }
}

pub fn repair(root: &Path, instance: &Instance, progress: Progress) -> Result<Repair, String> {
    let root: std::path::PathBuf = std::path::absolute(root).unwrap_or_else(|_| root.into()).components().collect();
    let root = root.as_path();
    let say = |text: &str, at: f32| if progress(text, at) { Ok(()) } else { Err(CANCELLED.to_string()) };
    say("Reading the file lists", 0.0)?;
    let cancel = AtomicBool::new(false);
    let mc = instance.version.as_str();
    check_id(&instance.id)?;
    let resolve = || meta::resolve(root, mc, instance.loader, instance.loader_version.as_deref(), &cancel);
    let (version, install) = resolve()?;
    let env = Env::standard(&[]);

    let libs = version.libraries(root, &env)?;
    let client = version.client_job(root, mc)?;
    let jar = client.path.clone();
    let mut jobs = vec![client];
    jobs.extend(libs.jobs);
    jobs.extend(launch::log_config(root, &version)?.map(|(_, job)| job));
    if let Some(install) = &install {
        jobs.extend(Version { libraries: install.libraries.clone(), ..Default::default() }.libraries(root, &env)?.jobs);
    }
    // A chosen Java isn't ours to repair; Mojang's still runs installers.
    let own_java = instance.java.as_deref().is_some_and(|j| !j.trim().is_empty());
    let component = version.java_version.as_ref().map_or("jre-legacy", |j| j.component.as_str());
    let (java, java_jobs) = if !own_java || install.is_some() { launch::java_files(root, component)? } else { Default::default() };
    jobs.extend(java_jobs);
    let index = launch::asset_list(root, &version, mc)?;
    jobs.extend(index.jobs);

    let mut seen = std::collections::HashSet::new();
    jobs.retain(|j| seen.insert(j.path.clone()));
    let total = jobs.len() + libs.local.len();
    let mut bad = Vec::new();
    for (i, job) in jobs.into_iter().enumerate() {
        if i % 50 == 0 {
            say("Checking files", 0.6 * i as f32 / total.max(1) as f32)?;
        }
        if !intact(&job) {
            bad.push(job);
        }
    }
    let mut fixed = bad.len();
    let size: u64 = bad.iter().map(|j| j.size).sum();
    let done = std::sync::atomic::AtomicU64::new(0);
    let report = |n: i64| {
        let all = done.fetch_add(n as u64, Relaxed).wrapping_add(n as u64);
        if !progress(&format!("Downloading damaged files{}", net::amount(all, size)), 0.6 + 0.2 * (all as f32 / size.max(1) as f32).min(1.0)) {
            cancel.store(true, Relaxed);
        }
    };
    if !bad.is_empty() {
        net::download_all(&bad, &cancel, &report)?;
    }

    // Files a Forge installer built or brought along.
    if let Some(install) = &install {
        say("Checking the loader's files", 0.8)?;
        let broken: Vec<_> = libs.local.iter().filter(|(path, sha1)| !sha1.as_ref().is_none_or(|s| net::matches_sha1(path, s))).collect();
        if !broken.is_empty() || !install.intact(root) {
            fixed += broken.len().max(1);
            for (path, _) in &broken {
                let _ = fs::remove_file(path); // ours, and about to be made again
            }
            install.forget(root);
            // Resolving again unpacks what came inside the installer.
            let (_, again) = resolve()?;
            let again = again.ok_or("The loader changed while repairing. Try again.")?;
            again.run(root, &java.with_file_name("java.exe"), &cancel, &|i, n| {
                if !progress("Setting up the loader again", 0.8 + 0.1 * i as f32 / n.max(1) as f32) {
                    cancel.store(true, Relaxed);
                }
            })?;
        }
        let named = launch::named_jar(root, &jar, &version.id)?;
        if fs::read(&named).ok() != fs::read(&jar).ok() {
            fs::copy(&jar, &named).map_err(|e| format!("Couldn't copy the game file: {e}"))?;
            fixed += 1;
        }
    }

    say("Unpacking again", 0.9)?;
    let natives = root.join("natives").join(mc);
    for (native, exclude) in &libs.natives {
        fs::create_dir_all(&natives).map_err(|e| format!("Couldn't create {}: {e}", natives.display()))?;
        launch::extract_natives(native, exclude, &natives, true)?;
    }
    // Old versions' named copies under assets/; a "resources" folder in the game is left alone.
    if index.named && !index.in_game {
        let assets = launch::read_assets(&index.path)?;
        launch::copy_named_assets(&assets, &root.join("assets/objects"), &root.join("assets/virtual").join(&index.id), true)?;
    }
    progress("Done", 1.0);
    Ok(Repair { checked: total, fixed })
}
