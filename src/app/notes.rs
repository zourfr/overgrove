//! What is told once: the "What's new" page after an update, the first tour, and the little file that remembers what was said.
use crate::lang::tf;
use super::{manage::Tab, *};
use crate::config;
use std::{collections::BTreeSet, path::Path};

const NEWS: &str = include_str!("../../NEWS.md");

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Seen {
    /// The version whose news was shown.
    pub version: String,
    /// The tour was started once.
    pub tour: bool,
    /// Instances that were asked about the Overgrove client.
    pub asked: BTreeSet<String>,
    /// Instances whose last start with the client on crashed.
    pub crashed: BTreeSet<String>,
    /// Instances started once without the client: it goes back when their game ends.
    pub without: BTreeSet<String>,
}

#[derive(Default)]
pub struct Notes {
    pub seen: Seen,
    /// The news waits for a quiet moment.
    news_due: bool,
    /// The tour waits for one too.
    tour_due: bool,
    pub tour: Option<usize>,
    tour_fresh: bool,
}

/// The news and the tour, which of them are due. Someone with instances has used Overgrove before.
fn due(seen: Option<&Seen>, has_instances: bool) -> (bool, bool) {
    match seen {
        None => (has_instances, !has_instances),
        Some(s) => (s.version != config::VERSION, !s.tour && !has_instances),
    }
}

impl Notes {
    pub fn open(root: &Path, has_instances: bool) -> Notes {
        let found: Option<Seen> = std::fs::read(root.join("seen.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let (news, tour) = due(found.as_ref(), has_instances);
        let mut seen = found.unwrap_or_default();
        // A first install has nothing new to be told.
        if !news {
            seen.version = config::VERSION.into();
        }
        Notes { seen, news_due: news, tour_due: tour, ..Default::default() }
    }
}

/// The newest part of the release notes for this version: each point's name and the rest of it.
fn points<'a>(md: &'a str, version: &str) -> Vec<(&'a str, &'a str)> {
    let mine = format!("## New in {version}");
    let start = md.find(&mine).or_else(|| md.find("## New in ")).unwrap_or(md.len());
    md[start..]
        .lines()
        .skip(1)
        .take_while(|l| !l.starts_with("## "))
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| l.strip_prefix("**").and_then(|l| l.split_once("**")).map_or(("", l), |(a, b)| (a, b.trim())))
        .collect()
}

/// Each step: the control it points at (the first that is there), its name and what it does.
const STEPS: [(&[&str], &str, &str); 5] = [
    (&["play"], "Your instances", "This button makes or starts an instance: one setup of Minecraft, with its own version, mods and worlds."),
    (&["home client", "Instances"], "Client tab", "An instance's Client tab has mod packs. On Fabric 26.4.1 it also has the Overgrove client, with extra comforts in the game."),
    (&["Browse"], "Mods and packs", "Find mods, modpacks, resource packs and shaders, and add them with one click."),
    (&["Skins"], "Skins", "Change your skin and cape, and try them on before you wear them."),
    (&["find"], "Search and settings", "Press Ctrl+K to find anything. You can start this tour again in Settings."),
];

impl App {
    pub(super) fn save_seen(&mut self) {
        let to = self.store.root.join("seen.json");
        let done = serde_json::to_vec_pretty(&self.notes.seen).map_err(std::io::Error::from).and_then(|d| std::fs::write(to, d));
        // Worst case something is told a second time.
        let _ = done;
    }

    /// Shows what is waiting, when nothing else is in the way.
    pub(super) fn notes_due(&mut self) {
        if !(self.notes.news_due || self.notes.tour_due) || self.welcome.is_some() || self.sheet.is_some() || self.launch.is_some() || self.finder.is_some() {
            return;
        }
        if std::mem::take(&mut self.notes.tour_due) {
            self.start_tour();
        } else if std::mem::take(&mut self.notes.news_due) {
            self.open(Sheet::News);
            self.notes.seen.version = config::VERSION.into();
            self.save_seen();
        }
    }

    pub(super) fn start_tour(&mut self) {
        (self.sheet, self.menu, self.map, self.manage.tab) = (None, None, None, None);
        self.go(Page::Home);
        (self.notes.tour, self.notes.tour_fresh, self.notes.tour_due) = (Some(0), true, false);
        self.notes.seen.tour = true;
        self.save_seen();
    }

