//! The few places Overgrove touches the operating system itself, gathered in one room so the rest
//! of the engine stays the same everywhere. Windows keeps its own ways; Linux answers with the
//! ordinary Unix tools: files, /proc, libc and a small DNS question of its own.

use std::{path::Path, path::PathBuf, process::Command};

/// The name Mojang's rules and native classifiers use for this operating system.
#[cfg(windows)]
pub(crate) const RULE_OS: &str = "windows";
#[cfg(not(windows))]
pub(crate) const RULE_OS: &str = "linux";

/// Between a classpath's entries. Windows and the JVM agree to disagree.
#[cfg(windows)]
pub(crate) const CLASS_SEP: &str = ";";
#[cfg(not(windows))]
pub(crate) const CLASS_SEP: &str = ":";

/// Mojang's key for this PC in its list of Java runtimes.
#[cfg(all(windows, target_arch = "x86_64"))]
pub(crate) const JAVA_RUNTIME: &str = "windows-x64";
#[cfg(all(windows, target_arch = "aarch64"))]
pub(crate) const JAVA_RUNTIME: &str = "windows-arm64";
#[cfg(all(not(windows), target_arch = "x86_64"))]
pub(crate) const JAVA_RUNTIME: &str = "linux-x64";
#[cfg(all(not(windows), target_arch = "aarch64"))]
pub(crate) const JAVA_RUNTIME: &str = "linux-arm64";
#[cfg(all(not(windows), target_arch = "x86"))]
pub(crate) const JAVA_RUNTIME: &str = "linux-i386";
#[cfg(all(not(windows), not(any(target_arch = "x86_64", target_arch = "aarch64", target_arch = "x86"))))]
pub(crate) const JAVA_RUNTIME: &str = "";

/// The Java in a runtime folder. Windows' quiet one opens no console window.
#[cfg(windows)]
pub(crate) fn java_exe(runtime: &Path) -> PathBuf {
    runtime.join("bin").join("javaw.exe")
}
#[cfg(not(windows))]
pub(crate) fn java_exe(runtime: &Path) -> PathBuf {
    runtime.join("bin").join("java")
}

/// The Java that prints: a server's console talks to it through the pipes.
#[cfg(windows)]
pub(crate) fn console_of(java: &Path) -> PathBuf {
    java.with_file_name("java.exe")
}
#[cfg(not(windows))]
pub(crate) fn console_of(java: &Path) -> PathBuf {
    java.to_path_buf()
}

/// Where a Java may sit, when the player pointed at a folder.
#[cfg(windows)]
pub(crate) fn java_candidates(folder: &Path) -> Vec<PathBuf> {
    vec![folder.join("javaw.exe"), folder.join("bin").join("javaw.exe")]
}
#[cfg(not(windows))]
pub(crate) fn java_candidates(folder: &Path) -> Vec<PathBuf> {
    vec![folder.join("bin").join("java"), folder.join("java")]
}

/// A Java the player chose themselves: a file, or the folder around it.
#[cfg(windows)]
pub(crate) fn own_java(chosen: &Path) -> PathBuf {
    let quiet = chosen.with_file_name("javaw.exe");
    if chosen.is_file() && quiet.is_file() {
        quiet
    } else {
        chosen.into()
    }
}
#[cfg(not(windows))]
pub(crate) fn own_java(chosen: &Path) -> PathBuf {
    if chosen.is_file() {
        chosen.into()
    } else {
        chosen.join("bin").join("java")
    }
}

