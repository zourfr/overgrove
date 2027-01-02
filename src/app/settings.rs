//! Settings, accounts, privacy, about, and bug reports.
use crate::lang::tf;
use super::*;
use crate::{config, report, update};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Part {
    #[default]
    Game,
    Look,
    Island,
    Overgrove,
    About,
}
const PRIVACY: [(&str, &str); 9] = [
    ("Overgrove keeps to this PC", "Your instances, worlds, skins, settings and logs are files in Overgrove's folder. There is no account with us, no statistics and no advertising. Overgrove's own service, for friends, hears nothing from you until you turn friends on. Mods are checked for malware on this PC, by your antivirus and by Overgrove; Overgrove uploads no files."),
    ("What it talks to", "Mojang and Microsoft, for the game, for signing in and for the list of your Realms. Fabric, Quilt, Forge and NeoForge, when you use them. Modrinth, when you browse, add or update something, and to recognise mods you added yourself, by their fingerprints. Horizon's library and its files on GitHub, when an instance uses Horizon. Adoptium, when you install its Java. mclo.gs, when you share a log. GitHub, to look for a new Overgrove. The servers you save, to ask who is online. Each of them sees your internet address, as any website does."),
    ("Signing in", "You sign in on Microsoft's own page in your browser, so Overgrove never sees your password. The key it gets back is encrypted by Windows for your user, and removing the account deletes it. Horizon builds for Minecraft 26.3 can only read the sign-in from a file, so it lies in Overgrove's folder for the seconds until the game has started."),
    ("Playing with friends", "A server you start runs on this PC. Friends on the same Wi-Fi connect straight to it. With e4mc they connect through e4mc's service, which then sees your and their network addresses. An invite code holds your server's address, so give it only to people you trust."),
    ("Friends", "Off until you turn it on in Play with friends. Overgrove's friends service then keeps your player name, your list of friends, when you were last online, which Minecraft version and loader you play, and invites for 30 minutes. Only friends you said yes to see it, and people with your friend code can ask you. Turning it off deletes everything there. What you don't use for 180 days is deleted too. The service runs at Cloudflare, which sees your network address."),
    ("Worlds you host in turns", "These lie in a folder you choose, such as OneDrive. Everyone with that folder has the whole world and sees the player names of those who hosted it. Overgrove itself sends nothing."),
    ("Discord", "Discord on this PC can show when you are in Overgrove, customizing, or in-game, along with your optional @username. Turn it off under Overgrove."),
    ("Bug reports", "Nothing is sent by itself. A report opens in your browser with your Windows name, keys and network addresses taken out, and you decide whether to post it. Sharing a log uploads it to mclo.gs, cleaned in the same way, where anyone with the link can read it."),
    ("Leaving", "Uninstalling keeps your worlds. To remove everything, uninstall and then delete Overgrove's folder."),
];

impl App {
    pub(super) fn microsoft(&self) -> Option<String> {
        self.accounts.current().filter(|_| self.accounts.full()).map(|a| a.id.clone())
    }
    pub(super) fn sign_in(&mut self) {
        self.signin = Some(SignIn::start(&self.store.root, config::MICROSOFT_APP));
    }
    /// Called each tick: opens the browser once, and notices when sign-in is over.
    pub(super) fn watch_signin(&mut self) {
        let Some(s) = &self.signin else { return };
        match s.status() {
            SignInStatus::Done(a) => {
                self.signin = None;
                self.accounts = Accounts::open(&self.store.root);
                self.capes = None;
                self.say(tf!("Signed in as {0}.", a.name));
            }
            SignInStatus::Failed(e) => {
                self.signin = None;
                if e != "Cancelled" {
                    self.say(e);
                }
            }
            _ => {}
        }
    }