    /// Over the pages: one control lit up, and a few words about it.
    pub(super) fn tour_ui(&mut self, u: &mut Ui) {
        let Some(step) = self.notes.tour else { return };
        let fresh = std::mem::replace(&mut self.notes.tour_fresh, false);
        let (keys, name, words) = STEPS[step];
        let at = keys.iter().find_map(|k| u.nodes.iter().find(|n| n.key == id(k)).map(|n| n.at));
        let t = u.theme;
        let [w, h] = u.size;
        (u.alpha, u.live) = (1.0, !fresh);
        u.cover();
        u.over = true;
        let dim = [0.03, 0.05, 0.08, 0.5];
        let last = step + 1 == STEPS.len();
        let next = if last { "Done" } else { "Next" };
        let (nw, bw, sw) = (u.button_width(next, false, false), u.button_width("Back", false, false), u.button_width("Skip the tour", false, false));
        let pw = (nw + bw + sw + 56.0).max(360.0).min(w - 40.0);
        let ph = u.block_height(words, pw - 40.0, 15.0, false) + 132.0;
        let p = match at {
            Some(a) => {
                let a = a.grow(6.0);
                u.around(a, 18.0, 2.0 * w.max(h), dim);
                u.line(a, 18.0, t.leaf);
                let y = if a.y + a.h + ph + 24.0 < h { a.y + a.h + 14.0 } else { a.y - ph - 14.0 };
                r((a.x + a.w / 2.0 - pw / 2.0).clamp(20.0, w - pw - 20.0), y.max(20.0), pw, ph)
            }
            None => {
                u.fill(r(0.0, 0.0, w, h), 0.0, dim);
                r((w - pw) / 2.0, (h - ph) / 2.0, pw, ph)
            }
        };
        // Glides from one control to the next; with motion off it is simply there.
        let p = r(u.ease(id("tour x"), p.x), u.ease(id("tour y"), p.y), p.w, p.h);
        u.panel(p, 22.0);
        let (x, iw) = (p.x + 20.0, pw - 40.0);
        u.text(&tf!("Step {0} of {1}", step + 1, STEPS.len()), x, p.y + 16.0, iw, 12.5, true, t.soft);
        u.text(name, x, p.y + 36.0, iw, 19.0, true, t.ink);
        u.block(words, x, p.y + 66.0, iw, 15.0, false, t.soft);
        let by = p.y + ph - 54.0;
        // The buttons there are, as Tab goes through them.
        let there: Vec<u64> = [(true, "tour next"), (!last, "tour skip"), (step > 0, "tour back")].into_iter().filter(|b| b.0).map(|b| id(b.1)).collect();
        let mut at = u.focus.and_then(|f| there.iter().position(|b| *b == f)).unwrap_or(0);
        for k in &u.keys {
            if let Key::Tab(back) = k {
                at = (at + if *back { there.len() - 1 } else { 1 }) % there.len();
            }
        }
        u.focus = Some(there[at]);
        let mut on = u.button("tour next", r(p.x + pw - nw - 16.0, by, nw, 40.0), Kind::Primary, None, next, "", true);
        let mut back = step > 0 && u.button("tour back", r(p.x + pw - nw - bw - 24.0, by, bw, 40.0), Kind::Quiet, None, "Back", "", true);
        let mut skip = !last && u.button("tour skip", r(p.x + 16.0, by, sw, 40.0), Kind::Ghost, None, "Skip the tour", "", true);
        // Enter presses the button in focus, also for someone who never pressed Tab.
        if u.keys.contains(&Key::Enter) {
            on |= u.focus == Some(id("tour next"));
            back |= u.focus == Some(id("tour back"));
            skip |= u.focus == Some(id("tour skip"));
        }
        on |= u.keys.contains(&Key::Right) && !last;
        back |= u.keys.contains(&Key::Left) && step > 0;
        skip |= u.keys.contains(&Key::Escape);
        u.keys.clear();
        if skip || on && last {
            (self.notes.tour, u.focus) = (None, None);
        } else if on || back {
            (self.notes.tour, self.notes.tour_fresh) = (Some(if on { step + 1 } else { step - 1 }), true);
        }
        u.moving |= fresh;
    }

    pub(super) fn news_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        let v = r(x - 12.0, y, iw + 24.0, foot - y - 62.0);
        let tall = u.last_height("news");
        let off = u.scroll("news list", v, tall);
        u.clip_to(Some(v));
        let mut at = v.y + 4.0 - off;
        for (name, rest) in points(NEWS, config::VERSION) {
            if !name.is_empty() {
                at += u.block(name.trim_end_matches([',', '.', ':']), x, at, iw - 10.0, 15.0, true, t.ink) + 2.0;
            }
            // Reads as its own sentence under the name.
            let mut letters = rest.chars();
            let rest: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
            at += u.block(&rest, x, at, iw - 10.0, 14.0, false, t.soft) + 14.0;
        }
        u.clip_to(None);
        u.set_height("news", at - v.y + off);
        // A button to each new thing that has a place of its own.
        let chosen = self.current().cloned();
        let client = self.store.instances.iter().find(|i| crate::client::fits(i)).map(|i| i.id.clone());
        let mut places: Vec<(&str, &str)> = vec![("news tour", "Take the tour")];
        if chosen.as_ref().is_some_and(|i| i.loader != Loader::Bedrock) {
            places.push(("news worlds", "Worlds"));
        }
        if client.is_some() {
            places.push(("news client", "Overgrove client"));
        }
        let n = places.len() as f32;
        let bw = (iw - 8.0 * (n - 1.0)) / n;
        for (k, (key, words)) in places.into_iter().enumerate() {
            if u.button(key, r(x + k as f32 * (bw + 8.0), foot - 50.0, bw, 44.0), Kind::Quiet, None, words, "", true) {
                self.sheet = None;
                match key {
                    "news tour" => self.start_tour(),
                    "news worlds" => self.show_instance(u, chosen.as_ref().map(|i| i.id.clone()), Tab::Worlds),
                    _ => self.show_instance(u, client.clone(), Tab::Client),
                }
            }
        }
        if u.button("news close", r(x, foot, iw, 48.0), Kind::Primary, None, "Close", "", true) {
            self.sheet = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_and_tour_go_to_the_right_people() {
        assert_eq!(due(None, false), (false, true));
        assert_eq!(due(None, true), (true, false));
        let old = Seen { version: "0.0.1".into(), tour: true, ..Default::default() };
        assert_eq!(due(Some(&old), false), (true, false));
        let same = Seen { version: config::VERSION.into(), ..old };
        assert_eq!(due(Some(&same), false), (false, false));
    }

    #[test]
    fn the_notes_of_this_version_are_picked() {
        let md = "## New in 2\n\n- **Two.** Second.\n- Plain.\n\n## New in 1\n- **One,** first.\n";
        assert_eq!(points(md, "2"), [("Two.", "Second."), ("", "Plain.")]);
        assert_eq!(points(md, "1"), [("One,", "first.")]);
        assert_eq!(points(md, "3").len(), 2);
        assert!(!points(NEWS, config::VERSION).is_empty());
    }
}
