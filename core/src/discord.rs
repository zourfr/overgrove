//! "Playing Minecraft" in Discord, over its local pipe. Silent when Discord isn't running.

use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read, Write},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Duration,
};

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;

/// Opcode and length (little-endian), then JSON.
fn write_frame(to: &mut impl Write, opcode: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string();
    let mut frame = Vec::with_capacity(body.len() + 8);
    frame.extend(opcode.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    to.write_all(&frame)
}

fn read_frame(from: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0; 8];
    from.read_exact(&mut head)?;
    let [a, b, c, d, e, f, g, h] = head;
    let len = u32::from_le_bytes([e, f, g, h]);
    if len > 1 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; len as usize];
    from.read_exact(&mut body)?;
    Ok((u32::from_le_bytes([a, b, c, d]), body))
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Presence {
    pub details: String,
    pub state: String,
    pub since: Option<u64>,
    pub large_image: String,
    pub large_text: String,
    pub button_label: String,
    pub button_url: String,
}

fn activity(p: &Presence) -> Value {
    let mut a = json!({ "type": 0 });
    for (key, text) in [("details", p.details.as_str()), ("state", p.state.as_str())] {
        // Discord refuses texts shorter than 2 or longer than 128 characters.
        if text.chars().count() >= 2 {
            a[key] = text.chars().take(128).collect::<String>().into();
        }
    }
    if let Some(start) = p.since {
        a["timestamps"] = json!({ "start": start });
    }
    if !p.large_image.is_empty() {
        let mut assets = json!({ "large_image": p.large_image });
        if !p.large_text.is_empty() {
            assets["large_text"] = p.large_text.clone().into();
        }
        a["assets"] = assets;
    }
    if !p.button_label.is_empty() && !p.button_url.is_empty() {
        a["buttons"] = json!([{ "label": p.button_label, "url": p.button_url }]);
    }
    a
}

/// What Discord talks through: a named pipe on Windows, a socket in the runtime folder on Linux.
#[cfg(windows)]
type Conn = fs::File;
#[cfg(not(windows))]
type Conn = std::os::unix::net::UnixStream;

fn connect(client_id: &str) -> Option<Conn> {
    (0..10).find_map(|n| {
        let mut pipe = open_conn(n)?;
        write_frame(&mut pipe, HANDSHAKE, &json!({"v": 1, "client_id": client_id})).ok()?;
        // Anything but a frame means it didn't take the id.
        (read_frame(&mut pipe).ok()?.0 == FRAME).then_some(pipe)
    })
}

#[cfg(windows)]
fn open_conn(n: u32) -> Option<Conn> {
    fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()
}
#[cfg(not(windows))]
fn open_conn(n: u32) -> Option<Conn> {
    // Discord's socket sits in the session's runtime folder; the ten at the end is a slot number.
    let base = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    Conn::connect(base.join(format!("discord-ipc-{n}"))).ok()
}

fn run(client_id: String, orders: Receiver<Value>) {
    let mut pipe: Option<Conn> = None;
    let mut showing = Value::Null;
    loop {
        // Every half minute, say it again: that notices Discord closing or starting.
        match orders.recv_timeout(Duration::from_secs(30)) {
            Ok(next) => showing = next,
            Err(RecvTimeoutError::Timeout) if !showing.is_null() => {}
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return, // closing the pipe clears it
        }
        if pipe.is_none() {
            if showing.is_null() {
                continue;
            }
            pipe = connect(&client_id);
        }
        if let Some(p) = &mut pipe {
            let message = json!({"cmd": "SET_ACTIVITY", "args": {"pid": std::process::id(), "activity": showing}, "nonce": "overgrove"});
            if write_frame(p, FRAME, &message).and_then(|()| read_frame(p)).is_err() {
                pipe = None;
            }
        }
    }
}

pub struct Discord {
    orders: Option<Sender<Value>>,
}

impl Discord {
    /// Does nothing at all with an empty client id.
    pub fn start(client_id: &str) -> Discord {
        let client_id = client_id.trim().to_string();
        if client_id.is_empty() {
            return Discord { orders: None };
        }
        let (send, receive) = channel();
        let started = thread::Builder::new().name("overgrove-discord".into()).spawn(move || run(client_id, receive));
        Discord { orders: started.is_ok().then_some(send) }
    }

    fn order(&self, activity: Value) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(activity);
        }
    }

    pub fn set_presence(&self, p: &Presence) {
        self.order(activity(p));
    }

    pub fn set(&self, details: &str, state: &str, since: Option<u64>) {
        self.set_presence(&Presence {
            details: details.into(),
            state: state.into(),
            since,
            ..Default::default()
        });
    }

    pub fn clear(&self) {
        self.order(Value::Null);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing() {
        let mut wire = Vec::new();
        write_frame(&mut wire, FRAME, &json!({"a": 1})).unwrap();
        assert_eq!(wire, [&[1, 0, 0, 0, 7, 0, 0, 0][..], br#"{"a":1}"#].concat());
        assert_eq!(read_frame(&mut &wire[..]).unwrap(), (FRAME, br#"{"a":1}"#.to_vec()));
        assert!(read_frame(&mut &wire[..10]).is_err());
        assert!(read_frame(&mut &[0, 0, 0, 0, 255, 255, 255, 255][..]).is_err());
        let p = Presence {
            details: "x".into(),
            state: "In a world".into(),
            since: Some(5),
            ..Default::default()
        };
        assert_eq!(activity(&p), json!({"type": 0, "state": "In a world", "timestamps": {"start": 5}}));
    }

    #[test]
    fn presence_assets_and_buttons() {
        let p = Presence {
            details: "In the Launcher".into(),
            state: "@Steve".into(),
            since: Some(100),
            large_image: "overgrove_logo".into(),
            large_text: "Overgrove".into(),
            button_label: "Download Overgrove".into(),
            button_url: "https://github.com/zourfr/overgrove".into(),
        };
        assert_eq!(
            activity(&p),
            json!({
                "type": 0,
                "details": "In the Launcher",
                "state": "@Steve",
                "timestamps": { "start": 100 },
                "assets": { "large_image": "overgrove_logo", "large_text": "Overgrove" },
                "buttons": [{ "label": "Download Overgrove", "url": "https://github.com/zourfr/overgrove" }]
            })
        );
    }
}
