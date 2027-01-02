//! Photo mode: the interface goes away, the player poses, and the view is saved as a large picture.
//! The camera and the pose live in `scene.rs`, the offscreen drawing in `gfx.rs`.
use super::{App, News};
#[cfg(windows)]
use crate::gfx::Gfx;
#[cfg(not(windows))]
use crate::linux::Gfx;
use crate::{life::Fall, scene::Cam, ui::*, win};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
#[cfg(windows)]
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const POSES: [&str; 8] = ["Standing", "Waving", "Sitting", "Running", "Arms folded", "Looking up", "Sneaking", "Cheering"];
const TIMES: [(&str, Option<f32>); 5] = [("Time now", None), ("Dawn", Some(6.6)), ("Noon", Some(12.0)), ("Sunset", Some(17.7)), ("Night", Some(23.0))];
const SKIES: [(&str, Option<Fall>); 4] = [("Clear sky", None), ("Rain", Some(Fall::Rain)), ("Snow", Some(Fall::Snow)), ("Petals", Some(Fall::Petals))];
const SHAPES: [(&str, [u32; 2]); 3] = [("Wide", [3840, 2160]), ("Square", [2160, 2160]), ("Upright", [2160, 3840])];
/// Room kept above and below the frame, so the bar never covers what is saved.
const EDGE: f32 = 92.0;

#[derive(Default)]
pub struct Photo {
    shape: usize,
    time: usize,
    sky: usize,
    /// Whose screenshots folder the picture goes to.
    instance: String,
    drag: Option<[f32; 2]>,
    save: bool,
    busy: bool,
    saved: Option<PathBuf>,
}

/// The part of the window that is saved: the largest one of this shape, centred.
pub fn frame([w, h]: [f32; 2], [pw, ph]: [u32; 2]) -> Rect {
    let a = pw as f32 / ph as f32;
    let fh = (h - 2.0 * EDGE).min((w - 48.0) / a).max(1.0);
    r((w - fh * a) / 2.0, (h - fh) / 2.0, fh * a, fh)
}

// The limbs for a pose: in `pose.rs`, where the scene can reach them without the interface.

fn name([y, mo, d, h, mi, s]: [u16; 6]) -> String {
    format!("Overgrove photo {y}-{mo:02}-{d:02} {h:02}.{mi:02}.{s:02}")
}

/// Writes the strips as they arrive, under a temporary name until the picture is whole.
fn write(dir: &Path, stem: &str, [w, h]: [u32; 2], strips: mpsc::Receiver<Vec<u8>>) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{stem}.part"));
    let done = (|| {
        let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&part)?), w, h);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut out = e.write_header()?.into_stream_writer()?;
        let mut left = w as usize * h as usize * 3;
        for s in strips {
            out.write_all(&s)?;
            left = left.saturating_sub(s.len());
        }
        if left != 0 {
            return Err(std::io::Error::other("not every strip arrived"));
        }
        out.finish()?;
        let mut to = dir.join(format!("{stem}.png"));
        let mut n = 2;
        while to.exists() {
            to = dir.join(format!("{stem} {n}.png"));
            n += 1;
        }
        std::fs::rename(&part, &to)?;
        Ok(to)
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

impl App {
    /// Photo mode, in the dressing room from the Skins page and on the island from anywhere else.
    pub fn open_photo(&mut self) {
        let Some(instance) = self.current().map(|i| i.id.clone()) else {
            return self.say("Make an instance first, so the photo has somewhere to go.");
        };
        let room = self.scene.wardrobe();
        self.note = None;
        self.drag = None;
        self.photo = Some(Box::new(Photo { instance, ..Default::default() }));
        self.scene.photo = Some(Cam { room, yaw: if room { 8.0 } else { -28.0 }, pitch: if room { 6.0 } else { 14.0 }, dist: if room { 8.6 } else { 9.0 }, ..Default::default() });
    }

    pub fn close_photo(&mut self) {
        self.photo = None;
        self.scene.photo = None;
    }

