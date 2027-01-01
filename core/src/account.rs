//! Accounts and sign-in.
//!
//! The full game is only for people who own it. A Microsoft account counts as owning it when
//! its token record exists: a file kept for this user alone, written only after Mojang's
//! services confirmed ownership. On Windows it is encrypted (DPAPI); on Linux the file is
//! readable by its owner only. `accounts.json` alone proves nothing.

use crate::{
    launch::Player,
    net::{self, lock},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Windows encrypts or decrypts `data` for the current user only. Linux has no store of its
/// own for secrets, so the bytes pass through unchanged and the file carrying them is made
/// private instead (`write_record`).
#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Option<Vec<u8>> {
    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
    };
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len()).ok()?, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if protect {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Some(bytes)
    }
}
#[cfg(not(windows))]
fn dpapi(data: &[u8], _protect: bool) -> Option<Vec<u8>> {
    Some(data.to_vec())
}

const LOGIN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";
/// Offline profiles are for a few names, not for everyone who asks.
const MOST_OFFLINE: usize = 10;
pub(crate) const SERVICES: &str = "https://api.minecraftservices.com";

/// Only this crate can make one, so a full-game `Player` can only come from [`Accounts::player`].
#[derive(Clone)]
pub struct Proof(pub(crate) ());

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum AccountKind {
    Microsoft,
    Offline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    /// UUID without dashes.
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
}

/// What is kept encrypted. No Debug: it holds tokens.
#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    name: String,
    client_id: String,
    refresh: String,
    token: String,
    /// Unix seconds.
    expires: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn record_path(root: &Path, id: &str) -> Option<PathBuf> {
    let plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit());
    plain.then(|| root.join("accounts").join(format!("{id}.dat")))
}

fn read_record(root: &Path, id: &str) -> Option<Record> {
    let bytes = dpapi(&fs::read(record_path(root, id)?).ok()?, false)?;
    let r: Record = serde_json::from_slice(&bytes).ok()?;
    (r.id == id).then_some(r)
}

fn write_record(root: &Path, r: &Record) -> Result<(), String> {
    let fail = |why: &str| format!("Couldn't save the sign-in: {why}");
    let path = record_path(root, &r.id).ok_or_else(|| fail("the account id is odd."))?;
    let plain = serde_json::to_vec(r).map_err(|e| fail(&e.to_string()))?;
    let secret = dpapi(&plain, true).ok_or_else(|| fail("it couldn't be kept private."))?;
    let tmp = path.with_extension("tmp");
    let write = |at: &Path| -> std::io::Result<()> {
        #[cfg(not(windows))]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            // No encryption, so no reading either: only the owner may open this file.
            std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(at)?.write_all(&secret)?;
            Ok(())
        }
        #[cfg(windows)]
        fs::write(at, &secret)
    };
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|_| write(&tmp))
        .and_then(|_| fs::rename(&tmp, &path))
        .map_err(|e| fail(&e.to_string()))
}

/// Overwrites the tokens before deleting the file.
fn wipe(root: &Path, id: &str) -> Result<(), String> {
    let Some(path) = record_path(root, id).filter(|p| p.is_file()) else { return Ok(()) };
    let len = fs::metadata(&path).map_or(0, |m| m.len());
    let _ = fs::write(&path, vec![0; len as usize]);
    fs::remove_file(&path).map_err(|e| format!("Couldn't delete the saved sign-in {}: {e}", path.display()))
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    list: Vec<Account>,
    selected: String,
}

pub struct Accounts {
    pub list: Vec<Account>,
    pub selected: String,
    root: PathBuf,
    full: bool,
}

