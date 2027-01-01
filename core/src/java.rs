//! Java runtime detection and Adoptium JDK installation.
use crate::net::{self, CANCELLED, Job};
use std::{
    collections::HashSet,
    fs,
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed},
};
#[cfg(windows)]
use zip::ZipArchive;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JavaRuntime {
    pub path: PathBuf,
    pub version: String,
    pub vendor: String,
    pub label: String,
}

fn read_release(home: &Path) -> (String, String) {
    let Ok(text) = fs::read_to_string(home.join("release")) else {
        return (String::new(), String::new());
    };
    let mut ver = String::new();
    let mut vendor = String::new();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let val = v.trim().trim_matches('"');
        match k.trim() {
            "JAVA_VERSION" => ver = val.to_string(),
            "IMPLEMENTOR" => vendor = val.to_string(),
            _ => {}
        }
    }
    (ver, vendor)
}

fn push_java(dir: &Path, seen: &mut HashSet<String>, out: &mut Vec<JavaRuntime>) {
    #[cfg(windows)]
    let names = ["bin\\javaw.exe", "bin\\java.exe", "javaw.exe", "java.exe"];
    #[cfg(not(windows))]
    let names = ["bin/java", "java"];
    let exe = names
        .into_iter()
        .map(|rel| dir.join(rel))
        .find(|p| p.is_file());
    let Some(exe) = exe else { return };
    let key = exe.to_string_lossy().to_ascii_lowercase();
    if !seen.insert(key) {
        return;
    }
    let home = exe.parent().and_then(|p| if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) { p.parent() } else { Some(p) }).unwrap_or(dir);
    let (version, vendor) = read_release(home);
    let name = home.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let label = match (version.is_empty(), vendor.is_empty()) {
        (false, false) => format!("Java {version} ({vendor})"),
        (false, true) => format!("Java {version}"),
        (true, _) if !name.is_empty() => format!("Java ({name})"),
        _ => exe.to_string_lossy().into_owned(),
    };
    out.push(JavaRuntime { path: exe, version, vendor, label });
}

fn scan_dir(dir: &Path, depth: u8, seen: &mut HashSet<String>, out: &mut Vec<JavaRuntime>) {
    if !dir.is_dir() {
        return;
    }
    push_java(dir, seen, out);
    if depth == 0 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                scan_dir(&e.path(), depth - 1, seen, out);
            }
        }
    }
}

fn ver_key(v: &str) -> (u32, u32, u32) {
    let mut parts = v.split(['.', '_', '+']).filter_map(|p| p.parse::<u32>().ok());
    let a = parts.next().unwrap_or(0);
    let b = parts.next().unwrap_or(0);
    let c = parts.next().unwrap_or(0);
    if a == 1 { (b, c, 0) } else { (a, b, c) }
}

/// Scans Overgrove's runtimes folder, the standard JDK locations, `JAVA_HOME`, and `PATH`.
pub fn detect_javas(root: &Path) -> Vec<JavaRuntime> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    scan_dir(&root.join("runtimes"), 3, &mut seen, &mut out);
    #[cfg(windows)]
    for base in [
        r"C:\Program Files\Eclipse Adoptium",
        r"C:\Program Files\Java",
        r"C:\Program Files\Microsoft",
        r"C:\Program Files\Zulu",
        r"C:\Program Files\BellSoft",
        r"C:\Program Files\Amazon Corretto",
    ] {
        scan_dir(Path::new(base), 2, &mut seen, &mut out);
    }
    #[cfg(not(windows))]
    for base in ["/usr/lib/jvm", "/usr/java", "/opt/java", "/opt/jdk"] {
        scan_dir(Path::new(base), 2, &mut seen, &mut out);
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        scan_dir(&home.join(".jdks"), 1, &mut seen, &mut out);
        scan_dir(&home.join(".sdkman/candidates/java"), 1, &mut seen, &mut out);
    }
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        scan_dir(Path::new(&home), 0, &mut seen, &mut out);
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            push_java(&dir, &mut seen, &mut out);
        }
    }
    out.sort_by(|a, b| ver_key(&b.version).cmp(&ver_key(&a.version)).then_with(|| a.label.cmp(&b.label)));
    out
}