    pub(super) fn photo_ui(&mut self, u: &mut Ui, g: &mut Gfx) {
        let Some(mut p) = self.photo.take() else { return };
        if self.launch.is_some() || u.keys.contains(&Key::Escape) {
            return self.close_photo();
        }
        let Some(mut cam) = self.scene.photo.take() else { return };
        if !cam.room {
            cam.tops = g.tops(&self.scene.biome);
        }
        let [w, h] = u.size;
        (u.alpha, u.live) = (1.0, true);
        let f = frame(u.size, SHAPES[p.shape].1);
        let dim = [0.0, 0.0, 0.0, 0.55];
        for a in [r(0.0, 0.0, w, f.y), r(0.0, f.y + f.h, w, h - f.y - f.h), r(0.0, f.y, f.x, f.h), r(f.x + f.w, f.y, w - f.x - f.w, f.h)] {
            u.fill(a, 0.0, dim);
        }

        let motion = self.store.settings.motion;
        let mut bar = vec![("photo pose", POSES[cam.pose], "Next pose")];
        if !cam.room {
            bar.push(("photo time", TIMES[p.time].0, "Change the time of day"));
            // Without motion no rain falls, so there is nothing to choose.
            if motion {
                bar.push(("photo sky", SKIES[p.sky].0, "Change the weather"));
            }
        }
        bar.push(("photo shape", SHAPES[p.shape].0, "Change the shape of the picture"));
        bar.push(("photo save", if p.busy { "Saving" } else { "Save picture" }, ""));
        bar.push(("photo done", "Done", ""));
        let widths: Vec<f32> = bar.iter().map(|b| u.button_width(if b.0 == "photo pose" { "Arms folded" } else { b.1 }, false, false)).collect();
        let total = widths.iter().map(|w| w + 6.0).sum::<f32>() + 6.0;
        let b = r((w - total) / 2.0, h - 68.0, total, 52.0);
        u.panel(b, 16.0);
        let mut x = b.x + 6.0;
        let mut pressed = "";
        for ((key, words, tip), bw) in bar.iter().zip(widths) {
            let kind = if *key == "photo save" { Kind::Primary } else { Kind::Quiet };
            if u.button(key, r(x, b.y + 6.0, bw, 40.0), kind, None, words, tip, !(p.busy && *key == "photo save")) {
                pressed = key;
            }
            x += bw + 6.0;
        }
        match pressed {
            "photo pose" => cam.pose = (cam.pose + 1) % POSES.len(),
            "photo time" => {
                p.time = (p.time + 1) % TIMES.len();
                cam.hour = TIMES[p.time].1;
            }
            "photo sky" => {
                p.sky = (p.sky + 1) % SKIES.len();
                cam.sky = Some(SKIES[p.sky].1);
            }
            "photo shape" => p.shape = (p.shape + 1) % SHAPES.len(),
            "photo save" => (p.save, p.busy, p.saved) = (true, true, None),
            "photo done" => return self.close_photo(),
            _ => {}
        }

        if let Some(to) = p.saved.clone() {
            let cw = u.button_width("Copy", false, false);
            let ow = u.button_width("Open folder", false, false);
            let tw = u.measure("Saved to the Pictures tab", 15.0, false) + 2.0;
            let n = r((w - (tw + cw + ow + 90.0)) / 2.0, 16.0, tw + cw + ow + 90.0, 52.0);
            u.panel(n, 16.0);
            u.text("Saved to the Pictures tab", n.x + 18.0, n.y + 17.0, tw, 15.0, false, u.theme.ink);
            let x = n.x + 26.0 + tw;
            if u.button("photo copy", r(x, n.y + 6.0, cw, 40.0), Kind::Quiet, None, "Copy", "Copy the picture", true) {
                let ok = win::copy_image(&to);
                self.say(if ok { "Copied. Paste it anywhere." } else { "Another program is using the clipboard. Try again." });
            }
            if u.button("photo folder", r(x + cw + 6.0, n.y + 6.0, ow, 40.0), Kind::Quiet, None, "Open folder", "", true) {
                if let Some(d) = to.parent() {
                    win::open(d);
                }
            }
            if u.button("photo hide", r(x + cw + ow + 12.0, n.y + 6.0, 40.0, 40.0), Kind::Ghost, Some("close"), "", "Close", true) {
                p.saved = None;
            }
        }

        // Drag beside the bar to go round the player, wheel to come closer.
        if u.press.is_some() && !u.over {
            p.drag = Some(u.mouse);
        }
        match p.drag {
            Some(from) if u.down => {
                cam.turn([(from[0] - u.mouse[0]) * 0.35, (u.mouse[1] - from[1]) * 0.25], 0.0);
                p.drag = Some(u.mouse);
            }
            _ => p.drag = None,
        }
        if !u.over {
            cam.turn([0.0; 2], -u.wheel * 0.8);
        }
        self.scene.photo = Some(cam);
        self.photo = Some(p);
        self.note(u);
    }

