//! New versions of Overgrove, from its GitHub releases.
use crate::{config::{REPOSITORY, VERSION}, net};
use overgrove_core::amount;
use serde::Deserialize;
use std::{fs, path::{Path, PathBuf}, process::Command};

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// "sha256:…", which GitHub works out itself.
    digest: Option<String>,
    browser_download_url: String,
}
#[derive(Clone)]
pub struct Newer {
    pub version: String,
    url: String,
    size: u64,
    sha256: String,
}
fn parts(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let out = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(out)
}
pub fn look() -> Result<Option<Newer>, String> {
    if REPOSITORY.is_empty() {
        return Ok(None);
    }
    let r: Release = net::json(&format!("https://api.github.com/repos/{REPOSITORY}/releases/latest"))?;
    Ok(pick(r))
}
/// What the update is called on this system's release page.
#[cfg(windows)]
const ASSET: &str = "Overgrove.exe";
#[cfg(not(windows))]
const ASSET: &str = "Overgrove-x86_64.AppImage";

fn pick(r: Release) -> Option<Newer> {
    if parts(&r.tag_name)? <= parts(VERSION)? {
        return None;
    }
    let a = r.assets.into_iter().find(|a| a.name.eq_ignore_ascii_case(ASSET))?;
    // Without a checksum, or from anywhere else, it is not installed.
    let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
    (sha256.len() == 64 && a.browser_download_url.starts_with(&format!("https://github.com/{REPOSITORY}/releases/download/"))).then_some(Newer { version: r.tag_name.trim_start_matches('v').into(), url: a.browser_download_url, size: a.size, sha256 })
}
pub fn fetch(n: &Newer, dir: &Path, tick: &(dyn Fn(&str, f32) -> bool + Sync)) -> Result<PathBuf, String> {
    let kind = if cfg!(windows) { "exe" } else { "AppImage" };
    let to = dir.join(format!("Overgrove {}.{kind}", n.version));
    net::download(&n.url, &to, "", &|b| tick(&format!("Downloading{}", amount(b, n.size)), b as f32 / n.size.max(1) as f32))?;
    tick("Checking the download", 1.0);
    let b = fs::read(&to).map_err(|e| format!("The update could not be read: {e}"))?;
    let whole = if cfg!(windows) { b.starts_with(b"MZ") } else { b.starts_with(b"\x7fELF") };
    if sha256(&b).as_deref() != Some(&n.sha256) || !whole {
        let _ = fs::remove_file(&to);
        return Err("The update didn't match its checksum, so it was thrown away. Try again later.".into());
    }
    Ok(to)
}
/// Windows lets a running program be renamed but not replaced. An older version may still be running under the first name.
pub fn step_aside(exe: &Path) -> std::io::Result<PathBuf> {
    let old = (0..20).map(|n| exe.with_extension(format!("old{n}"))).find(|o| !o.exists() || fs::remove_file(o).is_ok());
    let old = old.unwrap_or_else(|| exe.with_extension("old"));
    fs::rename(exe, &old).map(|()| old)
}
/// Steps aside, puts the new one in place and starts it.
pub fn swap(new: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = step_aside(&me).map_err(|e| format!("The running program couldn't step aside: {e}"))?;
    if let Err(e) = fs::copy(new, &me) {
        let _ = fs::rename(&old, &me);
        return Err(format!("The update could not be put in place: {e}"));
    }
    let _ = fs::remove_file(new);
    Command::new(&me).arg("--again").spawn().map(|_| ()).map_err(|e| format!("Updated, but it could not start again by itself: {e}"))
}
/// The versions before this one, left by updates. One that still runs stays until next time.
pub fn tidy(exe: &Path) {
    for end in ["old".into(), "part".into()].into_iter().chain((0..20).map(|n| format!("old{n}"))) {
        let _ = fs::remove_file(exe.with_extension(end));
    }
}
pub fn sha256(data: &[u8]) -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
        let mut out = [0u8; 32];
        unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_ok().then(|| out.iter().map(|b| format!("{b:02x}")).collect())
    }
    // The same answer, worked out by hand where the system's hash isn't on offer.
    #[cfg(not(windows))]
    Some(sha::of(data))
}

/// SHA-256, on its own two feet: the update's checksum, without another crate to carry.
#[cfg(not(windows))]
mod sha {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    pub fn of(data: &[u8]) -> String {
        let mut h = [0x6a09e667u32, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
        let mut whole = data.to_vec();
        let bits = (data.len() as u64) * 8;
        whole.push(0x80);
        while whole.len() % 64 != 56 {
            whole.push(0);
        }
        whole.extend(bits.to_be_bytes());
        for block in whole.chunks_exact(64) {
            let mut w = [0u32; 64];
            for (i, word) in block.chunks_exact(4).enumerate() {
                w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
            }
            let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) = (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ (!e & g);
                let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let t2 = s0.wrapping_add(maj);
                hh = g;
                g = f;
                f = e;
                e = d.wrapping_add(t1);
                d = c;
                c = b;
                b = a;
                a = t1.wrapping_add(t2);
            }
            for (v, n) in [(a, 0), (b, 1), (c, 2), (d, 3), (e, 4), (f, 5), (g, 6), (hh, 7)] {
                h[n] = h[n].wrapping_add(v);
            }
        }
        h.iter().map(|v| format!("{v:08x}")).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// An open file can't be deleted, just like a program that runs.
    #[test]
    #[cfg(windows)]
    fn steps_aside_twice_while_the_first_still_runs() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("overgrove-aside-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Overgrove.exe");
        fs::write(&exe, "1").unwrap();
        let first = step_aside(&exe).unwrap();
        let running = fs::OpenOptions::new().read(true).share_mode(1).open(&first).unwrap();
        fs::write(&exe, "2").unwrap();
        let second = step_aside(&exe).unwrap();
        assert!(first != second && fs::read(&second).unwrap() == b"2");
        drop(running);
        tidy(&exe);
        assert!(!first.exists() && !second.exists());
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn versions_and_checksums() {
        assert!(parts("v1.10.0") > parts("1.9.3") && parts("1.2").is_none() && parts("1.2.3-beta").is_none());
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
