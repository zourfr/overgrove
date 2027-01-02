//! Small requests to Modrinth and Mojang, and pictures from them.
use crate::tex::Image;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::OnceLock,
    time::Duration,
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

fn agent() -> &'static Agent {
    static A: OnceLock<Agent> = OnceLock::new();
    A.get_or_init(|| {
        Agent::config_builder()
            .user_agent(concat!("Overgrove/", env!("CARGO_PKG_VERSION")))
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(20)))
            .timeout_recv_body(Some(Duration::from_secs(600)))
            .build()
            .into()
    })
}
fn why(host: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => format!("{host} doesn't have that."),
        ureq::Error::StatusCode(429) => format!("{host} asks us to slow down. Try again in a minute."),
        ureq::Error::StatusCode(c) => format!("{host} answered with an error ({c}). Try again later."),
        _ => format!("Couldn't reach {host}. Check your internet connection."),
    }
}
fn host(url: &str) -> &'static str {
    if url.contains("modrinth.com") { "Modrinth" } else if url.contains("github") { "GitHub" } else { "Mojang" }
}
pub fn bytes(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut r = agent().get(url).call().map_err(|e| why(host(url), e))?;
    r.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| why(host(url), e))
}
pub fn json<T: DeserializeOwned>(url: &str) -> Result<T, String> {
    serde_json::from_slice(&bytes(url, 24 << 20)?).map_err(|_| format!("{} sent an answer Overgrove doesn't understand.", host(url)))
}
pub fn post<T: DeserializeOwned>(url: &str, body: &serde_json::Value) -> Result<T, String> {
    let mut r = agent().post(url).header("Content-Type", "application/json").send(body.to_string()).map_err(|e| why(host(url), e))?;
    let b = r.body_mut().with_config().limit(24 << 20).read_to_vec().map_err(|e| why(host(url), e))?;
    serde_json::from_slice(&b).map_err(|_| format!("{} sent an answer Overgrove doesn't understand.", host(url)))
}
pub fn post_form<T: DeserializeOwned>(url: &str, fields: &[(&str, &str)]) -> Result<T, String> {
    let body: String = fields.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))).collect::<Vec<_>>().join("&");
    let mut r = agent().post(url).header("Content-Type", "application/x-www-form-urlencoded").send(body).map_err(|e| why(host(url), e))?;
    let b = r.body_mut().with_config().limit(4 << 20).read_to_vec().map_err(|e| why(host(url), e))?;
    serde_json::from_slice(&b).map_err(|_| format!("{} sent an answer Overgrove doesn't understand.", host(url)))
}
/// Text for the part of a URL after the question mark.
pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// Straight to disk, checked, and only then given its real name. `tick` gets the bytes so far and may stop it.
pub fn download(url: &str, to: &Path, sha1: &str, tick: &dyn Fn(u64) -> bool) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("Couldn't save {}: {e}", to.display());
    if let Some(d) = to.parent() {
        fs::create_dir_all(d).map_err(disk)?;
    }
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    let done = (|| {
        let mut r = agent().get(url).call().map_err(|e| why(host(url), e))?;
        let (mut body, mut f, mut h) = (r.body_mut().as_reader(), fs::File::create(&part).map_err(disk)?, Sha1::new());
        let (mut buf, mut n) = (vec![0; 64 << 10], 0);
        loop {
            let k = body.read(&mut buf).map_err(|_| format!("The download from {} broke off. Try again.", host(url)))?;
            if k == 0 {
                break;
            }
            h.update(&buf[..k]);
            f.write_all(&buf[..k]).map_err(disk)?;
            n += k as u64;
            if !tick(n) {
                return Err(CANCELLED.to_string());
            }
        }
        if !sha1.is_empty() && hex(&h.finalize()) != sha1.to_lowercase() {
            return Err("The download arrived damaged. Try again.".into());
        }
        Ok(())
    })();
    match done {
        Ok(()) => fs::rename(&part, to).map_err(disk),
        Err(e) => {
            let _ = fs::remove_file(&part);
            Err(e)
        }
    }
}
pub const CANCELLED: &str = "Cancelled";
fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn sha1_of(p: &Path) -> Option<String> {
    let (mut f, mut h, mut buf) = (fs::File::open(p).ok()?, Sha1::new(), vec![0; 64 << 10]);
    loop {
        match f.read(&mut buf).ok()? {
            0 => return Some(hex(&h.finalize())),
            n => h.update(&buf[..n]),
        }
    }
}

/// Any picture Overgrove can read (PNG everywhere; JPEG, WebP and GIF wherever Windows' own imaging is), shrunk to fit so it costs little memory.
pub fn picture(data: &[u8], max: u32) -> Option<Image> {
    // One at a time: unpacked side by side, they leave memory in pieces that never goes back to Windows.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // A PNG says its size at the start, so a big one isn't unpacked twice.
    let side = |at: usize| data.get(at..at + 4).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if (1..=max).contains(&side(16)) && (1..=max).contains(&side(20)) && let Some(img) = crate::tex::decode(data) {
        return Some(img);
    }
    decode_rest(data, max)
}

