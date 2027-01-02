//! The card with your time in Minecraft.
use crate::lang::tf;
use super::*;

/// Wide enough for half a year of weeks, and the shape of a picture to share.
pub const CARD: [f32; 2] = [492.0, 392.0];
const WEEKS: u32 = 26;
const DARK: Rgba = hex(0x10261A);
/// Hours and days, the instances, and when.
const PAGES: usize = 3;
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

impl App {
    pub(super) fn recap_sheet(&mut self, u: &mut Ui, g: &Gfx, x: f32, y: f32, iw: f32, foot: f32) {
        self.draw_card(u, g, r(x + (iw - CARD[0]) / 2.0, y, CARD[0], CARD[1]), 22.0);
        if self.year.is_some() {
            return self.year_buttons(u, x, foot, iw);
        }
        let years = years(&self.store.instances, win::offset());
        let third = years.first().map_or(0.0, |y| u.button_width(&tf!("Your {0}", y), false, false) + 8.0);
        let half = (iw - 8.0 - third) / 2.0;
        if third > 0.0 && u.button("year open", r(x + iw - third + 8.0, foot, third - 8.0, 48.0), Kind::Quiet, None, &tf!("Your {0}", years[0]), "One year at a time", true) {
            self.year = Some((years[0], 0));
        }
        if u.button("save card", r(x, foot, half, 48.0), Kind::Primary, Some("import"), "Save picture", "", true) {
            let hwnd = self.hwnd;
            self.card_to = win::save_as(hwnd, "Save your time in Minecraft", "PNG picture|*.png", "My time in Minecraft.png");
        }
        if u.button("copy card", r(x + half + 8.0, foot, half, 48.0), Kind::Quiet, Some("copy"), "Copy picture", "", true) {
            self.card_to = Some(std::env::temp_dir().join(COPY));
        }
    }
    /// The picture is written: tell the player, or hand it to the clipboard.
    pub fn card_done(&mut self, to: &Path, ok: bool) {
        // The pages of a year are made one after another.
        if let (Some(dir), Some((year, page))) = (self.year_to.clone(), self.year) {
            if ok && page + 1 < PAGES {
                self.year = Some((year, page + 1));
                self.card_to = Some(page_file(&dir, year, page + 1));
                return;
            }
            (self.year_to, self.year) = (None, Some((year, 0)));
            return self.say(if ok { tf!("Saved {0} pictures to {1}", PAGES, dir.display()) } else { "That picture could not be made.".into() });
        }
        let copy = to.ends_with(COPY);
        let ok = ok && (!copy || win::copy_image(to));
        if copy {
            let _ = std::fs::remove_file(to);
        }
        self.say(match (ok, copy) {
            (true, true) => "Copied. Paste it anywhere.",
            (true, false) => "Saved.",
            (false, _) => "That picture could not be made.",
        });
    }
    fn year_buttons(&mut self, u: &mut Ui, x: f32, foot: f32, iw: f32) {
        let Some((year, page)) = self.year else { return };
        let idle = self.year_to.is_none();
        if u.button("year back", r(x, foot, 48.0, 48.0), Kind::Quiet, None, "<", "Back", page > 0 && idle) {
            self.year = Some((year, page - 1));
        }
        if u.button("year next", r(x + 56.0, foot, 48.0, 48.0), Kind::Quiet, None, ">", "Next", page + 1 < PAGES && idle) {
            self.year = Some((year, page + 1));
        }
        let mut left = x + 112.0;
        let years = years(&self.store.instances, win::offset());
        if years.len() > 1 {
            // Each press goes a year further back, and round again.
            let label = year.to_string();
            let bw = u.button_width(&label, false, false);
            if u.button("year pick", r(left, foot, bw, 48.0), Kind::Quiet, None, &label, "Another year", idle) {
                let next = years.iter().position(|y| *y == year).map_or(0, |n| (n + 1) % years.len());
                self.year = Some((years[next], 0));
            }
            left += bw + 8.0;
        }
        let aw = u.button_width("All time", false, false);
        if u.button("year all", r(left, foot, aw, 48.0), Kind::Ghost, None, "All time", "", idle) {
            self.year = None;
        }
        left += aw + 8.0;
        if u.button("year save", r(left, foot, x + iw - left, 48.0), Kind::Primary, Some("import"), "Save picture", "All pages, to your Pictures folder", idle) {
            match win::pictures() {
                Some(p) => self.save_year(p.join("Overgrove")),
                None => self.say("Your Pictures folder could not be found."),
            }
        }
    }
    fn save_year(&mut self, dir: PathBuf) {
        let Some((year, _)) = self.year else { return };
        if std::fs::create_dir_all(&dir).is_err() {
            return self.say("That picture could not be made.");
        }
        self.year = Some((year, 0));
        self.card_to = Some(page_file(&dir, year, 0));
        self.year_to = Some(dir);
    }
    /// For test scripts only.
    pub fn year_script(&mut self, words: &str) {
        let (what, v) = words.split_once(' ').unwrap_or((words, ""));
        match what {
            "page" => self.year = Some((years(&self.store.instances, win::offset()).first().copied().unwrap_or(0), v.parse().unwrap_or(0) % PAGES)),
            "save" => self.save_year(v.into()),
            _ => {}
        }
    }
    /// From 1 December to 31 January a quiet card on Home offers the year, by itself only this once.
    pub fn offer_year(&mut self) {
        let [y, m, ..] = win::local(std::time::SystemTime::now());
        let Some(year) = year_offer(y as u32, m as u32, self.store.settings.recap_seen) else { return };
        if years(&self.store.instances, win::offset()).contains(&year) {
            self.year_offer = Some(year);
        }
    }
    pub(super) fn year_card(&mut self, u: &mut Ui, w: f32, h: f32) {
        let Some(year) = self.year_offer else { return };
        // Seen counts from when it is on the screen.
        if self.store.settings.recap_seen < year {
            self.store.settings.recap_seen = year;
            self.save();
        }
        let words = tf!("Your {0} in Minecraft is ready", year);
        let tw = u.measure(&words, 15.0, true) + 2.0;
        let bw = u.button_width("Look", false, false);
        let b = r(w - (tw + bw + 90.0) - 20.0, h - 84.0, tw + bw + 90.0, 56.0);
        u.panel(b, 16.0);
        u.text(&words, b.x + 18.0, b.y + 19.0, tw, 15.0, true, u.theme.ink);
        if u.button("year look", r(b.x + tw + 30.0, b.y + 8.0, bw, 40.0), Kind::Primary, None, "Look", "", true) {
            self.open(Sheet::Recap);
            (self.year, self.year_offer) = (Some((year, 0)), None);
        }
        if u.button("year close", r(b.x + b.w - 48.0, b.y + 8.0, 40.0, 40.0), Kind::Ghost, Some("close"), "", "Close", true) {
            self.year_offer = None;
        }
    }
    fn draw_year(&self, u: &mut Ui, c: Rect, radius: f32, year: u32, page: usize) {
        let offset = win::offset();
        let y_of = year_recap(&self.store.instances, year, offset);
        let (ink, soft, leaf) = (hex(0xFFFFFF), hex(0xB9CFC0), hex(0x58C27D));
        u.fill(c, radius, DARK);
        let (x, y, w) = (c.x + 26.0, c.y + 24.0, c.w - 52.0);
        let name = self.account_name();
        let title = name.map_or_else(|| tf!("Your {0} in Minecraft", year), |n| tf!("{0}'s {1} in Minecraft", n, year));
        u.text(&title, x, y, w, 15.0, true, soft);
        let sum = &y_of.sum;
        let when = |d: u32| {
            let (m, day) = month_day(d);
            format!("{day} {}", MONTHS[m as usize - 1])
        };
        let big = |u: &mut Ui, at: f32, n: u64, unit: String| {
            let n = thousands(n as u32);
            let nw = u.measure(&n, 64.0, true);
            u.text(&n, x - 3.0, at, nw + 8.0, 64.0, true, ink);
            u.text(&unit, x + nw + 8.0, at + 36.5, w - nw - 8.0, 20.0, true, ink);
        };
        match page {
            0 => {
                let (n, unit) = if sum.seconds >= 3600 { (sum.seconds / 3600, if sum.seconds / 3600 == 1 { "hour" } else { "hours" }) } else { (sum.seconds / 60, if sum.seconds / 60 == 1 { "minute" } else { "minutes" }) };
                big(u, y + 40.0, n, unit.into());
                let days = sum.days.len() as u64;
                big(u, y + 136.0, days, if days == 1 { "day played".into() } else { "days played".into() });
                u.text(&tf!("Longest streak: {0}", count(sum.longest_streak as u64, "day")), x, y + 240.0, w, 20.0, true, leaf);
            }
            1 => {
                u.text(if y_of.top.len() == 1 { "Where you played" } else { "Where you played most" }, x, y + 34.0, w, 24.0, true, ink);
                let most = y_of.top.first().map_or(1, |t| t.1.max(1)) as f32;
                for (n, (id, s)) in y_of.top.iter().enumerate() {
                    let at = y + 88.0 + n as f32 * 80.0;
                    let Some(i) = self.store.instances.iter().find(|i| &i.id == id) else { continue };
                    self.block_icon(u, &i.biome, x, at, 56.0);
                    u.text(&i.name, x + 70.0, at + 4.0, w - 70.0, 17.0, true, ink);
                    u.text(&span(*s), x + 70.0, at + 28.0, 110.0, 13.0, false, soft);
                    u.fill(r(x + 190.0, at + 33.0, (w - 190.0) * *s as f32 / most, 8.0), 4.0, leaf);
                }
            }
            _ => {
                u.text("When you played", x, y + 34.0, w, 24.0, true, ink);
                let most = y_of.months.iter().copied().max().unwrap_or(1).max(1) as f32;
                let step = w / 12.0;
                for (n, s) in y_of.months.iter().enumerate() {
                    let tall = if *s == 0 { 3.0 } else { 6.0 + 104.0 * *s as f32 / most };
                    let bx = x + n as f32 * step;
                    u.fill(r(bx + 3.0, y + 190.0 - tall, step - 6.0, tall), 3.0, if *s == 0 { hex(0x1D3B2A) } else { leaf });
                    u.centred(MONTHS[n], r(bx, y + 196.0, step, 18.0), 11.0, false, soft);
                }
                let mut at = y + 236.0;
                let mut fact = |u: &mut Ui, what: &str, much: String| {
                    u.text(what, x, at + 2.0, 160.0, 13.0, false, soft);
                    u.text(&much, x + 170.0, at, w - 170.0, 15.0, true, ink);
                    at += 30.0;
                };
                if let Some((d, s)) = sum.best {
                    fact(u, "Longest day", format!("{}, {}", span(s as u64), when(d)));
                }
                if let Some(p) = y_of.favourite_part {
                    fact(u, "Favourite time", ["At night", "In the morning", "In the afternoon", "In the evening"][p].into());
                }
            }
        }
        u.text(&format!("{} / {PAGES}", page + 1), x, c.y + c.h - 33.0, 60.0, 13.0, false, soft);
        u.icon("mark", c.x + c.w - 26.0 - 96.0, c.y + c.h - 33.0, 15.0, soft);
        u.text("Overgrove", c.x + c.w - 26.0 - 74.0, c.y + c.h - 33.0, 80.0, 13.0, true, soft);
    }
    pub fn draw_card(&self, u: &mut Ui, g: &Gfx, c: Rect, radius: f32) {
        if let Some((year, page)) = self.year {
            return self.draw_year(u, c, radius, year, page);
        }
        let offset = win::offset();
        let today = day_of(now(), offset);
        let sum = recap(&self.store.instances, today, offset);
        let (ink, soft) = (hex(0xFFFFFF), hex(0xB9CFC0));
        let leaf = hex(0x58C27D);
        u.fill(c, radius, DARK);
        let (x, y, w) = (c.x + 26.0, c.y + 24.0, c.w - 52.0);

        let name = self.account_name().unwrap_or("Your".into());
        let key = self.skin();
        if self.textures {
            self.skin_parts(u, g, &key, x, y - 1.0, 2.5, &[[8., 8., 8., 8., 0., 0.], [40., 8., 8., 8., 0., 0.]]);
        }
        u.text(&if name == "Your" { "Your time in Minecraft".into() } else { tf!("{0} in Minecraft", name) }, x + if self.textures { 30.0 } else { 0.0 }, y, w - 140.0, 15.0, true, soft);
        let (big, unit) = if sum.seconds >= 3600 { (sum.seconds / 3600, "hour") } else { (sum.seconds / 60, "minute") };
        let n = thousands(big as u32);
        let nw = u.measure(&n, 64.0, true);
        u.text(&n, x - 3.0, y + 24.0, nw + 8.0, 64.0, true, ink);
        u.text(match (unit, big == 1) { (_, true) => unit, ("hour", _) => "hours", _ => "minutes" }, x + nw + 8.0, y + 60.5, 120.0, 20.0, true, ink);

        // The favourite, as the block it wears on Home.
        if let Some((i, s)) = sum.favourite.as_ref().and_then(|f| Some((self.store.instances.iter().find(|i| i.id == f.0)?, f.1))) {
            self.block_icon(u, &i.biome, c.x + c.w - 26.0 - 84.0, c.y + 20.0, 84.0);
            u.text(&tf!("Mostly in {0}, {1}", i.name, span(s)), x, y + 104.0, w - 100.0, 15.0, false, ink);
        }

        // One square a day, a column a week, today in the last one.
        let (cell, gap) = ((w + 3.0) / WEEKS as f32 - 3.0, 3.0);
        let weekday = |d: u32| (d + 3) % 7; // Monday first
        let first = (today - weekday(today)).saturating_sub((WEEKS - 1) * 7);
        let most = sum.days.range(first..).map(|d| *d.1).max().unwrap_or(1).max(1) as f32;
        let top = y + 144.0;
        for d in first..=today {
            let at = r(x + ((d - first) / 7) as f32 * (cell + gap), top + weekday(d) as f32 * (cell + gap), cell, cell);
            let k = sum.days.get(&d).map_or(0.0, |s| 0.3 + 0.7 * (*s as f32 / most).sqrt());
            u.fill(at, 3.0, [0, 1, 2, 3].map(|c| hex(0x1D3B2A)[c] + (leaf[c] - hex(0x1D3B2A)[c]) * k));
        }
        let low = top + 7.0 * (cell + gap) + 16.0;
        let best = sum.best.map_or("None yet".into(), |(d, s)| {
            let (m, day) = month_day(d);
            format!("{}, {day} {}", span(s as u64), ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1])
        });
        let days = |n: u32| count(n as u64, "day");
        let third = w / 3.0;
        for (n, (what, much)) in [("Longest streak", days(sum.longest_streak)), ("Days played", days(sum.days.len() as u32)), ("Longest day", best)].iter().enumerate() {
            u.text(much, x + third * n as f32, low, third - 6.0, 15.0, true, ink);
            u.text(what, x + third * n as f32, low + 20.0, third - 6.0, 13.0, false, soft);
        }
        u.icon("mark", c.x + c.w - 26.0 - 96.0, c.y + c.h - 33.0, 15.0, soft);
        u.text("Overgrove", c.x + c.w - 26.0 - 74.0, c.y + c.h - 33.0, 80.0, 13.0, true, soft);
    }
}
const COPY: &str = "overgrove-card.png";
/// A name that is not taken: a saved picture is never written over.
fn page_file(dir: &Path, year: u32, page: usize) -> PathBuf {
    let stem = format!("My {year} in Minecraft {}", page + 1);
    let mut to = dir.join(format!("{stem}.png"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem} ({n}).png"));
        n += 1;
    }
    to
}
fn span(s: u64) -> String {
    if s >= 3600 { count(s / 3600, "hour") } else { count(s / 60, "minute") }
}