impl Accounts {
    pub fn open(root: &Path) -> Accounts {
        let saved: Saved = fs::read(root.join("accounts.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let mut a = Accounts { list: saved.list, selected: saved.selected, root: root.into(), full: false };
        a.look();
        a
    }

    fn look(&mut self) {
        self.full = self.current().is_some_and(|a| a.kind == AccountKind::Microsoft && read_record(&self.root, &a.id).is_some());
    }
    /// The one question behind every lock: is a Microsoft account that owns Minecraft chosen now?
    /// Offline profiles, and nobody at all, get the same answer.
    pub fn full(&self) -> bool {
        self.full
    }

    /// Sign-in runs on its own thread, so look at the file again before changing it.
    fn reload(&mut self) {
        *self = Accounts::open(&self.root);
    }

    fn save(&mut self) -> Result<(), String> {
        self.look();
        let path = self.root.join("accounts.json");
        let tmp = path.with_extension("tmp");
        let saved = Saved { list: self.list.clone(), selected: self.selected.clone() };
        let bytes = serde_json::to_vec_pretty(&saved).map_err(|e| e.to_string())?;
        fs::create_dir_all(&self.root)
            .and_then(|_| fs::write(&tmp, bytes))
            .and_then(|_| fs::rename(&tmp, &path))
            .map_err(|e| format!("Couldn't save your accounts: {e}"))
    }

    fn find(&self, id: &str) -> Result<&Account, String> {
        self.list.iter().find(|a| a.id == id).ok_or_else(|| "That account isn't signed in here any more.".into())
    }

    pub fn select(&mut self, id: &str) -> Result<(), String> {
        self.reload();
        self.find(id)?;
        self.selected = id.into();
        self.save()
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.reload();
        self.find(id)?;
        wipe(&self.root, id)?;
        self.list.retain(|a| a.id != id);
        if self.selected == id {
            self.selected = self.list.first().map_or_else(String::new, |a| a.id.clone());
        }
        self.save()
    }

    pub fn current(&self) -> Option<&Account> {
        self.list.iter().find(|a| a.id == self.selected)
    }

    pub fn owns_game(&self) -> bool {
        self.list.iter().any(|a| a.kind == AccountKind::Microsoft && read_record(&self.root, &a.id).is_some())
    }

    fn require_owner(&self) -> Result<(), String> {
        if self.owns_game() { Ok(()) } else { Err("Add a Microsoft account that owns Minecraft first.".into()) }
    }

    pub fn add_offline(&mut self, name: &str) -> Result<Account, String> {
        self.reload();
        self.require_owner()?;
        // Whoever already has more keeps them all.
        if self.list.iter().filter(|a| a.kind == AccountKind::Offline).count() >= MOST_OFFLINE {
            return Err(format!("You can have up to {MOST_OFFLINE} offline profiles. Remove one to add another."));
        }
        let name = name.trim();
        if !(3..=16).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err("A player name is 3 to 16 letters, numbers or _.".into());
        }
        let id = offline_id(name).ok_or("Windows couldn't make an id for that name.")?;
        if self.list.iter().any(|a| a.id == id) {
            return Err(format!("\"{name}\" is already in your accounts."));
        }
        let account = Account { id, name: name.into(), kind: AccountKind::Offline };
        self.list.push(account.clone());
        self.selected = account.id.clone();
        self.save()?;
        Ok(account)
    }

    /// The only way to get a full-game [`Player`]. May go online to refresh the sign-in.
    pub fn player(&self, id: &str) -> Result<Player, String> {
        let account = self.find(id)?;
        match account.kind {
            AccountKind::Offline => {
                self.require_owner()?;
                Ok(Player::Offline { name: account.name.clone(), uuid: account.id.clone(), proof: Proof(()) })
            }
            AccountKind::Microsoft => {
                let r = session(&self.root, id)?;
                Ok(Player::Account { name: r.name, uuid: r.id, token: r.token, xuid: "0".into(), proof: Proof(()) })
            }
        }
    }
}

/// Java's `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)`, which servers in offline mode use.
fn offline_id(name: &str) -> Option<String> {
    let mut h = net::data_hash::<16>(net::MD5, format!("OfflinePlayer:{name}").as_bytes())?;
    h[6] = h[6] & 0x0f | 0x30; // version 3
    h[8] = h[8] & 0x3f | 0x80;
    Some(net::hex(&h))
}

fn still_valid(root: &Path, mut r: Record) -> Result<Record, String> {
    if r.expires > now() + 300 {
        return Ok(r);
    }
    let form = [("grant_type", "refresh_token"), ("client_id", &r.client_id), ("refresh_token", &r.refresh), ("scope", SCOPE)];
    let (status, body) = match post_form(&format!("{LOGIN}/token"), &form) {
        Ok(answer) => answer,
        // No internet: play with what we have.
        Err(_) => return Ok(r),
    };
    if status >= 500 || status == 429 {
        return Ok(r);
    }
    let (Some(access), Some(refresh)) = (body["access_token"].as_str(), body["refresh_token"].as_str()) else {
        return Err(format!("Your sign-in for {} has expired. Sign in again.", r.name));
    };
    r.refresh = refresh.into();
    match minecraft(access, &|_| Ok(())) {
        Ok(m) => (r.token, r.expires, r.name) = (m.token, m.expires, m.name),
        Err(Failure::Offline(_)) => {}
        Err(Failure::NotOwned(why)) => {
            wipe(root, &r.id)?;
            return Err(why);
        }
        Err(Failure::Other(why)) => return Err(why),
    }
    write_record(root, &r)?;
    Ok(r)
}

fn session(root: &Path, id: &str) -> Result<Record, String> {
    let r = read_record(root, id).ok_or("This account needs signing in again.")?;
    still_valid(root, r)
}

/// A Minecraft token for a signed-in Microsoft account.
pub(crate) fn token(root: &Path, id: &str) -> Result<String, String> {
    let accounts = Accounts::open(root);
    if accounts.find(id)?.kind != AccountKind::Microsoft {
        return Err("Skins and capes can only be changed on a Microsoft account.".into());
    }
    Ok(session(root, id)?.token)
}

/// What Realms wants to know: the session, in the header Minecraft uses for it.
pub(crate) fn realms_cookie(root: &Path, id: &str, mc: &str) -> Result<String, String> {
    let token = token(root, id)?;
    let r = session(root, id)?;
    Ok(format!("sid=token:{token}:{};user={};version={mc}", r.id, r.name))
}

enum Failure {
    Offline(String),
    NotOwned(String),
    Other(String),
}

impl Failure {
    fn text(self) -> String {
        match self {
            Failure::Offline(t) | Failure::NotOwned(t) | Failure::Other(t) => t,
        }
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn post_form(url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let body = form.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&");
    net::api("POST", url, None, Some(("application/x-www-form-urlencoded", body.as_bytes())))
}

fn call(url: &str, bearer: Option<&str>, body: Option<Value>) -> Result<(u16, Value), Failure> {
    let body = body.map(|b| b.to_string());
    let method = if body.is_some() { "POST" } else { "GET" };
    let answer = net::api(method, url, bearer, body.as_ref().map(|b| ("application/json", b.as_bytes()))).map_err(Failure::Offline)?;
    if answer.0 >= 500 || answer.0 == 429 {
        return Err(Failure::Offline("Microsoft's or Mojang's servers are busy. Try again in a few minutes.".into()));
    }
    Ok(answer)
}

/// The reasons Xbox gives for refusing an account.
fn xbox_reason(code: u64) -> String {
    match code {
        2148916227 => "This account is banned from Xbox.".into(),
        2148916233 => "This Microsoft account has no Xbox profile yet. Sign in at xbox.com once to create it, then try again.".into(),
        2148916235 => "Xbox Live isn't available in this account's country.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on the Xbox website first (South Korea).".into(),
        2148916238 => "This is a child's account. An adult has to add it to a Microsoft family first.".into(),
        _ => format!("Xbox refused the sign-in (code {code})."),
    }
}

struct Minecraft {
    id: String,
    name: String,
    token: String,
    expires: u64,
}

/// Microsoft token to Xbox to Minecraft, checking that the game is owned.
fn minecraft(access: &str, step: &dyn Fn(&str) -> Result<(), Failure>) -> Result<Minecraft, Failure> {
    let odd = |what: &str| Failure::Other(format!("{what} gave an answer Overgrove didn't understand. Try again later."));
    step("Signing in to Xbox")?;
    let body = json!({"Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={access}")},
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"});
    let (_, xbl) = call("https://user.auth.xboxlive.com/user/authenticate", None, Some(body))?;
    let (user_token, hash) = (xbl["Token"].as_str(), xbl["DisplayClaims"]["xui"][0]["uhs"].as_str());
    let (user_token, hash) = user_token.zip(hash).ok_or_else(|| odd("Xbox"))?;
    let body = json!({"Properties": {"SandboxId": "RETAIL", "UserTokens": [user_token]},
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT"});
    let (status, xsts) = call("https://xsts.auth.xboxlive.com/xsts/authorize", None, Some(body))?;
    if status == 401 {
        return Err(Failure::Other(xbox_reason(xsts["XErr"].as_u64().unwrap_or(0))));
    }
    let xsts = xsts["Token"].as_str().ok_or_else(|| odd("Xbox"))?;

    step("Signing in to Minecraft")?;
    let body = json!({"identityToken": format!("XBL3.0 x={hash};{xsts}")});
    let (status, login) = call(&format!("{SERVICES}/authentication/login_with_xbox"), None, Some(body))?;
    if status == 403 {
        return Err(Failure::Other("Mojang turned this sign-in down. You may be using a fork of Overgrove that isn't approved, or your connection is having problems. Check your internet, or get the official Overgrove from GitHub.".into()));
    }
    let token = login["access_token"].as_str().ok_or_else(|| odd("Mojang"))?.to_string();
    let expires = now() + login["expires_in"].as_u64().unwrap_or(3600);

    step("Checking that you own Minecraft")?;
    let (status, owned) = call(&format!("{SERVICES}/entitlements/mcstore"), Some(&token), None)?;
    if status != 200 {
        return Err(odd("Mojang"));
    }
    let owns = owned["items"].as_array().is_some_and(|items| {
        items.iter().filter_map(|i| i["name"].as_str()).any(|n| ["game_minecraft", "product_minecraft"].contains(&n) || n.starts_with("product_game_pass"))
    });
    let not_owned = || Failure::NotOwned("This Microsoft account doesn't own Minecraft: Java Edition.".into());
    if !owns {
        return Err(not_owned());
    }
    let (status, profile) = call(&format!("{SERVICES}/minecraft/profile"), Some(&token), None)?;
    if status == 404 {
        return Err(Failure::NotOwned("This account has no Java Edition profile yet. Pick your player name at minecraft.net, then sign in again.".into()));
    }
    let (id, name) = profile["id"].as_str().zip(profile["name"].as_str()).ok_or_else(|| odd("Mojang"))?;
    Ok(Minecraft { id: id.into(), name: name.into(), token, expires })
}

#[derive(Clone, Debug)]
pub enum SignInStatus {
    Waiting { url: String, code: String },
    Working(String),
    Done(Account),
    Failed(String),
}

struct Flow {
    status: Mutex<SignInStatus>,
    cancel: AtomicBool,
}

/// A sign-in running on its own thread. Open [`Accounts`] again once it is `Done`.
pub struct SignIn {
    flow: Arc<Flow>,
}

impl SignIn {
    pub fn start(root: &Path, client_id: &str) -> SignIn {
        let status = SignInStatus::Working("Contacting Microsoft".into());
        let flow = Arc::new(Flow { status: Mutex::new(status), cancel: AtomicBool::new(false) });
        let (root, client_id, f) = (root.to_path_buf(), client_id.trim().to_string(), flow.clone());
        let fail = |f: &Flow, why: String| *lock(&f.status) = SignInStatus::Failed(why);
        if client_id.is_empty() {
            fail(&flow, "Sign-in isn't set up in this version yet.".into());
        } else if let Err(e) = thread::Builder::new().name("overgrove-signin".into()).spawn(move || match device_code(&root, &client_id, &f) {
            Ok(account) => *lock(&f.status) = SignInStatus::Done(account),
            Err(why) => fail(&f, if f.cancel.load(Relaxed) { "Cancelled".into() } else { why }),
        }) {
            fail(&flow, format!("Windows couldn't start the sign-in: {e}"));
        }
        SignIn { flow }
    }

    pub fn status(&self) -> SignInStatus {
        lock(&self.flow.status).clone()
    }

    pub fn cancel(&self) {
        self.flow.cancel.store(true, Relaxed);
    }
}

/// The person types the code on Microsoft's own page; we never see a password.
fn device_code(root: &Path, client_id: &str, flow: &Flow) -> Result<Account, String> {
    let refused = || "Microsoft didn't accept the sign-in request. You may be using a fork of Overgrove that isn't approved, or your connection is having problems. Try again, or get the official Overgrove from GitHub.".to_string();
    let (_, start) = post_form(&format!("{LOGIN}/devicecode"), &[("client_id", client_id), ("scope", SCOPE)])?;
    let (device, code) = start["device_code"].as_str().zip(start["user_code"].as_str()).ok_or_else(refused)?;
    let url = start["verification_uri"].as_str().ok_or_else(refused)?;
    *lock(&flow.status) = SignInStatus::Waiting { url: url.into(), code: code.into() };
    let deadline = Instant::now() + Duration::from_secs(start["expires_in"].as_u64().unwrap_or(900));
    let mut every = start["interval"].as_u64().unwrap_or(5).max(1);
    let answer = loop {
        let next = Instant::now() + Duration::from_secs(every);
        while Instant::now() < next {
            if flow.cancel.load(Relaxed) {
                return Err("Cancelled".into());
            }
            thread::sleep(Duration::from_millis(200));
        }
        if Instant::now() > deadline {
            return Err("The sign-in code expired. Start again.".into());
        }
        let form = [("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", client_id), ("device_code", device)];
        // A dropped connection just means asking again.
        let Ok((_, answer)) = post_form(&format!("{LOGIN}/token"), &form) else { continue };
        match answer["error"].as_str() {
            None => break answer,
            Some("authorization_pending") => {}
            Some("slow_down") => every += 5,
            Some("authorization_declined") => return Err("The sign-in was declined.".into()),
            Some("expired_token") => return Err("The sign-in code expired. Start again.".into()),
            Some(_) => return Err(refused()),
        }
    };
    let (access, refresh) = answer["access_token"].as_str().zip(answer["refresh_token"].as_str()).ok_or_else(refused)?;
    let step = |text: &str| {
        if flow.cancel.load(Relaxed) {
            return Err(Failure::Other("Cancelled".into()));
        }
        *lock(&flow.status) = SignInStatus::Working(text.into());
        Ok(())
    };
    let m = minecraft(access, &step).map_err(Failure::text)?;
    let account = Account { id: m.id.clone(), name: m.name.clone(), kind: AccountKind::Microsoft };
    write_record(root, &Record { id: m.id, name: m.name, client_id: client_id.into(), refresh: refresh.into(), token: m.token, expires: m.expires })?;
    let mut accounts = Accounts::open(root);
    accounts.list.retain(|a| a.id != account.id);
    accounts.list.push(account.clone());
    accounts.selected = account.id.clone();
    accounts.save()?;
    Ok(account)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_play_needs_a_verified_owner() {
        let root = std::env::temp_dir().join(format!("overgrove-accounts-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let id = "0123456789abcdef0123456789abcdef";
        // Editing accounts.json is not enough.
        fs::write(root.join("accounts.json"), format!(r#"{{"list":[{{"id":"{id}","name":"Owner","kind":"Microsoft"}},{{"id":"ab","name":"Sneaky","kind":"Offline"}}],"selected":"{id}"}}"#)).unwrap();
        let mut a = Accounts::open(&root);
        assert!(!a.owns_game());
        assert_eq!(a.add_offline("Friend").unwrap_err(), "Add a Microsoft account that owns Minecraft first.");
        assert!(a.player("ab").is_err() && a.player(id).is_err());
        let record = Record { id: id.into(), name: "Owner".into(), client_id: "c".into(), refresh: "REFRESHSECRET".into(), token: "TOKENSECRET".into(), expires: u64::MAX };
        write_record(&root, &record).unwrap();
        let file = fs::read(record_path(&root, id).unwrap()).unwrap();
        #[cfg(windows)]
        assert!(!file.windows(6).any(|w| w == b"SECRET"), "tokens are encrypted on disk");
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            // No encryption, so the file itself must keep the secret from every other user.
            assert!(record_path(&root, id).unwrap().metadata().unwrap().permissions().mode() & 0o077 == 0, "tokens are private on disk");
        }
        assert!(a.owns_game() && !a.full());
        a.select(id).unwrap();
        assert!(a.full());
        let player = a.player(id).unwrap();
        assert!(!format!("{player:?}").contains("SECRET"));
        let friend = a.add_offline("Friend").unwrap();
        assert!(matches!(a.player(&friend.id).unwrap(), Player::Offline { .. }));
        assert!(!a.full(), "the profile that was just added is the chosen one");
        // Sneaky, Friend and eight more make ten.
        for n in 0..8 {
            a.add_offline(&format!("Friend{n}")).unwrap();
        }
        assert_eq!(a.add_offline("OneMore").unwrap_err(), "You can have up to 10 offline profiles. Remove one to add another.");
        // Someone who had more keeps them, and can still play.
        a.list.push(Account { id: "cd".into(), name: "Eleventh".into(), kind: AccountKind::Offline });
        a.save().unwrap();
        assert!(Accounts::open(&root).list.len() == 12 && a.player("cd").is_ok() && a.add_offline("OneMore").is_err());
        a.remove(id).unwrap();
        assert!(!record_path(&root, id).unwrap().exists() && !a.owns_game());
        assert!(a.player(&friend.id).is_err(), "offline play ends with the owner");
        assert!(SignIn::start(&root, "").flow.status.lock().is_ok_and(|s| matches!(*s, SignInStatus::Failed(_))));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn offline_ids_match_java() {
        assert_eq!(offline_id("Notch").unwrap(), "b50ad385829d3141a2167e7d7539ba7f");
        assert_eq!(encode("a b:c/d"), "a%20b%3Ac%2Fd");
    }
}