    /// Called once a frame is finished, because the picture is drawn with the same card.
    pub fn photo_save(&mut self, g: &mut Gfx, window: (u32, u32), skin: &str, cape: Option<&str>) {
        let Some(p) = self.photo.as_mut().filter(|p| p.save) else { return };
        p.save = false;
        let full = SHAPES[p.shape].1;
        let dir = self.store.game_dir(&p.instance).join("screenshots");
        // The frame's share of the window's height is its share of the view.
        let ui = [window.0 as f32, window.1 as f32];
        let scale = (ui[1] / self.photo_height.max(1.0)).max(0.01);
        let share = frame([ui[0] / scale, ui[1] / scale], full).h * scale / ui[1];
        #[cfg(windows)]
        let t = unsafe { GetLocalTime() };
        #[cfg(not(windows))]
        let (y, mo, d, h, mi) = crate::win::date_now();
        #[cfg(not(windows))]
        let t = (y, mo, d, h, mi, 0);
        #[cfg(windows)]
        let stem = name([t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond]);
        #[cfg(not(windows))]
        let stem = name([t.0, t.1, t.2, t.3, t.4, t.5]);
        // Half the size when the card refuses the full one.
        for size in [full, full.map(|v| v / 2)] {
            let (send, strips) = mpsc::channel();
            let drawn = g.photo(&mut self.scene, skin, cape, size, share, |s| {
                let _ = send.send(s);
            });
            drop(send);
            if drawn.is_err() {
                continue;
            }
            let (dir, stem) = (dir.clone(), stem.clone());
            return self.background(move || {
                let done = write(&dir, &stem, size, strips).map_err(|e| e.to_string());
                News::Do(Box::new(move |app: &mut App| app.photo_written(done)))
            });
        }
        self.photo_written(Err("the graphics card refused it".into()));
    }

    fn photo_written(&mut self, done: Result<PathBuf, String>) {
        if let Some(p) = &mut self.photo {
            p.busy = false;
        }
        match done {
            Ok(to) => match &mut self.photo {
                Some(p) => p.saved = Some(to),
                None => self.say("Photo saved to Pictures."),
            },
            Err(e) => self.say(format!("The photo was not saved: {e}. Check free disk space and try again.")),
        }
    }

    /// For test scripts only.
    pub fn photo_script(&mut self, words: &str) {
        let (what, v) = words.split_once(' ').unwrap_or((words, "0"));
        let n: f32 = v.parse().unwrap_or(0.0);
        if what == "open" {
            return self.open_photo();
        }
        if what == "biome" {
            let id = self.store.settings.selected.clone();
            self.store.instances.iter_mut().filter(|i| i.id == id).for_each(|i| i.biome = v.into());
        }
        let (Some(p), Some(c)) = (&mut self.photo, &mut self.scene.photo) else { return };
        match what {
            "pose" => c.pose = n as usize % POSES.len(),
            "shape" => p.shape = n as usize % SHAPES.len(),
            "time" => (p.time, c.hour) = (n as usize % TIMES.len(), TIMES[n as usize % TIMES.len()].1),
            "sky" => (p.sky, c.sky) = (n as usize % SKIES.len(), Some(SKIES[n as usize % SKIES.len()].1)),
            "yaw" => c.yaw = n,
            "pitch" => c.pitch = n,
            "dist" => c.dist = n,
            "save" => (p.save, p.busy, p.saved) = (true, true, None),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_has_the_saved_shape_and_clears_the_bar() {
        for (_, shape) in SHAPES {
            for window in [[1280.0, 800.0], [900.0, 1000.0]] {
                let f = frame(window, shape);
                assert!((f.w / f.h - shape[0] as f32 / shape[1] as f32).abs() < 1e-3);
                assert!(f.y >= EDGE - 0.01 && f.x >= 23.9 && (f.x * 2.0 + f.w - window[0]).abs() < 0.01);
            }
        }
    }

    #[test]
    fn a_picture_is_only_kept_when_whole() {
        let dir = std::env::temp_dir().join(format!("overgrove-photo-{}", std::process::id()));
        let go = |rows: usize| {
            let (send, strips) = mpsc::channel();
            send.send(vec![7u8; 4 * 3 * rows]).unwrap();
            drop(send);
            write(&dir, &name([2026, 1, 2, 3, 4, 5]), [4, 2], strips)
        };
        assert!(go(1).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let (a, b) = (go(2).unwrap(), go(2).unwrap());
        assert!(a.ends_with("Overgrove photo 2026-01-02 03.04.05.png") && b.ends_with("Overgrove photo 2026-01-02 03.04.05 2.png"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
