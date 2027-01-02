//! Overgrove installs itself: one file that puts itself in place, and takes itself away again.
use crate::{config::VERSION, win};
use std::{env, fs, path::{Path, PathBuf}, process::Command};
#[cfg(windows)]
use windows::{
    Win32::{
        Storage::FileSystem::*,
        System::Registry::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};

/// Tests install somewhere else, under another name.
fn aside(name: &str) -> Option<PathBuf> {
    env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}
#[cfg(not(windows))]
pub fn dir() -> PathBuf {
    aside("OVERGROVE_INSTALL").unwrap_or_default()
}
#[cfg(windows)]
pub fn dir() -> PathBuf {
    aside("OVERGROVE_INSTALL").unwrap_or_else(|| PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Overgrove"))
}
/// Opened from Downloads rather than from where it lives, and not asked to run as it is.
pub fn wanted() -> bool {
    if aside("OVERGROVE_SETUP").is_some() {
        return true;
    }
    #[cfg(windows)]
    {
        let me = env::current_exe().unwrap_or_default();
        // Next to a file named "portable", Overgrove runs where it is.
        aside("OVERGROVE_HOME").is_none() && !same(&me, &exe()) && !me.with_file_name("portable").exists() && !env::args().any(|a| a == "--portable")
    }
    #[cfg(not(windows))]
    false
}
#[cfg(not(windows))]
pub fn installed() -> bool {
    false
}
#[cfg(windows)]
pub fn installed() -> bool {
    exe().exists()
}

/// This file is not an install on Linux: an AppImage runs where it is.
#[cfg(not(windows))]
pub fn newer_installed() -> bool {
    false
}
#[cfg(not(windows))]
pub fn open_newer() -> bool {
    false
}
#[cfg(not(windows))]
pub fn install(_menu: bool, _desktop: bool) -> std::result::Result<(), String> {
    Err("An AppImage is already its own install".into())
}
#[cfg(not(windows))]
pub fn open_installed() -> std::result::Result<(), String> {
    Err("There is no other Overgrove installed".into())
}

pub fn parts(v: &str) -> [u16; 3] {
    let mut n = v.split(['.', '-']).map(|n| n.parse().unwrap_or(0));
    std::array::from_fn(|_| n.next().unwrap_or(0))
}

#[cfg(windows)]
mod native {
use super::aside;
/// The installed Overgrove is newer than this file: an old download must not take its place.
/// When its version can't be read, installing goes on as usual.
pub fn newer_installed() -> bool {
    version_of(&exe()).is_some_and(|v| v > parts(VERSION))
}
/// Opens the installed one with what this one was asked.
pub fn open_newer() -> bool {
    Command::new(exe()).args(env::args_os().skip(1)).env_remove("OVERGROVE_SETUP").spawn().is_ok()
}
/// The version written into a program file, as Windows shows it under Properties.
fn version_of(file: &Path) -> Option<[u16; 3]> {
    let file = HSTRING::from(file);
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        let mut data = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).is_err() {
            return None;
        }
        let (mut at, mut len) = (std::ptr::null_mut(), 0);
        let found = VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut at, &mut len).as_bool();
        let v = (found && len as usize >= size_of::<VS_FIXEDFILEINFO>()).then(|| std::ptr::read_unaligned(at as *const VS_FIXEDFILEINFO))?;
        Some([(v.dwFileVersionMS >> 16) as u16, v.dwFileVersionMS as u16, (v.dwFileVersionLS >> 16) as u16])
    }
}pub fn exe() -> PathBuf {
    dir().join("Overgrove.exe")
}
fn key() -> HSTRING {
    let test = if aside("OVERGROVE_INSTALL").is_some() { " (test)" } else { "" };
    HSTRING::from(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Overgrove{test}"))
}
fn links() -> [PathBuf; 2] {
    if let Some(d) = aside("OVERGROVE_INSTALL") {
        return [d.join("links").join("Start menu.lnk"), d.join("links").join("Desktop.lnk")];
    }
    [win::known(&FOLDERID_Programs), win::known(&FOLDERID_Desktop)].map(|d| d.unwrap_or_default().join("Overgrove.lnk"))
}
fn same(a: &Path, b: &Path) -> bool {
    fs::canonicalize(a).ok().zip(fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b)
}

pub fn install(start_menu: bool, desktop: bool) -> std::result::Result<(), String> {
    if newer_installed() {
        return Ok(());
    }
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let (dir, to) = (dir(), exe());
    let e = |e: std::io::Error| format!("Overgrove could not be copied to {}: {e}", dir.display());
    fs::create_dir_all(&dir).map_err(e)?;
    if !same(&me, &to) {
        let part = to.with_extension("part");
        fs::copy(&me, &part).map_err(e)?;
        if to.exists() {
            crate::update::step_aside(&to).map_err(e)?;
        }
        fs::rename(&part, &to).map_err(e)?;
    }
    let bad = |e: windows::core::Error| format!("Overgrove is installed, but Windows refused a shortcut: {}", e.message());
    for (link, want) in links().iter().zip([start_menu, desktop]) {
        if want {
            crate::desktop::shortcut(link, &to, "").map_err(bad)?;
        }
    }
    register(&to).map_err(bad)
}
fn register(exe: &Path) -> Result<()> {
    unsafe {
        let mut k = HKEY::default();
        RegCreateKeyExW(HKEY_CURRENT_USER, &key(), None, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut k, None).ok()?;
        let text = |n: PCWSTR, v: String| {
            let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            RegSetValueExW(k, n, None, REG_SZ, Some(&v)).ok()
        };
        let number = |n: PCWSTR, v: u32| RegSetValueExW(k, n, None, REG_DWORD, Some(&v.to_le_bytes())).ok();
        let at = exe.display().to_string();
        let done = text(w!("DisplayName"), "Overgrove".into())
            .and_then(|_| text(w!("DisplayVersion"), VERSION.into()))
            .and_then(|_| text(w!("Publisher"), "Overgrove".into()))
            .and_then(|_| text(w!("DisplayIcon"), at.clone()))
            .and_then(|_| text(w!("InstallLocation"), exe.parent().unwrap_or(exe).display().to_string()))
            .and_then(|_| text(w!("UninstallString"), format!("\"{at}\" --uninstall")))
            .and_then(|_| number(w!("EstimatedSize"), fs::metadata(exe).map_or(0, |m| (m.len() / 1024) as u32)))
            .and_then(|_| number(w!("NoModify"), 1))
            .and_then(|_| number(w!("NoRepair"), 1));
        let _ = RegCloseKey(k);
        done
    }
}
/// After an update, Windows' list of programs shows the new version.
pub fn refresh() {
    if env::current_exe().is_ok_and(|me| same(&me, &exe())) {
        let _ = register(&exe());
    }
}
pub fn open_installed() -> std::result::Result<(), String> {
    Command::new(exe()).arg("--again").env_remove("OVERGROVE_SETUP").spawn().map(|_| ()).map_err(|e| format!("Overgrove is installed, but Windows didn't start it: {e}"))
}

/// From Windows' list of programs. Worlds are never touched.
pub fn uninstall(data: &Path) {
    let quiet = env::args().any(|a| a == "--quiet");
    let ask = HSTRING::from(format!("Remove Overgrove from this PC?\n\nYour worlds, instances and skins stay in\n{}", data.display()));
    if !quiet && unsafe { MessageBoxW(None, &ask, w!("Uninstall Overgrove"), MB_OKCANCEL | MB_ICONQUESTION) } != IDOK {
        return;
    }
    for l in links() {
        let _ = fs::remove_file(l);
    }
    if aside("OVERGROVE_INSTALL").is_none() {
        let _ = crate::desktop::taskbar(&[]);
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &key());
    }
    // A running program cannot delete itself, but it can move out of the way. Windows clears its temporary folder.
    if let Ok(me) = env::current_exe() {
        if same(&me, &exe()) {
            let away = env::temp_dir().join(format!("overgrove-removed-{}.exe", std::process::id()));
            if fs::rename(&me, &away).is_err() {
                // The temporary folder is on another drive.
                let _ = fs::rename(&me, me.with_extension("old"));
            }
        }
    }
    crate::update::tidy(&exe());
    // Only goes when nothing else is in it.
    let _ = fs::remove_dir(dir());
    if !quiet {
        unsafe { MessageBoxW(None, w!("Overgrove is removed."), w!("Uninstall Overgrove"), MB_OK | MB_ICONINFORMATION) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(parts("0.1.9") < parts("0.1.12") && parts("0.1.12") < parts("0.2.0"));
        assert_eq!(parts("0.2.0-beta"), [0, 2, 0]);
    }
    #[test]
    fn a_version_is_read_from_a_program_file_or_not_at_all() {
        #[cfg(windows)]
        {
            let system = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32").join("kernel32.dll");
            assert!(version_of(&system).is_some_and(|v| v[0] >= 6));
            assert!(version_of(Path::new("Cargo.toml")).is_none() && version_of(Path::new("no such file")).is_none());
        }
    }
}

}
#[cfg(windows)]
pub use native::*;
