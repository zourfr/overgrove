//! Small Windows helpers.
use std::path::{Path, PathBuf};
#[cfg(windows)]
mod win32 {
use super::*;
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::CoTaskMemFree, DataExchange::*, Memory::*, Ole::CF_UNICODETEXT, SystemInformation::*, Threading::*},
        UI::{Controls::Dialogs::*, Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW}, WindowsAndMessaging::*},
    },
    core::*,
};

pub fn clipboard() -> String {
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u16;
            (!p.is_null()).then(|| {
                let s = PCWSTR(p).to_string().unwrap_or_default();
                let _ = GlobalUnlock(m);
                s
            })
        });
        let _ = CloseClipboard();
        s.unwrap_or_default()
    }
}
/// Opens a folder or a text file with whatever the player uses for it.
pub fn open(p: &Path) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_os_str()), None, None, SW_SHOWNORMAL) };
}
fn names(filter: &str) -> Vec<u16> {
    filter.replace('|', "\0").encode_utf16().chain([0, 0]).collect()
}
/// `filter` is like "Minecraft skin (*.png)|*.png".
pub fn pick(owner: HWND, title: &str, filter: &str) -> Option<PathBuf> {
    dialog(owner, title, filter, None)
}
pub fn save_as(owner: HWND, title: &str, filter: &str, name: &str) -> Option<PathBuf> {
    dialog(owner, title, filter, Some(name))
}
fn dialog(owner: HWND, title: &str, filter: &str, save: Option<&str>) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    for (b, c) in buf.iter_mut().zip(save.unwrap_or("").chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).take(200).collect::<String>().encode_utf16()) {
        *b = c;
    }
    let (filter, title) = (names(filter), HSTRING::from(title));
    let ext = HSTRING::from(save.and_then(|n| n.rsplit_once('.')).map_or("", |n| n.1));
    let mut o = OPENFILENAMEW { lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: owner, lpstrFilter: PCWSTR(filter.as_ptr()), lpstrFile: PWSTR(buf.as_mut_ptr()), nMaxFile: 1024, lpstrTitle: PCWSTR(title.as_ptr()), lpstrDefExt: PCWSTR(ext.as_ptr()), Flags: OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save.is_some() { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST }, ..Default::default() };
    unsafe { if save.is_some() { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } }.as_bool().then(|| PathBuf::from(String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)])))
}
pub fn copy(s: &str) -> bool {
    unsafe {
        let u: Vec<u16> = s.encode_utf16().chain([0]).collect();
        let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) else { return false };
        let p = GlobalLock(m) as *mut u16;
        if p.is_null() || OpenClipboard(None).is_err() {
            return false;
        }
        std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
        let _ = GlobalUnlock(m);
        let _ = EmptyClipboard();
        // Windows owns the memory once this succeeds.
        let ok = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
pub fn copy_image(path: &Path) -> bool {
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
    let Ok(file) = std::fs::File::open(path) else { return false };
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let Ok(mut reader) = decoder.read_info() else { return false };
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let Ok(info) = reader.next_frame(&mut buf) else { return false };
    let (w, h) = (info.width, info.height);
    if w == 0 || h == 0 {
        return false;
    }
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf[..info.buffer_size()].to_vec(),
        png::ColorType::Rgb => buf[..info.buffer_size()].chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
        png::ColorType::GrayscaleAlpha => buf[..info.buffer_size()].chunks_exact(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect(),
        png::ColorType::Grayscale => buf[..info.buffer_size()].iter().flat_map(|&g| [g, g, g, 255]).collect(),
        _ => return false,
    };
    let hdr = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w as i32,
        biHeight: h as i32,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: w * h * 4,
        ..Default::default()
    };
    let total = size_of::<BITMAPINFOHEADER>() + (w * h * 4) as usize;
    unsafe {
        let Ok(m) = GlobalAlloc(GMEM_MOVEABLE, total) else { return false };
        let p = GlobalLock(m) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(m));
            return false;
        }
        std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, p, size_of::<BITMAPINFOHEADER>());
        let dst = std::slice::from_raw_parts_mut(p.add(size_of::<BITMAPINFOHEADER>()), (w * h * 4) as usize);
        for y in 0..h as usize {
            let src_row = &rgba[(h as usize - 1 - y) * w as usize * 4..(h as usize - y) * w as usize * 4];
            let dst_row = &mut dst[y * w as usize * 4..(y + 1) * w as usize * 4];
            for (s, d) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = s[3];
            }
        }
        let _ = GlobalUnlock(m);
        if OpenClipboard(None).is_err() {
            let _ = GlobalFree(Some(m));
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(8 /* CF_DIB */, Some(HANDLE(m.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
/// Year, month, day, hour, minute in the player's own time.
pub fn local(t: std::time::SystemTime) -> [u16; 5] {
    use windows::Win32::{Foundation::FILETIME, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    let n = t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as u64 + 116_444_736_000_000_000;
    let f = FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 };
    let (mut u, mut l) = Default::default();
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut u);
        let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
    }
    [l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute]
}
pub fn known(f: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
pub fn downloads() -> Option<PathBuf> {
    known(&FOLDERID_Downloads)
}
/// Memory in this PC, in megabytes.
pub fn memory() -> u32 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.map_or(8192, |_| (m.ullTotalPhys >> 20) as u32)
}
pub fn hour() -> f32 {
    let t = unsafe { GetLocalTime() };
    t.wHour as f32 + t.wMinute as f32 / 60.0
}
/// How many seconds the player's clock is ahead of UTC.
pub fn offset() -> i64 {
    let (l, u) = unsafe { (GetLocalTime(), windows::Win32::System::SystemInformation::GetSystemTime()) };
    let m = (l.wHour as i64 - u.wHour as i64) * 60 + l.wMinute as i64 - u.wMinute as i64;
    // From UTC-12 to UTC+14, in quarters of an hour.
    let m = if m > 840 { m - 1440 } else if m < -720 { m + 1440 } else { m };
    (m as f64 / 15.0).round() as i64 * 900
}
/// Month, day and hour on the player's clock.
pub fn date() -> (u16, u16, u16) {
    let t = unsafe { GetLocalTime() };
    (t.wMonth, t.wDay, t.wHour)
}
/// Hands idle memory back to Windows.
/// Returns memory that was used and freed again, such as for unpacking pictures, to Windows.
pub fn tidy() {
    use windows::Win32::System::Memory::*;
    let v = [1u32, 0]; // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version, flags
    unsafe {
        let _ = HeapSetInformation(None, HEAP_INFORMATION_CLASS(3), Some(&v as *const _ as _), size_of_val(&v));
        if let Ok(h) = GetProcessHeap() {
            HeapCompact(h, HEAP_FLAGS(0));
        }
    }
}
/// What Task Manager shows for Overgrove, in MB. Windows before 2023 doesn't say.
pub fn footprint() -> f32 {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        others: [usize; 9],
        private_working_set: usize,
        shared: u64,
    }
    windows::core::link!("kernel32.dll" "system" fn K32GetProcessMemoryInfo(process: HANDLE, to: *mut Counters, size: u32) -> i32);
    let mut c = Counters { size: size_of::<Counters>() as u32, ..Default::default() };
    let known = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.size) } != 0;
    if known { c.private_working_set as f32 / 1048576.0 } else { f32::INFINITY }
}
pub fn on_battery() -> bool {
    windows::core::link!("kernel32.dll" "system" fn GetSystemPowerStatus(to: *mut [u8; 12]) -> i32);
    let mut s = [255; 12];
    // The first byte: 0 without the mains, 1 with it.
    unsafe { GetSystemPowerStatus(&mut s) != 0 && s[0] == 0 }
}
pub fn trim() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}
/// Opens a web page in the player's own browser.
pub fn browse(url: &str) {
    if url.starts_with("https://") {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    }
}
pub fn recycle(p: &Path) -> std::result::Result<(), String> {
    use windows::Win32::UI::Shell::*;
    let p: PathBuf = std::path::absolute(p).unwrap_or(p.into()).components().collect();
    let from: Vec<u16> = p.as_os_str().to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let flags = FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0 | FOF_WANTNUKEWARNING.0;
    let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: flags as u16, ..Default::default() };
    if unsafe { SHFileOperationW(&mut op) } == 0 && !p.exists() { Ok(()) } else { Err("It couldn't be moved to the recycle bin.".into()) }
}
}
#[cfg(windows)]
pub use win32::*;