/// Downloads and extracts an Eclipse Adoptium JDK (8, 17, or 21) into `root/runtimes/adoptium-<major>`.
pub fn install_adoptium(root: &Path, major: u32, progress: &dyn Fn(&str, f32) -> bool) -> Result<PathBuf, String> {
    let runtimes = root.join("runtimes");
    fs::create_dir_all(&runtimes).map_err(|e| format!("Couldn't create runtimes folder: {e}"))?;
    #[cfg(windows)]
    let listing = net::text(&format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture=x64&image_type=jdk&os=windows&vendor=eclipse"))?;
    #[cfg(not(windows))]
    let listing = net::text(&format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture=x64&image_type=jdk&os=linux&vendor=eclipse"))?;
    let list: serde_json::Value = serde_json::from_str(&listing).unwrap_or_default();
    let package = &list[0]["binary"]["package"];
    let (Some(url), Some(sha256)) = (package["link"].as_str().filter(|u| u.starts_with("https://github.com/adoptium/")), package["checksum"].as_str()) else {
        return Err(format!("Adoptium has no Java {major} with a checksum right now. Try again later."));
    };
    let url = url.to_string();
    let size = package["size"].as_u64().unwrap_or(0);
    // Named by checksum, so half a download of an older release is never gone on with.
    let ext = if cfg!(windows) { "zip" } else { "tar.gz" };
    let zip_path = runtimes.join(format!("adoptium-{major}-{}.{}", sha256.chars().filter(char::is_ascii_hexdigit).take(12).collect::<String>(), ext));
    let cancel = AtomicBool::new(false);
    if !progress(&format!("Downloading Java {major} from Adoptium"), 0.05) {
        return Err(CANCELLED.into());
    }
    let job = Job { url, path: zip_path.clone(), sha1: None, size };
    let got = AtomicI64::new(0);
    net::download(&job, &cancel, &|add| {
        let all = (got.fetch_add(add, Relaxed) + add).max(0) as u64;
        let at = 0.05 + 0.65 * (all as f32 / size.max(1) as f32).min(1.0);
        if !progress(&format!("Downloading Java {major}{}", net::amount(all, size)), at) {
            cancel.store(true, Relaxed);
        }
    })?;
    if cancel.load(Relaxed) {
        let _ = fs::remove_file(&zip_path);
        return Err(CANCELLED.into());
    }
    if !net::sha256_of(&zip_path).is_some_and(|h| h.eq_ignore_ascii_case(sha256)) {
        let _ = fs::remove_file(&zip_path);
        return Err("Java didn't match its checksum, so it was thrown away. Try again later.".into());
    }
    let dest = runtimes.join(format!("adoptium-{major}"));
    let _ = fs::remove_dir_all(&dest);
    let extract = extract_jdk(&zip_path, &dest, major, progress);
    let _ = fs::remove_file(&zip_path);
    if extract.is_err() {
        let _ = fs::remove_dir_all(&dest);
    }
    extract
}

/// Unpacks the JDK's zip, watching for the quiet Java inside.
#[cfg(windows)]
fn extract_jdk(archive: &Path, dest: &Path, major: u32, progress: &dyn Fn(&str, f32) -> bool) -> Result<PathBuf, String> {
    let found = (|| -> Result<PathBuf, String> {
        let f = fs::File::open(archive).map_err(|e| format!("Couldn't open downloaded JDK zip: {e}"))?;
        let mut z = ZipArchive::new(io::BufReader::new(f)).map_err(|e| format!("Downloaded JDK archive is invalid: {e}"))?;
        let total = z.len().max(1);
        let mut javaw = None;
        for idx in 0..z.len() {
            if idx % 20 == 0 && !progress(&format!("Extracting Java {major}"), 0.7 + 0.3 * (idx as f32 / total as f32)) {
                return Err(CANCELLED.into());
            }
            let mut entry = z.by_index(idx).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
            let Some(rel) = entry.enclosed_name() else { continue };
            let mut comps = rel.components();
            let _ = comps.next(); // strip top-level jdk-... folder
            let trimmed: PathBuf = comps.collect();
            if trimmed.as_os_str().is_empty() {
                continue;
            }
            let out_path = dest.join(&trimmed);
            if entry.is_dir() {
                fs::create_dir_all(&out_path).map_err(|e| format!("Failed creating {}: {e}", out_path.display()))?;
                continue;
            }
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
            }
            let mut out = fs::File::create(&out_path).map_err(|e| format!("Failed writing {}: {e}", out_path.display()))?;
            io::copy(&mut entry, &mut out).map_err(|e| format!("Failed extracting {}: {e}", out_path.display()))?;
            if trimmed.ends_with(Path::new("bin").join("javaw.exe")) {
                javaw = Some(out_path);
            }
        }
        javaw.ok_or_else(|| "Extracted JDK did not contain bin\\javaw.exe.".into())
    })();
    found
}

/// Unpacks the JDK's tar archive, watching for the Java inside and keeping its permission to run.
#[cfg(not(windows))]
fn extract_jdk(archive: &Path, dest: &Path, major: u32, progress: &dyn Fn(&str, f32) -> bool) -> Result<PathBuf, String> {
    use flate2::read::GzDecoder;
    use std::io::{Read, Seek, Write};
    use std::os::unix::fs::OpenOptionsExt;

    // Reads a piece of the archive through, whatever it is meant for.
    fn pour(gz: &mut GzDecoder<&mut io::BufReader<fs::File>>, mut left: u64, mut into: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        let mut buffer = [0u8; 16 * 1024];
        while left > 0 {
            let chunk = left.min(buffer.len() as u64) as usize;
            gz.read_exact(&mut buffer[..chunk])?;
            into(&buffer[..chunk])?;
            left -= chunk as u64;
        }
        Ok(())
    }
    // Skips a piece, rounded up to whole blocks.
    fn skip(gz: &mut GzDecoder<&mut io::BufReader<fs::File>>, mut left: u64) -> io::Result<()> {
        let mut buffer = [0u8; 16 * 1024];
        while left > 0 {
            let chunk = left.min(buffer.len() as u64) as usize;
            gz.read_exact(&mut buffer[..chunk])?;
            left -= chunk as u64;
        }
        Ok(())
    }
    // Tar pads every piece to a whole block: whatever wasn't the piece itself must go by.
    fn padding(gz: &mut GzDecoder<&mut io::BufReader<fs::File>>, size: u64) -> io::Result<()> {
        skip(gz, size.div_ceil(512) * 512 - size)
    }
    fn octal(field: &[u8]) -> Option<u64> {
        let digits = std::str::from_utf8(field).ok()?.split('\0').next()?.trim();
        (digits.is_empty() || digits.bytes().all(|b| b.is_ascii_digit())).then(|| u64::from_str_radix(digits, 8).ok()).flatten()
    }
    // Names inside are relative; ".." is never allowed to travel anywhere.
    fn safe(name: &str) -> Option<String> {
        if name.starts_with('/') || name.split('/').any(|p| p == "..") {
            return None;
        }
        Some(name.to_string())
    }
    // Every file sits in a folder of its own (jdk-21...), which the install doesn't keep.
    fn trimmed(rel: &str) -> PathBuf {
        PathBuf::from(rel.split_once('/').map(|(_, rest)| rest).unwrap_or(rel))
    }

    let whole = fs::metadata(archive).map(|m| m.len()).unwrap_or(1).max(1);
    let file = fs::File::open(archive).map_err(|e| format!("Couldn't open downloaded JDK archive: {e}"))?;
    let mut packed = io::BufReader::new(file);
    let mut gz = GzDecoder::new(&mut packed);
    // A read of its own for the progress bar, so the archive's reader is never borrowed twice.
    let mut meter = fs::File::open(archive).ok();
    let mut header = [0u8; 512];
    let mut held_name: Option<String> = None;
    let mut seen_java = None;

    loop {
        if gz.read_exact(&mut header).is_err() {
            break;
        }
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let read = meter.as_mut().and_then(|m| m.stream_position().ok()).unwrap_or(0);
        if !progress(&format!("Extracting Java {major}"), 0.7 + 0.3 * (read as f32 / whole as f32).min(1.0)) {
            return Err(CANCELLED.into());
        }
        let short = String::from_utf8_lossy(&header[..100]).split('\0').next().unwrap_or_default().to_string();
        let ustar = header[257..263] == *b"ustar\0";
        let prefix = String::from_utf8_lossy(&header[345..500]).split('\0').next().unwrap_or_default().to_string();
        let mut name = held_name.take().unwrap_or(short);
        if ustar && !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
        while name.ends_with('/') {
            name.pop();
        }
        let size = octal(&header[124..136]).unwrap_or(0);
        let kind = header[156];
        let blocks = size.div_ceil(512);

        match kind {
            b'L' => {
                // A GNU long name: the piece itself is the name of what comes next.
                let mut bytes = vec![0; size as usize];
                gz.read_exact(&mut bytes).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                padding(&mut gz, size).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                held_name = Some(String::from_utf8_lossy(&bytes).split('\0').next().unwrap_or_default().to_string());
            }
            b'x' | b'g' => {
                // A pax record. Only an override of the next name matters here.
                let mut bytes = vec![0; size as usize];
                gz.read_exact(&mut bytes).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                padding(&mut gz, size).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                let text = String::from_utf8_lossy(&bytes);
                for line in text.lines() {
                    if let Some((_, path)) = line.split_once(" path=") {
                        held_name = Some(path.to_string());
                    }
                }
            }
            b'2' => {
                // A symlink, pointing at a sibling inside the same folder.
                if let Some(rel) = safe(&name) {
                    let to = dest.join(trimmed(&rel));
                    if let Some(parent) = to.parent() {
                        fs::create_dir_all(parent).map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
                    }
                    let target = String::from_utf8_lossy(&header[157..257]).split('\0').next().unwrap_or_default().to_string();
                    let _ = fs::remove_file(&to);
                    std::os::unix::fs::symlink(&target, &to).map_err(|e| format!("Failed creating {}: {e}", to.display()))?;
                }
                skip(&mut gz, blocks * 512).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
            }
            b'5' => {
                if let Some(rel) = safe(&name) {
                    let to = dest.join(trimmed(&rel));
                    if !trimmed(&rel).as_os_str().is_empty() {
                        fs::create_dir_all(&to).map_err(|e| format!("Failed creating {}: {e}", to.display()))?;
                    }
                }
                skip(&mut gz, blocks * 512).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
            }
            b'0' | b'\0' => {
                let Some(rel) = safe(&name) else { return Err("The JDK archive holds a file outside its folder, so nothing was installed.".into()) };
                let out_path = dest.join(trimmed(&rel));
                if trimmed(&rel).as_os_str().is_empty() {
                    skip(&mut gz, blocks * 512).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                    continue;
                }
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
                }
                let mode = octal(&header[100..108]).unwrap_or(0o644);
                let run = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
                let mut out = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(run).open(&out_path).map_err(|e| format!("Failed writing {}: {e}", out_path.display()))?;
                pour(&mut gz, size, |chunk| out.write_all(chunk)).map_err(|e| format!("Failed extracting {}: {e}", out_path.display()))?;
                out.sync_all().ok();
                padding(&mut gz, size).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
                if trimmed(&rel).ends_with(Path::new("bin").join("java")) {
                    seen_java = Some(out_path);
                }
            }
            _ => {
                // Hard links, devices and the rest: none belong in a JDK's folder.
                skip(&mut gz, blocks * 512).map_err(|e| format!("Failed reading JDK archive: {e}"))?;
            }
        }
    }
    seen_java.ok_or_else(|| "Extracted JDK did not contain bin/java.".into())
}
