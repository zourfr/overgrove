//! Overgrove outside its window: the taskbar list, shortcuts, the tray, and what they ask for.
use std::{path::Path, sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed}};
#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::{StructuredStorage::PROPVARIANT, *}, DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW, Shutdown::ShutdownBlockReasonCreate},
        UI::{Shell::{Common::*, PropertiesSystem::*, *}, WindowsAndMessaging::*},
    },
    core::*,
};

/// "Start this instance", from a shortcut or the taskbar list. `join` is a server, or "world:" and a name.
#[derive(Clone, PartialEq, Debug)]
pub struct Ask {
    pub id: String,
    pub join: Option<String>,
}
impl Ask {
    pub fn from(args: impl Iterator<Item = String>) -> Option<Ask> {
        let args: Vec<String> = args.collect();
        let after = |name: &str| args.iter().position(|a| a == name).and_then(|n| args.get(n + 1)).cloned();
        after("--start").map(|id| Ask { id, join: after("--join") })
    }
    /// None for anything a command line could read as more than two values.
    fn line(&self) -> Option<String> {
        let ok = |s: &str| !s.is_empty() && !s.contains(['"', '\n']) && !s.ends_with('\\');
        match &self.join {
            Some(j) => (ok(&self.id) && ok(j)).then(|| format!("--start \"{}\" --join \"{j}\"", self.id)),
            None => ok(&self.id).then(|| format!("--start \"{}\"", self.id)),
        }
    }
}

// Everything else speaks to Windows itself; Linux answers with its own quiet no-ops.
/* ---------- progress on the taskbar button ---------- */
pub const CLEAR: u8 = 0;
pub const UNKNOWN: u8 = 1;
pub const FILLING: u8 = 2;
pub const RED: u8 = 4;
#[cfg(windows)]
mod native {
use super::*;

const ASKED: usize = 0x4F47;
/// Shows the Overgrove that is already open, and passes on what this start was for.
pub fn hand_over(to: HWND, ask: Option<Ask>) {
    let words = ask.map_or(String::new(), |a| format!("{}\n{}", a.id, a.join.unwrap_or_default()));
    let data = COPYDATASTRUCT { dwData: ASKED, cbData: words.len() as u32, lpData: words.as_ptr() as _ };
    unsafe {
        let _ = SendMessageTimeoutW(to, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const _ as _), SMTO_ABORTIFHUNG, 5000, None);
        let _ = SetForegroundWindow(to);
    }
}
/// What another start of Overgrove sent. Any program can send this, so the app still checks every word.
pub fn received(h: HWND, l: LPARAM) -> Option<Ask> {
    let d = unsafe { (l.0 as *const COPYDATASTRUCT).as_ref() }.filter(|d| d.dwData == ASKED && d.cbData < 4096)?;
    show(h);
    if d.cbData == 0 || d.lpData.is_null() {
        return None;
    }
    let words = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(d.lpData as *const u8, d.cbData as usize) }).into_owned();
    let (id, join) = words.split_once('\n')?;
    Some(Ask { id: id.into(), join: (!join.is_empty()).then(|| join.into()) })
}

/// Only from the window's own thread. Windows without a taskbar just says no.
pub fn progress(h: HWND, percent: u32, state: u8) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(list) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else { return };
        let _ = list.SetProgressState(h, TBPFLAG(state as i32));
        if state == FILLING || state == RED {
            let _ = list.SetProgressValue(h, percent as u64, 100);
        }
    }
}