/* ---------- Linux: the same answers, from the system Overgrove runs on ---------- */
#[cfg(not(windows))]
pub fn pick(_owner: isize, _title: &str, _filter: &str) -> Option<PathBuf> {
    None // the dialog tranche brings these; the settings page shows its paths meanwhile
}

#[cfg(not(windows))]
pub fn save_as(_owner: isize, _title: &str, _filter: &str, _name: &str) -> Option<PathBuf> {
    None
}

#[cfg(not(windows))]
pub fn copy(s: &str) -> bool {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(s.to_string())).is_ok()
}

#[cfg(not(windows))]
pub fn copy_image(_path: &Path) -> bool {
    false
}

#[cfg(not(windows))]
pub fn downloads() -> Option<PathBuf> {
    std::env::var_os("XDG_DOWNLOAD_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_dir()).or_else(|| {
        let home = std::env::var_os("HOME")?;
        let p = PathBuf::from(home).join("Downloads");
        p.is_dir().then_some(p)
    })
}

#[cfg(not(windows))]
pub fn browse(url: &str) {
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

#[cfg(not(windows))]
pub fn recycle(p: &Path) -> std::result::Result<(), String> {
    std::fs::remove_dir_all(p).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn local(t: std::time::SystemTime) -> [u16; 5] {
    let s = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (y, mo, d, h, mi) = civil(s);
    [y, mo, d, h, mi]
}

/// Year, month, day, hour and minute of a moment on this system's clock.
#[cfg(not(windows))]
pub fn date_now() -> (u16, u16, u16, u16, u16) {
    civil(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() + zone())
}

/// Days and seconds into a date, the civil way round (the leap rule folds in one formula).
#[cfg(not(windows))]
fn civil(s: u64) -> (u16, u16, u16, u16, u16) {
    let days = (s / 86400) as i64;
    let secs = s % 86400;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let d = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * d + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    ((y as u16).min(9999), m as u16, (d + 1) as u16, (secs / 3600) as u16, ((secs % 3600) / 60) as u16)
}

/// Seconds east of UTC, by asking the C library what the local clock says.
#[cfg(not(windows))]
fn zone() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
    let (h, mi) = clock();
    let local_mid = (now / 86400) * 86400 + (h as u64) * 3600 + (mi as u64) * 60;
    let q = ((local_mid as i64 - now as i64 + 450) / 900).clamp(-48, 56);
    (q * 900) as u64
}

#[cfg(not(windows))]
pub fn footprint() -> f32 {
    0.0
}

#[cfg(not(windows))]
pub fn trim() {}

#[cfg(not(windows))]
pub fn clipboard() -> String {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default()
}

#[cfg(not(windows))]
pub fn open(p: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
}

#[cfg(not(windows))]
pub fn memory() -> u32 {
    std::fs::read_to_string("/proc/meminfo").ok().and_then(|s| s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1).and_then(|k| k.parse::<u64>().ok()))).map_or(8192, |k| (k / 1024).min(1 << 16) as u32)
}