    pub(super) fn settings_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, end: f32) {
        let mut bx = x - 4.0;
        for (p, n) in [(Part::Game, "Game"), (Part::Look, "Look"), (Part::Island, "Island"), (Part::Overgrove, "Overgrove"), (Part::About, "About")] {
            let bw = u.measure(n, 15.0, true) + 26.0;
            if self.choice(u, n, r(bx, y, bw, 40.0), self.part == p) {
                self.part = p;
                u.scroll_to("settings part", 0.0);
            }
            bx += bw + 4.0;
        }
        let v = r(x - 12.0, y + 54.0, iw + 24.0, end - y - 54.0);
        match self.part {
            Part::Game => self.game_part(u, v),
            Part::Look => self.look_part(u, v),
            Part::Island => self.island_part(u, v),
            Part::Overgrove => self.overgrove_part(u, v),
            Part::About => self.about_part(u, v),
        }
    }
    pub(super) fn accounts_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, end: f32) {
        self.accounts_part(u, r(x - 12.0, y, iw + 24.0, end - y));
    }
    fn game_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let tall = u.last_height("settings game");
        let off = u.scroll("settings part", v, tall);
        u.clip_to(Some(v));
        let (x, iw) = (v.x + 12.0, v.w - 34.0);
        let mut y = v.y - off;
        u.text("Memory for Minecraft", x, y + 6.0, iw - 180.0, 15.0, true, t.ink);
        u.text(&tf!("This PC has {0} GB. Big modpacks need more", format_args!("{:.0}", win::memory() as f32 / 1024.0)), x, y + 27.0, iw - 180.0, 13.0, false, t.soft);
        let m = self.store.settings.memory_mb;
        let most = win::memory().saturating_sub(2048).max(2048);
        if u.button("less", r(x + iw - 172.0, y + 4.0, 42.0, 42.0), Kind::Quiet, Some("minus"), "", "Less memory", m > 1024) {
            self.store.settings.memory_mb = m - 512;
            self.save();
        }
        u.centred(&format!("{:.1} GB", m as f32 / 1024.0), r(x + iw - 130.0, y + 4.0, 88.0, 42.0), 15.0, true, t.ink);
        if u.button("more", r(x + iw - 42.0, y + 4.0, 42.0, 42.0), Kind::Quiet, Some("plus"), "", "More memory", m + 512 <= most) {
            self.store.settings.memory_mb = m + 512;
            self.save();
        }
        y += 62.0;

        u.text("Default Java arguments", x, y, iw, 15.0, true, t.ink);
        u.text("Used when an instance has no custom arguments", x, y + 20.0, iw, 13.0, false, t.soft);
        let mut jvm = std::mem::take(&mut self.default_jvm);
        let enter = u.field("default jvm", r(x, y + 42.0, iw, 44.0), &mut jvm, "e.g. -XX:+UseG1GC", None);
        if enter || jvm.text.trim() != self.store.settings.default_jvm_args {
            self.store.settings.default_jvm_args = jvm.text.trim().into();
            self.save();
        }
        self.default_jvm = jvm;
        y += 98.0;

        u.text("While you play", x, y + 4.0, iw, 15.0, true, t.ink);
        let mut bx = x;
        for (val, label) in [("keep", "Stay open"), ("minimize", "Minimize"), ("tray", "Only in the tray")] {
            let bw = u.measure(label, 15.0, true) + 28.0;
            if self.choice(u, label, r(bx, y + 28.0, bw, 38.0), self.store.settings.after_launch == val) {
                self.store.settings.after_launch = val.into();
                self.save();
            }
            bx += bw + 8.0;
        }
        let more = match self.store.settings.after_launch.as_str() {
            "tray" => "The window closes, an icon waits by the clock, and Overgrove comes back when you quit the game",
            "minimize" => "The window goes to the taskbar once the game opens",
            _ => "The window stays behind the game and stops drawing",
        };
        y += 74.0 + u.block(more, x, y + 72.0, iw, 13.0, false, t.soft) + 16.0;

        let s = self.store.settings.clone();
        y = self.switches(u, v, y, &[
            ("default fullscreen", "Start Minecraft in full screen", "Applies unless an instance sets its own", s.default_fullscreen),
            ("skin in game", "Show my skin in Minecraft", "Without a sign-in, only you see it", s.skin_in_game),
            ("scan mods", "Check new mods for malware", "Can't promise that a mod is safe", s.scan_mods),
        ]);
        u.clip_to(None);
        u.set_height("settings game", y - v.y + off);
    }
    fn look_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let tall = u.last_height("settings look");
        let off = u.scroll("settings part", v, tall);
        u.clip_to(Some(v));
        let (x, iw) = (v.x + 12.0, v.w - 34.0);
        let mut y = v.y - off;

        u.text("Theme", x, y + 4.0, iw, 15.0, true, t.ink);
        let mut bx = x;
        for (val, label) in [("auto", "Auto (follow sky)"), ("light", "Light"), ("dark", "Dark")] {
            let bw = u.measure(label, 14.0, true) + 28.0;
            if self.choice(u, label, r(bx, y + 28.0, bw, 38.0), self.party().is_none() && self.store.settings.theme_mode == val) {
                self.store.settings.theme_mode = val.into();
                self.store.settings.party = false;
                self.save();
            }
            bx += bw + 8.0;
        }
        // Only while there is a New Year look. The theme from before it is kept.
        if let Some(look) = App::party_today() {
            let label = if look == crate::party::Look::Gold { "2027" } else { "Lunar New Year" };
            let bw = u.measure(label, 14.0, true) + 28.0;
            if self.choice(u, label, r(bx, y + 28.0, bw, 38.0), self.store.settings.party) {
                self.store.settings.party = true;
                self.store.settings.party_offered = look.key().into();
                self.save();
            }
        }
        y += 80.0;

        u.text("Text size", x, y + 4.0, iw, 15.0, true, t.ink);
        let mut bx = x;
        for (val, label) in [("tiny", "Very small"), ("small", "Small"), ("normal", "Normal"), ("large", "Large"), ("huge", "Very large")] {
            let bw = u.measure(label, 15.0, true) + 24.0;
            if self.choice(u, label, r(bx, y + 28.0, bw, 38.0), self.store.settings.text_size == val) {
                self.store.settings.text_size = val.into();
                self.save();
            }
            bx += bw + 4.0;
        }
        y += 80.0;

        if self.party().is_some() {
            u.text("Accent colour", x, y + 4.0, iw, 15.0, true, t.ink);
            u.text("The New Year theme brings its own", x, y + 26.0, iw, 13.5, false, t.soft);
            y += 62.0;
        } else {
            u.text("Accent colour", x, y + 4.0, iw, 15.0, true, t.ink);
            let mut ax = x;
            let own = self.accent.rgb();
            let custom = format!("#{}", self.accent.code());
            for (val, label, swatch) in [
                ("forest", "Forest", hex(0x1E7A3E)),
                ("ocean", "Ocean", hex(0x1D6FD8)),
                ("cherry", "Cherry", hex(0xC93B76)),
                ("amber", "Amber", hex(0xC47A14)),
                ("violet", "Violet", hex(0x6D45C7)),
                (&custom, "Custom", hex(u32::from_be_bytes([0, own[0], own[1], own[2]]))),
            ] {
                let bw = u.measure(label, 14.0, true) + 42.0;
                if ax + bw > x + iw + 6.0 {
                    ax = x;
                    y += 42.0;
                }
                let b = r(ax, y + 28.0, bw, 38.0);
                let on = self.store.settings.accent == val;
                let k = id(&format!("accent {label}"));
                let (hover, _, chosen) = u.hit(k, b);
                if on || hover {
                    u.fill(b, 12.0, t.sunk);
                }
                u.fill(r(b.x + 12.0, b.y + 13.0, 12.0, 12.0), 6.0, swatch);
                u.text(label, b.x + 30.0, b.y + 10.0, bw - 34.0, 14.0, on, if on { t.ink } else { t.soft });
                u.focus_ring(k, b, 12.0);
                if chosen {
                    self.store.settings.accent = val.into();
                    self.save();
                }
                ax += bw + 6.0;
            }
            y += 80.0;
            if self.store.settings.accent.starts_with('#') {
                let was = self.accent.held();
                let changed = self.accent.show(u, r(x, y, iw, 120.0));
                if changed {
                    self.store.settings.accent = format!("#{}", self.accent.code());
                }
                // Not on every step of a drag.
                if (changed || was) && !self.accent.held() {
                    self.save();
                }
                y += 212.0;
            }
        }

        y = self.language(u, x, y, iw);
        let s = self.store.settings.clone();
        y = self.switches(u, v, y, &[
            ("borderless", "Borderless window", if s.borderless { "Overgrove's own buttons, in the top row" } else { "The title bar of Windows" }, s.borderless),
            ("recent worlds", "Recent worlds on Home", "Quick-play cards for your latest worlds", s.show_recent_worlds),
            ("compact instances", "Compact instance list", "Fit more instances on screen at once", s.compact_instances),
        ]);
        u.clip_to(None);
        u.set_height("settings look", y - v.y + off);
    }
    fn language(&mut self, u: &mut Ui, x: f32, mut y: f32, iw: f32) -> f32 {
        let t = u.theme;
        u.text("Language", x, y + 4.0, iw, 15.0, true, t.ink);
        let offered = crate::lang::offered();
        let mut all = vec![("", "Follow Windows"), ("en", "English")];
        all.extend(offered.iter().map(|(c, l)| (c.as_str(), l.name.as_str())));
        let mut bx = x;
        for (code, name) in all {
            let bw = u.measure(name, 14.0, true) + 28.0;
            if bx + bw > x + iw + 6.0 {
                bx = x;
                y += 42.0;
            }
            if self.choice(u, name, r(bx, y + 28.0, bw, 38.0), self.store.settings.language == code) {
                self.store.settings.language = code.into();
                self.save();
                self.apply_language();
            }
            bx += bw + 8.0;
        }
        y += 74.0;
        if let Some(l) = crate::lang::code(&self.store.settings.language).and_then(|c| offered.get(&c)) {
            u.text(&tf!("{0}% of this translation is checked by people", l.checked), x, y, iw, 13.5, false, t.soft);
            y += 24.0;
        }
        let bw = u.button_width("Help translate", false, false);
        if u.button("help translate", r(x, y, bw, 38.0), Kind::Ghost, None, "Help translate", "", !config::REPOSITORY.is_empty()) {
            win::browse(&format!("https://github.com/{}/blob/main/TRANSLATING.md", config::REPOSITORY));
        }
        y + 54.0
    }
    fn switches(&mut self, u: &mut Ui, v: Rect, mut y: f32, all: &[(&str, &str, &str, bool)]) -> f32 {
        for &(key, words, more, on) in all {
            if u.switch(key, r(v.x, y, v.w - 10.0, 56.0), words, more, on) {
                let s = &mut self.store.settings;
                *match key {
                    "default fullscreen" => &mut s.default_fullscreen,
                    "skin in game" => &mut s.skin_in_game,
                    "scan mods" => &mut s.scan_mods,
                    "borderless" => &mut s.borderless,
                    "recent worlds" => &mut s.show_recent_worlds,
                    "compact instances" => &mut s.compact_instances,
                    "motion" => &mut s.motion,
                    "weather" => &mut s.weather,
                    "animals" => &mut s.animals,
                    "trophies" => &mut s.trophies,
                    "growth" => &mut s.growth,
                    "seasons" => &mut s.seasons,
                    "performance" => &mut s.performance,
                    "gpu accel" => &mut s.gpu_acceleration,
                    "updates on" => &mut s.updates,
                    "beta" => &mut s.beta,
                    _ => unreachable!("{key} has no setting"),
                } = !on;
                self.save();
            }
            y += 58.0;
        }
        y
    }
    fn island_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let tall = u.last_height("settings island");
        let off = u.scroll("settings part", v, tall);
        u.clip_to(Some(v));
        let (x, iw) = (v.x + 12.0, v.w - 34.0);
        let mut y = v.y - off;
        if self.party().is_some() {
            u.text("Sky time of day", x, y + 4.0, iw, 15.0, true, t.ink);
            u.text("Always evening with the New Year theme", x, y + 26.0, iw, 13.5, false, t.soft);
            y += 62.0;
        } else {
            u.text("Sky time of day", x, y + 4.0, iw, 15.0, true, t.ink);
            let mut tx = x;
            for (val, label) in [("live", "Live clock"), ("day", "Day"), ("sunset", "Sunset"), ("night", "Night")] {
                let bw = u.measure(label, 14.0, true) + 28.0;
                if self.choice(u, label, r(tx, y + 28.0, bw, 38.0), self.store.settings.time_of_day == val) {
                    self.store.settings.time_of_day = val.into();
                    self.save();
                }
                tx += bw + 8.0;
            }
            y += 82.0;
        }

        let s = self.store.settings.clone();
        y = self.switches(u, v, y, &[
            ("motion", "Motion", if s.motion { "The world moves" } else { "Everything holds still" }, s.motion),
            ("weather", "Weather", if s.motion { "Snow, rain and falling petals, by island and time of year" } else { "Needs Motion" }, s.weather),
            ("animals", "Animals", "A few of Minecraft's animals live on your island", s.animals),
            ("trophies", "Trophies", "Things you have done stand on your island", s.trophies),
        ]);
        let next = if s.growth { self.growth_line() } else { "Hours of play add small things to the island".into() };
        y = self.switches(u, v, y, &[
            ("growth", "Island grows with you", &next, s.growth),
            ("seasons", "Follow the seasons", "Blossom, autumn leaves, snow and holidays, by the date", s.seasons),
        ]);
        if s.seasons {
            u.text("Where you live", x, y + 4.0, iw, 15.0, true, t.ink);
            let mut tx = x;
            for (val, label) in [("", "Auto (from Windows)"), ("north", "Northern half"), ("south", "Southern half")] {
                let bw = u.measure(label, 14.0, true) + 28.0;
                if self.choice(u, label, r(tx, y + 28.0, bw, 38.0), self.store.settings.hemisphere == val) {
                    self.store.settings.hemisphere = val.into();
                    self.save();
                }
                tx += bw + 8.0;
            }
            y += 80.0;
        }
        u.clip_to(None);
        u.set_height("settings island", y - v.y + off);
    }
    fn overgrove_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let tall = u.last_height("settings overgrove");
        let off = u.scroll("settings part", v, tall);
        u.clip_to(Some(v));
        let (x, iw) = (v.x + 12.0, v.w - 34.0);
        let mut y = v.y - off;
        let s = self.store.settings.clone();
        y = self.switches(u, v, y, &[
            ("performance", "Performance mode", if s.performance { "No island. Overgrove uses next to nothing while you leave it alone" } else { "Turn on to hide the island and use less of this PC" }, s.performance),
            ("gpu accel", "Use the graphics card", if s.gpu_acceleration { "Turn off only if Overgrove looks broken" } else { "The processor draws everything, which is slower" }, s.gpu_acceleration),
            ("updates on", "Look for updates to Overgrove", "Once each time it opens", s.updates),
            ("beta", "Get beta versions", "New things early, with more bugs.", s.beta),
        ]);
        if s.beta != self.store.settings.beta {
            self.newer = self.newer.take().filter(|n| !s.beta || !update::is_beta(&n.version));
            self.look_for_update(false);
        }
        y = self.cloud_settings(u, x, y, iw);
        y = self.proxy_rows(u, x, y, iw);
        if !config::DISCORD_APP.is_empty() {
            u.text("Show in Discord", x, y + 10.0, iw, 15.0, true, t.ink);
            let mut bx = x;
            for (label, on, name) in [("Nothing", false, false), ("What I'm doing", true, false), ("With my name", true, true)] {
                let bw = u.measure(label, 15.0, true) + 28.0;
                if self.choice(u, label, r(bx, y + 36.0, bw, 38.0), s.discord == on && (!on || s.discord_username == name)) {
                    (self.store.settings.discord, self.store.settings.discord_username) = (on, name);
                    self.save();
                }
                bx += bw + 8.0;
            }
            y += 86.0;
        }
        if u.button("data", r(x, y + 6.0, 180.0, 42.0), Kind::Quiet, Some("folder"), "Overgrove's files", "", true) {
            win::open(&self.store.root);
        }
        y += 58.0;
        u.clip_to(None);
        u.set_height("settings overgrove", y - v.y + off);
    }
    fn proxy_rows(&mut self, u: &mut Ui, x: f32, mut y: f32, iw: f32) -> f32 {
        let t = u.theme;
        u.text("Proxy", x, y + 10.0, iw, 15.0, true, t.ink);
        y += 32.0;
        y += u.block("For Overgrove's own downloads, updates and sign-in. Playing on servers doesn't go through it.", x, y, iw, 13.0, false, t.soft) + 8.0;
        let mut now = self.store.settings.proxy.clone();
        let mut bx = x;
        for (mode, label) in [("", "Off"), ("windows", "Windows' own"), ("address", "Address")] {
            let bw = u.measure(label, 15.0, true) + 28.0;
            if self.choice(u, label, r(bx, y, bw, 38.0), now.mode == mode) {
                now.mode = mode.into();
            }
            bx += bw + 8.0;
        }
        y += 46.0;
        let mut form = std::mem::take(&mut self.proxy_form);
        if now.mode == "address" {
            if !form.filled {
                form.filled = true;
                form.address.set(&now.address);
                form.user.set(&now.user);
                form.password.secret = true;
            }
            u.field("proxy address", r(x, y, iw, 44.0), &mut form.address, "Address, such as proxy.school:3128", None);
            now.address = form.address.text.trim().into();
            y += 50.0;
            let half = (iw - 8.0) / 2.0;
            u.field("proxy user", r(x, y, half, 44.0), &mut form.user, "Name (optional)", None);
            now.user = form.user.text.trim().into();
            let typed = form.password.text.clone();
            let hint = if now.password.is_empty() { "Password (optional)" } else { "Password saved" };
            u.field("proxy password", r(x + half + 8.0, y, half, 44.0), &mut form.password, hint, None);
            if form.password.text != typed {
                match overgrove_core::proxy::seal(&form.password.text) {
                    Some(sealed) => now.password = sealed,
                    None => self.say("Windows couldn't encrypt the password."),
                }
            }
            // A password belongs to a name.
            if now.user.is_empty() && !self.store.settings.proxy.user.is_empty() {
                now.password.clear();
                form.password.set("");
            }
            y += 50.0;
        }
        if now != self.store.settings.proxy {
            overgrove_core::proxy::set(&now);
            self.store.settings.proxy = now;
            form.result = None;
            self.save();
        }
        if !self.store.settings.proxy.mode.is_empty() {
            let bw = u.button_width("Test", false, false);
            let test = u.button("test proxy", r(x, y, bw, 40.0), Kind::Quiet, None, "Test", "", !form.testing);
            let (words, colour) = match &form.result {
                _ if form.testing => ("Testing", t.soft),
                Some(Ok(())) => ("The connection works.", t.ink),
                Some(Err(e)) => (e.as_str(), t.bad),
                None => ("", t.soft),
            };
            let h = u.block(words, x + bw + 12.0, y + 11.0, iw - bw - 12.0, 14.0, false, colour);
            if test {
                (form.testing, form.result) = (true, None);
                self.later(overgrove_core::proxy::test, |a, r| (a.proxy_form.testing, a.proxy_form.result) = (false, Some(r)));
            }
            y += (h + 22.0).max(48.0);
        }
        self.proxy_form = form;
        y
    }
    fn accounts_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let (x, iw) = (v.x + 12.0, v.w - 24.0);
        let mut y = v.y;
        if let Some(s) = self.signin.as_ref().map(|s| s.status()) {
            match s {
                SignInStatus::Waiting { url, code } => {
                    y += u.block("Type this code on Microsoft's page. Overgrove never sees your password.", x, y + 4.0, iw, 15.0, false, t.ink) + 20.0;
                    let cb = r(x, y, iw, 76.0);
                    let k = id("auth code box");
                    let (hover, _, chosen) = u.hit(k, cb);
                    u.fill(cb, 18.0, if hover { t.hover } else { t.sunk });
                    u.centred(&code, cb, 32.0, true, t.ink);
                    u.named(k, &tf!("Copy sign-in code {0}", code));
                    u.focus_ring(k, cb, 18.0);
                    if hover {
                        u.tip(cb, "Click to copy code");
                    }
                    if chosen {
                        win::copy(&code);
                        self.say(tf!("Copied {0} to clipboard.", code));
                    }
                    y += 90.0;
                    let half = (iw - 8.0) / 2.0;
                    if u.button("copy code", r(x, y, half, 46.0), Kind::Primary, None, "Copy and open page", "", true) {
                        win::copy(&code);
                        win::browse(&url);
                    }
                    if u.button("cancel sign", r(x + half + 8.0, y, half, 46.0), Kind::Quiet, None, "Cancel", "", true) {
                        self.signin.as_ref().unwrap().cancel();
                        self.signin = None;
                    }
                }
                SignInStatus::Working(w) => u.text(&w, x, y + 6.0, iw, 15.0, false, t.soft),
                _ => {}
            }
            return;
        }
        let tall = u.last_height("accounts");
        let off = u.scroll("accounts", v, tall);
        u.clip_to(Some(v));
        // Room for the scroll bar.
        let iw = iw - if tall > v.h { 10.0 } else { 0.0 };
        y -= off;
        for a in self.accounts.list.clone() {
            let b = r(v.x, y, iw + 24.0, 60.0);
            let on = self.accounts.selected == a.id;
            let k = id(&a.id);
            let (hover, _, chosen) = u.hit(k, r(b.x, b.y, b.w - 54.0, b.h));
            if on || hover {
                u.fill(b, 16.0, t.sunk);
            }
            u.state(k, on);
            u.icon(if on { "check" } else { "user" }, x, y + 20.0, 20.0, if on { t.leaf_ink } else { t.soft });
            u.text(&a.name, x + 32.0, y + 12.0, iw - 90.0, 15.0, true, t.ink);
            u.text(if a.kind == AccountKind::Microsoft { "Microsoft account" } else { OFFLINE }, x + 32.0, y + 33.0, iw - 90.0, 13.0, false, t.soft);
            u.focus_ring(k, b.grow(-2.0), 14.0);
            if chosen {
                if let Err(e) = self.accounts.select(&a.id) {
                    self.say(e);
                }
                self.capes = None;
            }
            if u.button(&format!("forget {}", a.id), r(b.x + b.w - 50.0, y + 9.0, 42.0, 42.0), Kind::Ghost, Some("trash"), "", &tf!("Remove {0}", a.name), true) {
                if let Err(e) = self.accounts.remove(&a.id) {
                    self.say(e);
                }
                self.capes = None;
            }
            y += 64.0;
        }
        let ready = !config::MICROSOFT_APP.is_empty();
        let owns = self.accounts.owns_game();
        if !ready {
            y += u.block("This copy of Overgrove can't sign in. It may be a fork that Microsoft and Mojang haven't approved. The official one is at github.com/zourfr/overgrove. Here, Minecraft starts in its demo mode.", x, y + 4.0, iw, 15.0, false, t.ink) + 20.0;
        } else if self.accounts.list.is_empty() {
            y += u.block("Sign in with the Microsoft account that owns Minecraft to play the full game. Without one, Minecraft starts in its demo mode.", x, y + 4.0, iw, 15.0, false, t.ink) + 20.0;
        }
        if u.button("add microsoft", r(x, y + 4.0, iw, 48.0), if owns { Kind::Quiet } else { Kind::Primary }, Some("plus"), "Add a Microsoft account", "", ready) {
            self.sign_in();
        }
        y += 72.0;
        u.text("Offline profile", x, y, iw, 15.0, true, t.ink);
        let more = if owns { "A name to play with when there's no internet, or in worlds that allow it." } else { "For people who own Minecraft. Add the Microsoft account that owns it first." };
        y += 22.0 + u.block(more, x, y + 21.0, iw, 13.0, false, t.soft) + 10.0;
        let outer = (u.live, u.alpha);
        if !owns {
            (u.live, u.alpha) = (false, u.alpha * 0.45);
        }
        let enter = u.field("offline name", r(x, y, iw - 92.0, 46.0), &mut self.offline, "Player name", None);
        if u.button("add offline", r(x + iw - 84.0, y, 84.0, 46.0), Kind::Quiet, None, "Add", "", owns && self.offline.text.trim().len() >= 3) || enter && owns {
            match self.accounts.add_offline(&self.offline.text) {
                Ok(_) => self.offline.set(""),
                Err(e) => self.say(e),
            }
        }
        (u.live, u.alpha) = outer;
        u.clip_to(None);
        u.set_height("accounts", y + 58.0 - v.y + off);
    }
    fn about_part(&mut self, u: &mut Ui, v: Rect) {
        let t = u.theme;
        let tall = u.last_height("settings about");
        let off = u.scroll("settings part", v, tall);
        u.clip_to(Some(v));
        let (x, iw) = (v.x + 12.0, v.w - 34.0);
        let mut y = v.y + 4.0 - off;
        u.icon("mark", x, y, 44.0, t.ink);
        u.text("Overgrove", x + 58.0, y + 1.0, iw, 20.0, true, t.ink);
        u.text(&tf!("Version {0}", config::VERSION), x + 58.0, y + 26.0, iw, 14.0, false, t.soft);
        y += 66.0;
        let public = !config::REPOSITORY.is_empty();
        match self.newer.clone() {
            Some(n) => {
                if u.button("update now", r(x, y, iw, 48.0), Kind::Primary, Some("sync"), &tf!("Update to {0}", update::label(&n.version)), "", !self.busy("update")) {
                    self.update_now(n);
                }
            }
            None => {
                if u.button("check now", r(x, y, iw, 48.0), Kind::Quiet, Some("sync"), "Look for an update", "", public) {
                    self.look_for_update(true);
                }
            }
        }
        y += 58.0;
        let half = (iw - 8.0) / 2.0;
        if u.button("report bug", r(x, y, half, 46.0), Kind::Quiet, Some("edit"), "Report a bug", "", true) {
            self.report(None);
        }
        if u.button("source", r(x + half + 8.0, y, half, 46.0), Kind::Quiet, None, "Source code", "", public) {
            win::browse(&format!("https://github.com/{}", config::REPOSITORY));
        }
        y += 54.0;
        if u.button("whats new", r(x, y, half, 46.0), Kind::Quiet, Some("news"), "What's new", "", true) {
            self.open(Sheet::News);
        }
        if u.button("start tour", r(x + half + 8.0, y, half, 46.0), Kind::Quiet, None, "Take the tour", "", true) {
            self.start_tour();
        }
        y += 66.0;
        for (head, words) in PRIVACY {
            u.text(head, x, y, iw, 15.0, true, t.ink);
            y += 24.0 + u.block(words, x, y + 22.0, iw, 14.0, false, t.soft) + 16.0;
        }
        let people = crate::lang::people();
        if !people.is_empty() {
            u.text("Translated by", x, y, iw, 15.0, true, t.ink);
            y += 24.0 + u.block(&people.join(", "), x, y + 22.0, iw, 14.0, false, t.soft) + 16.0;
        }
        y += u.block("Open source under the GNU GPL, version 3. The Inter typeface is under the SIL Open Font License. Forge is made by LexManos, who takes support at patreon.com/LexManos.\n\nNot an official Minecraft product. Not approved by or associated with Mojang or Microsoft. Minecraft's textures are Mojang's and come from Mojang's own files.", x, y, iw, 13.0, false, t.soft) + 12.0;
        u.clip_to(None);
        u.set_height("settings about", y - v.y + off);
    }

    pub(super) fn report(&mut self, crash: Option<String>) {
        let log = match crash {
            Some(c) => c,
            None => self.current().and_then(|i| std::fs::read(self.store.log_path(&i.id)).ok()).map_or(String::new(), |b| String::from_utf8_lossy(&b[b.len().saturating_sub(40_000)..]).into_owned()),
        };
        self.report_log = log;
        self.with_log = true;
        self.what.set("");
        self.open(Sheet::Report);
    }
    pub(super) fn report_sheet(&mut self, u: &mut Ui, x: f32, y: f32, iw: f32, foot: f32) {
        let t = u.theme;
        u.field("what", r(x, y, iw, 46.0), &mut self.what, "What went wrong?", None);
        if u.switch("with log", r(x - 12.0, y + 56.0, iw + 24.0, 46.0), "Include the end of the log", "", self.with_log) {
            self.with_log ^= true;
        }
        let about = self.current().map_or("No instance chosen".into(), |i| tf!("{0}, {1} mods", describe(i), self.items.len()));
        let body = report::write(&self.what.text, &about, if self.with_log { &self.report_log } else { "" });
        let v = r(x, y + 112.0, iw, foot - y - 128.0);
        u.fill(v, 14.0, t.sunk);
        let inner = r(v.x + 14.0, v.y + 10.0, v.w - 20.0, v.h - 20.0);
        let bh = u.block_height(&body, inner.w - 12.0, 13.0, false);
        let off = u.scroll("report text", inner, bh);
        u.clip_to(Some(inner));
        u.block(&body, inner.x, inner.y - off, inner.w - 12.0, 13.0, false, t.ink);
        u.clip_to(None);
        let public = !config::REPOSITORY.is_empty();
        if u.button("send report", r(x, foot, iw, 48.0), Kind::Primary, None, if public { "Open on GitHub" } else { "Copy the report" }, "", !self.what.text.trim().is_empty()) {
            match report::address(&self.what.text, &body) {
                Some(a) => win::browse(&a),
                None => {
                    win::copy(&body);
                    self.say("Copied. Overgrove's GitHub page isn't public yet, so keep it until then.");
                }
            }
            self.sheet = None;
        }
    }

    pub(super) fn look_for_update(&mut self, asked: bool) {
        let beta = self.store.settings.beta;
        self.later(move || update::look(beta), move |a, r| match r {
            Ok(Some(n)) => {
                if !asked {
                    a.say(tf!("Overgrove v{0} is ready. Click Update in the top bar to install it.", update::label(&n.version)));
                }
                a.newer = Some(n);
            }
            Ok(None) if asked => a.say("This is the newest Overgrove."),
            Err(e) if asked => a.say(e),
            _ => {}
        });
    }
    pub(super) fn update_now(&mut self, n: update::Newer) {
        if self.launch.is_some() || !self.background_runs.is_empty() {
            self.say("Close the game first, then update.");
            return;
        }
        if self.hosting_holds_update() {
            return;
        }
        let dir = self.store.root.join("cache");
        self.job("update", &format!("Overgrove {}", update::label(&n.version)), move |tick| update::fetch(&n, &dir, tick), |a, file| {
            // A game may have been started while it downloaded: restarting now would cut it off.
            if a.launch.is_some() || !a.background_runs.is_empty() {
                a.say("The update is downloaded. Close the game, then press Update again.");
                return;
            }
            if a.hosting_holds_update() {
                return;
            }
            match update::swap(&file) {
                Ok(()) => a.quit = true,
                Err(e) => a.say(e),
            }
        });
    }
}

/// The proxy's boxes as they are being typed in.
#[derive(Default)]
pub struct ProxyForm {
    filled: bool,
    address: Field,
    user: Field,
    password: Field,
    result: Option<Result<(), String>>,
    testing: bool,
}