/// The rest of the formats, with the reader each system has of its own.
#[cfg(windows)]
fn decode_rest(data: &[u8], max: u32) -> Option<Image> {
    use windows::Win32::{Graphics::Imaging::*, System::Com::*};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(data).ok()?;
        let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?.GetFrame(0).ok()?;
        let (mut orig_w, mut orig_h) = (0, 0);
        frame.GetSize(&mut orig_w, &mut orig_h).ok()?;
        if orig_w == 0 || orig_h == 0 || orig_w > 12000 || orig_h > 12000 {
            return None;
        }
        let k = (max as f32 / orig_w.max(orig_h) as f32).min(1.0);
        let (w, h) = (((orig_w as f32 * k) as u32).max(1), ((orig_h as f32 * k) as u32).max(1));
        let c = f.CreateFormatConverter().ok()?;
        if w != orig_w || h != orig_h {
            let z = f.CreateBitmapScaler().ok()?;
            z.Initialize(&frame, w, h, WICBitmapInterpolationModeFant).ok()?;
            c.Initialize(&z, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        } else {
            c.Initialize(&frame, &GUID_WICPixelFormat32bppRGBA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
        }
        let mut px = vec![0; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
        Some(Image { w, h, px })
    }
}

/// The rest of the formats, read by Overgrove's own decoders, and shrunk with the same care.
#[cfg(not(windows))]
fn decode_rest(data: &[u8], max: u32) -> Option<Image> {
    // The crate reads JPEG, WebP and GIF. A PNG it won't take comes back by our own hand,
    // because the pixels are the point, not the reader.
    let i = match image::load_from_memory(data) {
        Ok(i) => {
            let (orig_w, orig_h) = (i.width(), i.height());
            if orig_w == 0 || orig_h == 0 || orig_w > 12000 || orig_h > 12000 {
                return None;
            }
            let k = (max as f32 / orig_w.max(orig_h) as f32).min(1.0);
            let (w, h) = (((orig_w as f32 * k) as u32).max(1), ((orig_h as f32 * k) as u32).max(1));
            let i = if w != orig_w || h != orig_h { i.resize_exact(w, h, image::imageops::FilterType::Triangle) } else { i };
            let i = i.into_rgba8();
            let (w, h) = (i.width(), i.height());
            Image { w, h, px: i.into_raw() }
        }
        Err(_) => {
            let i = crate::tex::decode(data)?;
            shrink(&i, i.w, i.h, max)
        }
    };
    Some(i)
}

/// Makes a picture smaller by averaging the box of pixels each new one stands for.
fn shrink(i: &Image, orig_w: u32, orig_h: u32, max: u32) -> Image {
    let k = (max as f32 / orig_w.max(orig_h) as f32).min(1.0);
    let (w, h) = (((orig_w as f32 * k) as u32).max(1), ((orig_h as f32 * k) as u32).max(1));
    if w == orig_w && h == orig_h {
        return i.clone();
    }
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let y0 = (y as u64 * orig_h as u64 / h as u64) as u32;
        let y1 = ((((y + 1) as u64 * orig_h as u64 / h as u64) as u32).max(y0 + 1)).min(orig_h);
        for x in 0..w {
            let x0 = (x as u64 * orig_w as u64 / w as u64) as u32;
            let x1 = ((((x + 1) as u64 * orig_w as u64 / w as u64) as u32).max(x0 + 1)).min(orig_w);
            let (mut r, mut g, mut b, mut a, mut n) = (0u32, 0u32, 0u32, 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let k = ((yy * orig_w + xx) * 4) as usize;
                    r += i.px[k] as u32;
                    g += i.px[k + 1] as u32;
                    b += i.px[k + 2] as u32;
                    a += i.px[k + 3] as u32;
                    n += 1;
                }
            }
            let k = ((y * w + x) * 4) as usize;
            px[k] = (r / n) as u8;
            px[k + 1] = (g / n) as u8;
            px[k + 2] = (b / n) as u8;
            px[k + 3] = (a / n) as u8;
        }
    }
    Image { w, h, px }
}

/// The skin a player wears now, by name: Mojang's own public service.
pub fn skin_of(player: &str) -> Result<(String, Vec<u8>), String> {
    #[derive(serde::Deserialize)]
    struct Id {
        id: String,
        name: String,
    }
    #[derive(serde::Deserialize)]
    struct Profile {
        properties: Vec<Property>,
    }
    #[derive(serde::Deserialize)]
    struct Property {
        name: String,
        value: String,
    }
    if player.is_empty() || player.len() > 25 || !player.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Player names have only letters, numbers and underscores.".into());
    }
    let id: Id = json(&format!("https://api.mojang.com/users/profiles/minecraft/{player}")).map_err(|e| if e.contains("doesn't have") { format!("No player is called {player}.") } else { e })?;
    let p: Profile = json(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{}", escape(&id.id)))?;
    let v = p.properties.into_iter().find(|p| p.name == "textures").map(|p| base64(&p.value)).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_slice(&v).unwrap_or_default();
    let url = v["textures"]["SKIN"]["url"].as_str().ok_or(format!("{} wears one of the default skins.", id.name))?;
    let file = url.rsplit('/').next().filter(|f| f.chars().all(|c| c.is_ascii_hexdigit())).ok_or("Mojang sent an odd skin address.")?;
    Ok((id.name, bytes(&format!("https://textures.minecraft.net/texture/{file}"), 1 << 20)?))
}
pub(crate) fn base64(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_preserves_rgba_channels() {
        let red = Image {
            w: 4,
            h: 4,
            px: [255, 0, 0, 255].repeat(16),
        };
        let bytes = crate::tex::encode(&red);
        for img in [picture(&bytes, 16).unwrap(), picture(&bytes, 2).unwrap()] {
            assert!(img.px[0] > 240, "expected red channel > 240, got {:?}", &img.px[..4]);
            assert!(img.px[1] < 15, "expected green channel < 15, got {:?}", &img.px[..4]);
            assert!(img.px[2] < 15, "expected blue channel < 15, got {:?}", &img.px[..4]);
            assert_eq!(img.px[3], 255);
        }
    }
}