/* ---------- shortcuts ---------- */
fn link(to: &Path, args: &str, title: Option<&str>) -> Result<IShellLinkW> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(to))?;
        l.SetArguments(&HSTRING::from(args))?;
        l.SetWorkingDirectory(&HSTRING::from(to.parent().unwrap_or(to)))?;
        l.SetIconLocation(&HSTRING::from(to), 0)?;
        l.SetDescription(w!("Minecraft launcher"))?;
        if let Some(t) = title {
            const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xf29f85e0_4ff9_1068_ab91_08002b27b3d9), pid: 2 };
            let p: IPropertyStore = l.cast()?;
            p.SetValue(&TITLE, &PROPVARIANT::from(t))?;
            p.Commit()?;
        }
        Ok(l)
    }
}
pub fn shortcut(at: &Path, to: &Path, args: &str) -> Result<()> {
    if let Some(d) = at.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    unsafe { link(to, args, None)?.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true) }
}
/// A shortcut on the desktop that goes straight into the game. Never replaces a file.
pub fn on_desktop(name: &str, ask: &Ask) -> std::result::Result<(), String> {
    let plain: String = name.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).take(80).collect();
    let plain = plain.trim().trim_end_matches('.');
    let desk = crate::win::known(&FOLDERID_Desktop).ok_or("Windows didn't say where your desktop is.")?;
    let at = desk.join(format!("{}.lnk", if plain.is_empty() { "Minecraft" } else { plain }));
    if at.exists() {
        return Err(format!("Your desktop already has a shortcut called {plain}."));
    }
    let args = ask.line().ok_or("This instance's folder has a name a shortcut can't hold.")?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    shortcut(&at, &me, &args).map_err(|e| format!("Windows refused the shortcut: {}", e.message()))
}

/// What a right click on Overgrove in the taskbar offers. An empty list takes it away.
pub fn taskbar(items: &[(String, Ask)]) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
        if items.is_empty() {
            return list.DeleteList(None);
        }
        let me = std::env::current_exe().map_err(|_| Error::from(E_FAIL))?;
        let _: IObjectArray = list.BeginList(&mut 0)?;
        let all: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
        for (title, ask) in items {
            if let Some(args) = ask.line() {
                all.AddObject(&link(&me, &args, Some(title))?)?;
            }
        }
        list.AddUserTasks(&all)?;
        list.CommitList()
    }
}

/* ---------- the tray ---------- */
pub const TRAY: u32 = WM_APP + 1;
static AWAY: AtomicBool = AtomicBool::new(false);
/// Windows sends this when the taskbar starts again and has forgotten every icon.
static TASKBAR: AtomicU32 = AtomicU32::new(0);