/// Keeps helper programs from flashing a window of their own, and puts each in a process
/// group of its own, so a stuck one can be ended without taking anyone else along.
#[cfg(windows)]
pub(crate) fn hide(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    let _ = command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
pub(crate) fn hide(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    let _ = command.process_group(0);
}

/// The version of this operating system as numbers, for Mojang's rules.
#[cfg(windows)]
pub(crate) fn os_version() -> Vec<u32> {
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    // GetVersionEx lies to programs without a manifest; this one doesn't.
    windows::core::link!("ntdll.dll" "system" fn RtlGetVersion(info: *mut OSVERSIONINFOW) -> i32);
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    if unsafe { RtlGetVersion(&mut v) } != 0 {
        return vec![10, 0, 19045];
    }
    vec![v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber]
}
#[cfg(not(windows))]
pub(crate) fn os_version() -> Vec<u32> {
    // The kernel's own version, e.g. 6.1.0-13-amd64. Only a Linux rule would ask, and none does.
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .and_then(|s| {
            let numbers: Vec<u32> = s.trim().split(['.', '-']).filter_map(|n| n.parse().ok()).collect();
            (!numbers.is_empty()).then_some(numbers)
        })
        .unwrap_or_else(|| vec![6, 1, 0])
}

/// Whether Mojang's rule for an architecture (`"x86"`, `"x86_64"`, `"arm64"`) names this PC.
#[cfg(windows)]
pub(crate) fn arch_ok(rule: &str) -> bool {
    // We are x86_64; Mojang's "x86" means 32-bit.
    rule == "x86_64" || rule == "x64"
}
#[cfg(not(windows))]
pub(crate) fn arch_ok(rule: &str) -> bool {
    match std::env::consts::ARCH {
        "x86_64" => rule == "x86_64" || rule == "x64",
        "aarch64" => rule == "aarch64" || rule == "arm64",
        "x86" => rule == "x86",
        _ => rule == std::env::consts::ARCH,
    }
}

/// Bytes of memory a process is holding, for the server's counter.
#[cfg(windows)]
pub(crate) fn process_memory_bytes(pid: u32) -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn K32GetProcessMemoryInfo(process: *mut std::ffi::c_void, counters: *mut ProcessMemoryCounters, cb: u32) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut c = std::mem::zeroed::<ProcessMemoryCounters>();
        c.cb = size_of::<ProcessMemoryCounters>() as u32;
        let ok = K32GetProcessMemoryInfo(h, &mut c, c.cb) != 0;
        CloseHandle(h);
        ok.then_some(c.working_set_size as u64)
    }
}
#[cfg(not(windows))]
pub(crate) fn process_memory_bytes(pid: u32) -> Option<u64> {
    // "VmRSS:  123456 kB": what the kernel holds for it right now.
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let kb: usize = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.trim().split_whitespace().next()?.parse().ok()?;
    Some((kb as u64) * 1024)
}

/// Milliseconds of processor time a process has used.
#[cfg(windows)]
pub(crate) fn process_cpu_ms(pid: u32) -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut std::ffi::c_void;
        fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
        fn GetProcessTimes(process: *mut std::ffi::c_void, create: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut cr, mut ex, mut ke, mut us) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        let ok = GetProcessTimes(h, &mut cr, &mut ex, &mut ke, &mut us) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let k = ((ke.high as u64) << 32) | ke.low as u64;
        let u = ((us.high as u64) << 32) | us.low as u64;
        Some((k + u) / 10_000)
    }
}
#[cfg(not(windows))]
pub(crate) fn process_cpu_ms(pid: u32) -> Option<u64> {
    // "pid (comm) state ... utime stime ...": ticks of the kernel's own clock. After the
    // name's bracket, the twelfth and thirteenth words are the two kinds of time.
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = stat.rsplit_once(')')?.1;
    let field = |one: usize| -> Option<u64> { after.split_whitespace().nth(one - 1)?.parse().ok() };
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
    Some((field(12)? + field(13)?) * 1000 / ticks)
}

/// Whether a window of the game itself is on the screen.
#[cfg(windows)]
pub(crate) fn game_window_visible(pid: u32) -> bool {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, RECT},
        UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible},
    };
    use windows::core::BOOL;
    struct Search {
        pid: u32,
        found: bool,
    }
    unsafe extern "system" fn check(window: HWND, data: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(data.0 as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, Some(&mut owner));
            let mut r = RECT::default();
            if owner == search.pid && IsWindowVisible(window).as_bool() && GetWindowRect(window, &mut r).is_ok() && r.right > r.left && r.bottom > r.top {
                search.found = true;
                return false.into();
            }
            true.into()
        }
    }
    let mut search = Search { pid, found: false };
    // Returns an error when the callback stops early, which is the success case.
    let _ = unsafe { EnumWindows(Some(check), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}
#[cfg(not(windows))]
pub(crate) fn game_window_visible(_pid: u32) -> bool {
    // There is no cheap way to ask another program about its windows here. The launch
    // watches the game's own output instead, and says "Playing" when it can't see one.
    false
}

/// Ends a whole process group at once, harshly: for a server that stopped answering.
#[cfg(not(windows))]
pub(crate) fn end_group(pid: u32) {
    // The group was made at spawn (`hide`), so its number is the process's own id.
    unsafe { libc::kill(-(pid as i32), libc::SIGKILL) };
}

/// Asks a process group politely to leave: SIGTERM gives the JVM its say, so it saves the world.
#[cfg(not(windows))]
pub(crate) fn stop_group(pid: u32) {
    unsafe { libc::kill(-(pid as i32), libc::SIGTERM) };
}

/// How much memory the PC has, in MB.
#[cfg(windows)]
pub(crate) fn total_memory_mb() -> u32 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return 0;
    }
    (m.ullTotalPhys >> 20) as u32
}
#[cfg(not(windows))]
pub(crate) fn total_memory_mb() -> u32 {
    // "MemTotal:  16384000 kB".
    std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|info| info.lines().find(|l| l.starts_with("MemTotal:"))?.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map_or(0, |kb| (kb >> 10) as u32)
}

