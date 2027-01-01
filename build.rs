//! Compiles the shaders and the Windows resources (icon, manifest) ahead of time, so nothing is compiled on the player's PC.
use std::env;
#[cfg(windows)]
use std::{fs, path::Path};
#[cfg(windows)]
use windows::{Win32::Graphics::Direct3D::Fxc::*, core::PCSTR};

fn main() {
    // The shaders and resources are Windows'. The interface itself is, for now: where
    // Windows doesn't run the program, none of this is wanted and none of it compiles.
    // The build script runs on the machine that compiles it, so the Windows work sits
    // behind cfg(windows) below: compiling it somewhere else would never find these
    // crates, and no early return is needed to keep it off other systems.
    println!("cargo:rerun-if-changed=src/shaders/scene.hlsl");
    println!("cargo:rerun-if-changed=assets/overgrove.ico");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    build(&env::var("OUT_DIR").unwrap());
}

/// Everything that wants the Windows crates: the shaders into bytecode and the .res file.
#[cfg(windows)]
fn build(out: &str) {
    let src = fs::read("src/shaders/scene.hlsl").unwrap();
    for entry in ["vsMain", "vsShadow", "psShadow", "psBlock", "psSkin", "psWater", "psPortal", "psCloud", "psCard", "vsSky", "psSky"] {
        let (e, t) = (format!("{entry}\0"), if entry.starts_with("vs") { "vs_5_0\0" } else { "ps_5_0\0" });
        unsafe {
            let (mut code, mut err) = (None, None);
            let r = D3DCompile(src.as_ptr() as _, src.len(), None, None, None, PCSTR(e.as_ptr()), PCSTR(t.as_ptr()), D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut err));
            if r.is_err() {
                let e = err.unwrap();
                panic!("{entry}: {}", String::from_utf8_lossy(std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize())));
            }
            let c = code.unwrap();
            fs::write(Path::new(&out).join(format!("{entry}.cso")), std::slice::from_raw_parts(c.GetBufferPointer() as *const u8, c.GetBufferSize())).unwrap();
        }
    }
    let res = Path::new(&out).join("overgrove.res");
    fs::write(&res, resources(&fs::read("assets/overgrove.ico").unwrap())).unwrap();
    println!("cargo:rustc-link-arg-bins={}", res.display());
    println!("cargo:warning=shaders and resources written to {out}");
    // The libraries named in the exe come from System32 only.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}

/// A .res file, written by hand: every icon size, their group, and the manifest.
#[cfg(windows)]
fn resources(ico: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut entry = |kind: u16, name: u16, data: &[u8]| {
        for v in [data.len() as u32, 32] {
            out.extend(v.to_le_bytes());
        }
        for v in [0xffff, kind, 0xffff, name] {
            out.extend(v.to_le_bytes());
        }
        out.extend([0u8; 4]);
        out.extend(0x1030u16.to_le_bytes());
        out.extend(1033u16.to_le_bytes());
        out.extend([0u8; 8]);
        out.extend(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    };
    entry(0, 0, &[]);
    let n = ico[4] as usize;
    let mut group = ico[..6].to_vec();
    for i in 0..n {
        let d = &ico[6 + i * 16..22 + i * 16];
        let int = |k: usize| u32::from_le_bytes(d[k..k + 4].try_into().unwrap()) as usize;
        entry(3, i as u16 + 1, &ico[int(12)..int(12) + int(8)]);
        group.extend(&d[..12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    entry(14, 1, &group);
    entry(16, 1, &version());
    entry(24, 1, br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo><application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness><longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware></windowsSettings></application></assembly>"#);
    out
}

/// What Task Manager and the file's Properties show.
#[cfg(windows)]
fn version() -> Vec<u8> {
    let v = env::var("CARGO_PKG_VERSION").unwrap();
    let mut n = v.split(['.', '-']).map(|n| n.parse::<u16>().unwrap_or(0)).chain([0; 4]);
    let n: [u16; 4] = std::array::from_fn(|_| n.next().unwrap());
    let mut fixed = Vec::new();
    let (hi, lo) = ((n[0] as u32) << 16 | n[1] as u32, (n[2] as u32) << 16 | n[3] as u32);
    for x in [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0u32] {
        fixed.extend(x.to_le_bytes());
    }
    let words: Vec<Vec<u8>> = [("CompanyName", "Overgrove"), ("FileDescription", "Overgrove"), ("FileVersion", &v), ("InternalName", "Overgrove"), ("LegalCopyright", "GPL-3.0. Not an official Minecraft product."), ("OriginalFilename", "Overgrove.exe"), ("ProductName", "Overgrove"), ("ProductVersion", &v)]
        .iter()
        .map(|(k, v)| {
            let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            block(k, 1, (v.len() / 2) as u16, &v, &[])
        })
        .collect();
    let table = block("040904b0", 1, 0, &[], &words);
    let translation = block("Translation", 0, 4, &[0x09, 0x04, 0xb0, 0x04], &[]);
    block("VS_VERSION_INFO", 0, 52, &fixed, &[block("StringFileInfo", 1, 0, &[], &[table]), block("VarFileInfo", 1, 0, &[], &[translation])])
}
/// One piece of a version resource: sizes, name, value and pieces inside, each starting on a multiple of four.
#[cfg(windows)]
fn block(name: &str, text: u16, len: u16, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0, 0];
    b.extend(len.to_le_bytes());
    b.extend(text.to_le_bytes());
    b.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    for part in std::iter::once(value).chain(inside.iter().map(|v| &v[..])) {
        b.resize(b.len().next_multiple_of(4), 0);
        b.extend(part);
    }
    let n = (b.len() as u16).to_le_bytes();
    (b[0], b[1]) = (n[0], n[1]);
    b
}
