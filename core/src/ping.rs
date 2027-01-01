//! Minecraft's server list ping.

use crate::sys;
use std::{
    io::{Read, Write},
    net::{IpAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Ping {
    Checking,
    Online {
        players: u32,
        max: u32,
        latency_ms: u32,
        version: String,
        motd: String,
        favicon: Option<String>,
    },
    Offline,
}

/// "host", "host:port", "[v6]:port" or a bare v6 address. The port is None when not written.
pub(crate) fn parse_address(address: &str) -> Option<(&str, Option<u16>)> {
    let a = address.trim();
    let (host, port) = if let Some(v6) = a.strip_prefix('[') {
        let (host, rest) = v6.split_once(']')?;
        (host, if rest.is_empty() { None } else { Some(rest.strip_prefix(':')?) })
    } else {
        match a.split_once(':') {
            Some((host, port)) if !port.contains(':') => (host, Some(port)),
            _ => (a, None),
        }
    };
    let port = match port {
        Some(p) => Some(p.parse().ok().filter(|&p| p != 0)?),
        None => None,
    };
    (!host.is_empty() && !host.contains(char::is_whitespace)).then_some((host, port))
}

fn srv(host: &str) -> Option<(String, u16)> {
    sys::srv(host)
}

fn varint(out: &mut Vec<u8>, mut v: u32) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn read_varint(r: &mut impl Read) -> Option<u32> {
    let mut v = 0;
    for i in 0..5 {
        let mut b = [0];
        r.read_exact(&mut b).ok()?;
        v |= u32::from(b[0] & 0x7f) << (7 * i);
        if b[0] < 0x80 {
            return Some(v);
        }
    }
    None
}

fn strip_formatting(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            let _ = chars.next();
        } else if c == '\n' || c == '\r' {
            if !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_motd(v: &serde_json::Value) -> String {
    fn collect(v: &serde_json::Value, out: &mut String) {
        match v {
            serde_json::Value::String(s) => out.push_str(s),
            serde_json::Value::Array(arr) => {
                for item in arr {
                    collect(item, out);
                }
            }
            serde_json::Value::Object(map) => {
                if let Some(t) = map.get("text").and_then(|t| t.as_str()) {
                    out.push_str(t);
                }
                if let Some(extra) = map.get("extra") {
                    collect(extra, out);
                }
            }
            _ => {}
        }
    }
    let mut raw = String::new();
    collect(v, &mut raw);
    strip_formatting(&raw)
}

fn query(address: &str) -> Option<Ping> {
    let start = Instant::now();
    let deadline = start + Duration::from_secs(4);
    let left = || deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero());
    let (host, port) = parse_address(address)?;
    let (target, port) = match port {
        Some(p) => (host.to_string(), p),
        None if host.parse::<IpAddr>().is_err() => srv(host).unwrap_or((host.to_string(), 25565)),
        None => (host.to_string(), 25565),
    };
    let mut stream = (target.as_str(), port)
        .to_socket_addrs()
        .ok()?
        .find_map(|a| TcpStream::connect_timeout(&a, left()?).ok())?;
    stream.set_write_timeout(left()).ok()?;

    // Handshake: id 0, protocol -1, host, port, next state 1. Then an empty status request.
    let mut hello = vec![0];
    varint(&mut hello, u32::MAX);
    varint(&mut hello, host.len() as u32);
    hello.extend_from_slice(host.as_bytes());
    hello.extend_from_slice(&port.to_be_bytes());
    hello.push(1);
    let mut packet = Vec::new();
    varint(&mut packet, hello.len() as u32);
    packet.extend(hello);
    packet.extend([1, 0]);
    stream.write_all(&packet).ok()?;

    let mut timed = Timed { stream: &mut stream, deadline };
    let _length = read_varint(&mut timed)?;
    if read_varint(&mut timed)? != 0 {
        return None;
    }
    let len = read_varint(&mut timed)?;
    if len > 1 << 20 {
        return None;
    }
    let mut json = vec![0; len as usize];
    timed.read_exact(&mut json).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&json).ok()?;
    let latency_ms = start.elapsed().as_millis().min(u32::MAX as u128) as u32;
    let n = |k: &str| v["players"][k].as_u64().unwrap_or(0).min(u32::MAX.into()) as u32;
    let version = strip_formatting(v["version"]["name"].as_str().unwrap_or(""));
    let motd = extract_motd(&v["description"]);
    let favicon = v["favicon"]
        .as_str()
        .and_then(|s| s.strip_prefix("data:image/png;base64,").or_else(|| s.split_once("base64,").map(|(_, b)| b)))
        .map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|s| !s.is_empty());
    Some(Ping::Online { players: n("online"), max: n("max"), latency_ms, version, motd, favicon })
}

/// Keeps a trickling server from holding the ping past its deadline.
struct Timed<'a> {
    stream: &'a mut TcpStream,
    deadline: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        self.stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.read(buf)
    }
}

/// Blocking, about 4 seconds at most.
pub fn ping(address: &str) -> Ping {
    query(address).unwrap_or(Ping::Offline)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        assert_eq!(parse_address(" mc.example.com "), Some(("mc.example.com", None)));
        assert_eq!(parse_address("a.b:1234"), Some(("a.b", Some(1234))));
        assert_eq!(parse_address("[::1]:5"), Some(("::1", Some(5))));
        assert_eq!(parse_address("::1"), Some(("::1", None)));
        for bad in ["", "a:0", "a:99999", "a:x", ":5", "a b", "[::1"] {
            assert_eq!(parse_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn varints() {
        let mut out = Vec::new();
        varint(&mut out, u32::MAX);
        assert_eq!(out, [255, 255, 255, 255, 15]);
        assert_eq!(read_varint(&mut &out[..]), Some(u32::MAX));
    }

    #[test]
    fn motd_extraction_strips_codes() {
        let v = serde_json::json!({
            "text": "§aWelcome ",
            "extra": [{"text": "§lPlayers!\nLine 2"}]
        });
        assert_eq!(extract_motd(&v), "Welcome Players! Line 2");
    }
}