/// Where Overgrove keeps instances, settings and everything else.
#[cfg(windows)]
pub(crate) fn data_root() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Overgrove")
}
#[cfg(not(windows))]
pub(crate) fn data_root() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share"));
    base.join("Overgrove")
}

/// Where other launchers keep their instances, and where the player's own folder is.
#[cfg(windows)]
pub(crate) fn profile_roots() -> (PathBuf, PathBuf) {
    let var = |name: &str| PathBuf::from(std::env::var_os(name).unwrap_or_default());
    (var("APPDATA"), var("USERPROFILE"))
}
#[cfg(not(windows))]
pub(crate) fn profile_roots() -> (PathBuf, PathBuf) {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    // On Linux the launchers live in the data folder and the game itself beside it.
    (data_root().parent().map(Path::to_path_buf).unwrap_or(home.join(".local/share")), home)
}

/// Moves a folder out of sight: to the recycle bin on Windows, to the trash if the desktop
/// knows one, otherwise to a folder beside Overgrove's own files. Nothing is ever deleted
/// for good here.
pub(crate) fn trash(path: &Path, spare: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        let _ = spare;
        use windows::{Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, SHFileOperationW, SHFILEOPSTRUCTW}, core::PCWSTR};
        let from: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0, 0]).collect();
        // WANTNUKEWARNING: if a drive has no recycle bin, Windows asks instead of deleting for good.
        let flags = FOF_ALLOWUNDO.0 | FOF_NOCONFIRMATION.0 | FOF_SILENT.0 | FOF_NOERRORUI.0 | FOF_WANTNUKEWARNING.0;
        let mut op = SHFILEOPSTRUCTW { wFunc: FO_DELETE, pFrom: PCWSTR(from.as_ptr()), fFlags: flags as u16, ..Default::default() };
        let code = unsafe { SHFileOperationW(&mut op) };
        if code != 0 || op.fAnyOperationsAborted.as_bool() || path.exists() {
            return Err("couldn't be moved to the recycle bin".into());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        use std::process::Stdio;
        // The desktop's own trash, when there is one, keeps the folder recoverable.
        let gio = Command::new("gio").arg("trash").arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if gio.is_ok_and(|s| s.success()) && !path.exists() {
            return Ok(());
        }
        // Otherwise it is set aside whole, next to Overgrove's own files.
        std::fs::create_dir_all(spare).map_err(|e| format!("couldn't make room for it: {e}"))?;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let aside = spare.join(format!("{}.{}", path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()), stamp));
        std::fs::rename(path, &aside).map_err(|e| format!("couldn't be set aside: {e}"))
    }
}

/// Opens something in whatever the desktop opens it with.
#[cfg(windows)]
pub(crate) fn open_with(what: &str) -> bool {
    use windows::{Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}, core::{HSTRING, w}};
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) }.0 as usize > 32
}
#[cfg(not(windows))]
pub(crate) fn open_with(what: &str) -> bool {
    use std::process::Stdio;
    Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

/// The Minecraft server behind `host`, if the domain's own records name one.
pub(crate) fn srv(host: &str) -> Option<(String, u16)> {
    #[cfg(windows)]
    {
        use windows::{Win32::NetworkManagement::Dns::{DNS_RECORDA, DNS_RECORDW, DNS_TYPE_SRV, DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD}, core::HSTRING};
        let name = HSTRING::from(format!("_minecraft._tcp.{host}"));
        let mut list: *mut DNS_RECORDA = std::ptr::null_mut();
        unsafe {
            let status = DnsQuery_W(&name, DNS_TYPE_SRV, DNS_QUERY_STANDARD, None, &mut list, None);
            if status.0 != 0 || list.is_null() {
                return None;
            }
            // DnsQuery_W returns wide records despite the binding's type.
            let mut record = list.cast::<DNS_RECORDW>();
            let mut found = None;
            while !record.is_null() {
                if (*record).wType == DNS_TYPE_SRV.0 {
                    let data = (*record).Data.SRV;
                    found = data.pNameTarget.to_string().ok().map(|t| (t, data.wPort));
                    break;
                }
                record = (*record).pNext;
            }
            DnsFree(Some(list.cast()), DnsFreeRecordList);
            found.filter(|(t, _)| !t.is_empty() && t != ".")
        }
    }
    #[cfg(not(windows))]
    {
        // A small DNS question of our own: the standard library knows names and addresses, not SRV.
        let resolver = std::fs::read_to_string("/etc/resolv.conf").ok()?.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            match words.next() {
                Some("nameserver") => words.next().map(String::from),
                _ => None,
            }
        })?;
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
        socket.connect((resolver.as_str(), 53)).ok()?;
        for attempt in 0u16..2 {
            let id = (std::process::id() as u16) ^ (attempt << 8) ^ (host.len() as u16) ^ (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u16));
            let Some(answer) = ask(&socket, id, host) else { continue };
            if answer.starts_with(&id.to_be_bytes()) {
                if let Some(found) = read_srv(&answer) {
                    return Some(found).filter(|(t, _)| !t.is_empty() && t != ".");
                }
            }
        }
        None
    }
}