fn icon(h: HWND, how: NOTIFY_ICON_MESSAGE) -> bool {
    let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: TRAY, ..Default::default() };
    for (a, b) in d.szTip.iter_mut().zip("Overgrove".encode_utf16()) {
        *a = b;
    }
    unsafe {
        d.hIcon = GetModuleHandleW(None).and_then(|m| LoadIconW(Some(m.into()), PCWSTR(1 as _))).unwrap_or_default();
        Shell_NotifyIconW(how, &d).as_bool()
    }
}
/// Tells Windows, while it shuts down, why it should wait for us.
pub fn hold_shutdown(h: HWND) {
    if overgrove_core::server_alive() {
        let _ = unsafe { ShutdownBlockReasonCreate(h, w!("Saving the world of your Minecraft server")) };
    }
}
pub fn away() -> bool {
    AWAY.load(Relaxed)
}
/// Closes the window and leaves an icon by the clock. Without an icon the window stays, or nobody could find it again.
pub fn hide(h: HWND) {
    if !away() && icon(h, NIM_ADD) {
        AWAY.store(true, Relaxed);
        TASKBAR.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Relaxed);
        let _ = unsafe { ShowWindow(h, SW_HIDE) };
    }
}
pub fn show(h: HWND) {
    if AWAY.swap(false, Relaxed) {
        icon(h, NIM_DELETE);
        let _ = unsafe { ShowWindow(h, SW_SHOW) };
    }
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}
/// Answers the tray's messages. True when the player chose to quit.
pub fn tray(h: HWND, m: u32, l: LPARAM) -> bool {
    if m != TRAY {
        if m != 0 && m == TASKBAR.load(Relaxed) && away() {
            icon(h, NIM_ADD);
        }
        return false;
    }
    match l.0 as u32 {
        WM_LBUTTONUP => show(h),
        WM_RBUTTONUP => unsafe {
            let Ok(menu) = CreatePopupMenu() else { return false };
            let _ = AppendMenuW(menu, MF_STRING, 1, w!("Open Overgrove"));
            let _ = AppendMenuW(menu, MF_STRING, 2, w!("Quit Overgrove"));
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // Without this the menu stays open when the player clicks elsewhere.
            let _ = SetForegroundWindow(h);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, None, h, None).0;
            let _ = DestroyMenu(menu);
            match chosen {
                1 => show(h),
                2 => return true,
                _ => {}
            }
        },
        _ => {}
    }
    false
}
pub fn tidy(h: HWND) {
    if AWAY.swap(false, Relaxed) {
        icon(h, NIM_DELETE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_say_what_they_mean() {
        let read = |s: &[&str]| Ask::from(s.iter().map(|s| s.to_string()));
        assert_eq!(read(&["x", "--start", "grove", "--join", "world:My world"]), Some(Ask { id: "grove".into(), join: Some("world:My world".into()) }));
        assert_eq!((read(&["x"]), read(&["x", "--start"])), (None, None));
        let ask = |id: &str, join: Option<&str>| Ask { id: id.into(), join: join.map(String::from) }.line();
        assert_eq!(ask("grove", Some("world:My world")).unwrap(), "--start \"grove\" --join \"world:My world\"");
        assert!(ask("a\" --uninstall \"", None).is_none() && ask("a", Some("b\\")).is_none());
    }
    #[test]
    fn a_shortcut_starts_the_right_thing() {
        let dir = std::env::temp_dir().join(format!("overgrove-link-{}", std::process::id()));
        let (at, me) = (dir.join("My world.lnk"), std::env::current_exe().unwrap());
        shortcut(&at, &me, "--start \"grove\"").unwrap();
        let (mut path, mut args) = ([0u16; 1024], [0u16; 1024]);
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(at.as_path()), STGM_READ).unwrap();
            l.GetWorkingDirectory(&mut path).unwrap();
            l.GetArguments(&mut args).unwrap();
        }
        let text = |b: &[u16]| String::from_utf16_lossy(b).trim_end_matches('\0').to_string();
        assert_eq!((text(&path), text(&args)), (me.parent().unwrap().display().to_string(), "--start \"grove\"".to_string()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

}
#[cfg(windows)]
pub use native::*;
#[cfg(not(windows))]
pub fn progress(_h: isize, _percent: u32, _state: u8) {}
#[cfg(not(windows))]
pub fn shortcut(_at: &Path, _to: &Path, _args: &str) -> Result<(), String> {
    Err("shortcuts arrive with the desktop tranche".into())
}
#[cfg(not(windows))]
pub fn on_desktop(_name: &str, _ask: &Ask) -> std::result::Result<(), String> {
    Err("shortcuts arrive with the desktop tranche".into())
}
#[cfg(not(windows))]
pub fn taskbar(_items: &[(String, Ask)]) -> Result<(), String> {
    Err("the launcher's list arrives with the desktop tranche".into())
}
#[cfg(not(windows))]
pub fn hold_shutdown(_h: isize) {}
#[cfg(not(windows))]
pub fn away() -> bool {
    false
}
#[cfg(not(windows))]
pub fn hide(_h: isize) {}
#[cfg(not(windows))]
pub fn show(_h: isize) {}
#[cfg(not(windows))]
pub fn tray(_h: isize, _m: u32, _l: isize) -> bool {
    false
}
#[cfg(not(windows))]
pub fn tidy(_h: isize) {}
#[cfg(not(windows))]
pub fn hand_over(_to: isize, _ask: Option<Ask>) {}
