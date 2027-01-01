//! Manual check against the real servers. Uses OVERGROVE_HOME.
//!   try launch [vanilla|fabric|quilt] [seconds to keep the game open] [server]
//!   try ping <address>...
//!   try find                     (counts of other launchers' profiles)
//!   try import <file>
//!   try export <instance id> <to> [mrpack]
//!   try repair <instance id>
//!   try signin <client id>
//! Extra knobs: MC=<version>, MEM=<mb>, CANCEL_AFTER=<seconds from the start>,
//! NAME=<instance name> to launch an existing instance,
//! LEAVE=1 to exit once the game is playing, without closing it,
//! INSTALL=1 to stop as soon as every file is there and the game would start, and say how long that took.

use overgrove_core::*;
use std::time::{Duration, Instant};

/// The launcher's own peak memory, where the operating system tells it. Zero where it doesn't.
#[cfg(windows)]
fn peak_mb() -> usize {
    #[repr(C)]
    #[derive(Default)]
    struct MemoryCounters {
        cb: u32,
        faults: u32,
        peak_working_set: usize,
        rest: [usize; 7],
    }
    windows::core::link!("kernel32.dll" "system" fn K32GetProcessMemoryInfo(process: isize, counters: *mut MemoryCounters, cb: u32) -> i32);
    let mut c = MemoryCounters { cb: size_of::<MemoryCounters>() as u32, ..Default::default() };
    // -1 is the pseudo handle for this process.
    unsafe { K32GetProcessMemoryInfo(-1, &mut c, c.cb) };
    c.peak_working_set >> 20
}
#[cfg(not(windows))]
fn peak_mb() -> usize {
    0
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "ping") {
        for a in &args[1..] {
            let t = Instant::now();
            println!("{a}: {:?} in {:?}", ping(a), t.elapsed());
        }
        return;
    }
    if std::env::var_os("OVERGROVE_HOME").is_none() {
        return println!("Set OVERGROVE_HOME first.");
    }
    let report: Progress = &|_, _| true;
    match args.first().map(String::as_str) {
        Some("find") => {
            let t = Instant::now();
            let mut counts = std::collections::BTreeMap::new();
            for f in find_profiles() {
                *counts.entry(f.launcher).or_insert(0) += 1;
            }
            return println!("{counts:?} in {:?}", t.elapsed());
        }
        Some("import") => {
            let r = import_file(&mut Store::open(), args[1].as_ref(), report);
            return println!("{:?}", r.map(|i| (i.id, i.version, i.loader, i.loader_version)));
        }
        Some("repair") => {
            let store = Store::open();
            let Some(i) = store.instances.iter().find(|i| i.id == args[1]) else { return println!("no such instance") };
            let t = Instant::now();
            let r = repair(&store.root, i, report).map(|r| (r.checked, r.fixed));
            return println!("(checked, fixed) = {r:?} in {:?}, peak {} MB", t.elapsed(), peak_mb());
        }
        Some("signin") => {
            let s = SignIn::start(&Store::open().root, args.get(1).map_or("", String::as_str));
            while let SignInStatus::Working(_) = s.status() {
                std::thread::sleep(Duration::from_millis(100));
            }
            return println!("{:?}", s.status());
        }
        Some("export") => {
            let what = if args.get(3).is_some() { Export::Modrinth } else { Export::Everything };
            return println!("{:?}", export(&Store::open(), &args[1], args[2].as_ref(), what, report));
        }
        _ => {}
    }
    let loader = match args.get(1).map(String::as_str) {
        Some("fabric") => Loader::Fabric,
        Some("quilt") => Loader::Quilt,
        Some("forge") => Loader::Forge,
        Some("neoforge") => Loader::NeoForge,
        _ => Loader::Vanilla,
    };
    let keep = Duration::from_secs(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10));
    let mut store = Store::open();
    let env = |k: &str| std::env::var(k).ok();
    let cancel_after = env("CANCEL_AFTER").and_then(|s| s.parse().ok()).map_or(Duration::from_secs(1500), Duration::from_secs);
    let release = match versions(&store.root) {
        Ok(v) => match v.into_iter().find(|v| env("MC").map_or(v.release, |want| v.id == want)) {
            Some(v) => v.id,
            None => return println!("no release listed"),
        },
        Err(e) => return println!("{e}"),
    };
    let name = env("NAME").unwrap_or_else(|| format!("try {} {release}", loader.label()));
    let found = store.instances.iter().find(|i| i.name == name).cloned();
    let instance = match found.map(Ok).unwrap_or_else(|| store.create(&name, &release, loader)) {
        Ok(i) => i,
        Err(e) => return println!("{e}"),
    };
    println!("{name} in {}", store.game_dir(&instance.id).display());
    let start = Instant::now();
    let launch = Launch::start(store.root.clone(), instance, env("MEM").and_then(|m| m.parse().ok()).unwrap_or(2048), || Ok(Player::Demo), args.get(3).cloned(), None);
    let (mut last, mut printed, mut playing, mut cancelled, mut highest) = (None, Instant::now(), None, false, 0.0);
    loop {
        let s = launch.status();
        assert!(s.progress >= highest, "progress went backwards");
        highest = s.progress;
        if last.as_ref() != Some(&s.phase) || printed.elapsed() > Duration::from_secs(3) {
            println!("[{:7.2}s] {:?} {:.3} {} (launcher peak {} MB)", start.elapsed().as_secs_f32(), s.phase, s.progress, s.text, peak_mb());
            last = Some(s.phase.clone());
            printed = Instant::now();
        }
        match s.phase {
            Phase::Starting if env("INSTALL").is_some() && !cancelled => {
                println!("INSTALLED in {:.2}s, launcher peak {} MB", start.elapsed().as_secs_f32(), peak_mb());
                launch.cancel();
                cancelled = true;
            }
            Phase::Playing => {
                if env("LEAVE").is_some() {
                    drop(launch);
                    return println!("leaving the game running");
                }
                let since = *playing.get_or_insert_with(Instant::now);
                if since.elapsed() >= keep && !cancelled {
                    println!("cancelling; seconds_played = {}", launch.seconds_played());
                    launch.cancel();
                    cancelled = true;
                }
            }
            Phase::Finished | Phase::Failed(_) | Phase::Cancelled => break,
            _ => {}
        }
        // Also so it never waits forever for a window.
        if start.elapsed() > cancel_after && !cancelled {
            launch.cancel();
            cancelled = true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if std::env::var_os("CANCEL_AFTER").is_some() {
        std::thread::sleep(Duration::from_secs(3)); // let the download threads finish up
    }
    println!("done after {:.1}s, seconds_played = {}, launcher peak {} MB", start.elapsed().as_secs_f32(), launch.seconds_played(), peak_mb());
}