/// One DNS question about SRV records, and the whole answer if one came back.
#[cfg(not(windows))]
fn ask(socket: &std::net::UdpSocket, id: u16, host: &str) -> Option<Vec<u8>> {
    let mut question = Vec::with_capacity(64);
    question.extend(id.to_be_bytes());
    // Recursion desired, one question.
    question.extend([0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    for label in format!("_minecraft._tcp.{host}").split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return None;
        }
        question.push(bytes.len() as u8);
        question.extend(bytes);
    }
    question.extend([0u8, 33, 0, 1]); // SRV, the internet class.
    socket.send(&question).ok()?;
    let mut answer = vec![0; 4096];
    let n = socket.recv(&mut answer).ok()?;
    answer.truncate(n);
    (answer.len() > 12).then_some(answer)
}

/// Reads the first SRV record of an answer. Names may point at other names, so the
/// reader follows those jumps too.
#[cfg(not(windows))]
fn read_srv(answer: &[u8]) -> Option<(String, u16)> {
    // Two bytes at a place, checked.
    let at = |p: usize| answer.get(p..p + 2).and_then(|b| <[u8; 2]>::try_from(b).ok()).map(u16::from_be_bytes);
    // A name from any place in the answer: labels up to 63 bytes, ending at 0 or a jump.
    let name = |start: usize| -> Option<String> {
        let (mut out, mut p, mut jumps) = (String::new(), start, 0);
        loop {
            match *answer.get(p)? {
                len if len & 0xc0 == 0xc0 => {
                    p = (at(p)? & 0x3fff) as usize;
                    jumps += 1;
                }
                0 => return Some(out),
                len => {
                    let part = answer.get(p + 1..p + 1 + len as usize)?;
                    out.push_str(&String::from_utf8_lossy(part));
                    out.push('.');
                    p += 1 + len as usize;
                }
            }
            if jumps > 20 {
                return None;
            }
            jumps += 1;
        }
    };
    // Skips over a name wherever it stands, including past its jump.
    let skip = |p: &mut usize| -> Option<()> {
        let mut jumps = 0;
        loop {
            match *answer.get(*p)? {
                len if len & 0xc0 == 0xc0 => {
                    *p += 2;
                    jumps += 1;
                    if jumps > 20 {
                        return None;
                    }
                    return Some(());
                }
                0 => {
                    *p += 1;
                    return Some(());
                }
                len => {
                    *p += 1 + len as usize;
                    jumps += 1;
                    if jumps > 100 {
                        return None;
                    }
                }
            }
        }
    };
    let answers = at(6)? as usize; // ANCOUNT
    let questions = at(10)? as usize; // QDCOUNT
    let mut p = 12;
    for _ in 0..questions {
        skip(&mut p)?;
        p += 4;
    }
    for _ in 0..answers {
        skip(&mut p)?;
        let kind = at(p)?;
        p += 8; // type, class and ttl.
        let len = at(p)? as usize;
        p += 2;
        let data = answer.get(p..p + len)?.to_vec();
        p += len;
        if kind != 33 || len < 7 {
            continue;
        }
        // SRV: priority, weight, port, then the server's name.
        let port = u16::from_be_bytes(<[u8; 2]>::try_from(&data[4..6]).ok()?);
        let (mut out, mut q, mut jumps) = (String::new(), 6usize, 0);
        loop {
            match *data.get(q)? {
                l if l & 0xc0 == 0xc0 => {
                    let jump = (u16::from_be_bytes(<[u8; 2]>::try_from(&data[q..q + 2]).ok()?) & 0x3fff) as usize;
                    out.push_str(&name(jump)?);
                    break;
                }
                0 => break,
                l => {
                    let part = data.get(q + 1..q + 1 + l as usize)?;
                    out.push_str(&String::from_utf8_lossy(part));
                    out.push('.');
                    q += 1 + l as usize;
                }
            }
            jumps += 1;
            if jumps > 30 {
                return None;
            }
        }
        while out.ends_with('.') {
            out.pop();
        }
        if !out.is_empty() {
            return Some((out, port));
        }
    }
    None
}