#[cfg(not(windows))]
pub fn hour() -> f32 {
    let (h, m) = clock();
    h as f32 + m as f32 / 60.0
}

/// How many seconds the player's clock is ahead of UTC.
#[cfg(not(windows))]
pub fn offset() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let (h, m) = clock();
    let local = (now / 86400) * 86400 + (h as i64) * 3600 + (m as i64) * 60;
    let q = ((local - now + 450) / 900).clamp(-48, 56);
    q * 900
}

/// Month, day and hour on the player's clock.
#[cfg(not(windows))]
pub fn date() -> (u16, u16, u16) {
    let (y, mo, d, h, _) = civil(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() + zone());
    let _ = y;
    (mo, d, h)
}

/// Hands idle memory back, the way the allocator on this system allows.
#[cfg(not(windows))]
pub fn tidy() {
    unsafe { libc::malloc_trim(0) };
}

#[cfg(not(windows))]
pub fn on_battery() -> bool {
    std::fs::read_dir("/sys/class/power_supply").ok().map(|d| d.filter_map(|e| e.ok()).any(|e| std::fs::read_to_string(e.path().join("status")).map(|s| s.trim() == "Discharging").unwrap_or(false))).unwrap_or(false)
}

#[cfg(not(windows))]
fn clock() -> (i32, i32) {
    use libc::{localtime_r, time, tm};
    let mut t: tm = unsafe { std::mem::zeroed() };
    let now = unsafe { time(std::ptr::null_mut()) };
    unsafe { localtime_r(&now, &mut t) };
    (t.tm_hour, t.tm_min)
}
