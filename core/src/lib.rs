//! Overgrove's launching engine: instances, downloads, Java, the game process and server pings.
//! Every failure comes back as a plain-English message a player can act on.

mod account;
pub mod bedrock;
pub mod cloud;
mod copy;
mod discord;
mod dress;
mod host;
mod java;
mod kinds;
mod launch;
mod loaders;
mod meta;
mod net;
mod options;
mod ping;
pub mod proxy;
mod realms;
mod repair;
pub mod recap;
pub mod skins;
mod store;
mod transfer;

pub use account::{Account, AccountKind, Accounts, Proof, SignIn, SignInStatus};
mod friend_key;
pub use friend_key::{forget_friend_key, friend_key, new_friend_key};
pub use discord::{Discord, Presence};
pub use dress::Dress;
pub use host::{Ask, EULA_LINK, Plan, Server as HostServer, ServerPhase, ServerStatus, WorldChoice, accept_eula, e4mc_domain, eula_accepted, lan_address, prepare as prepare_server, server_alive, server_dir, stop_server, world_back};
pub use java::{JavaRuntime, detect_javas, install_adoptium};
pub use kinds::{KINDS, has_demo};
pub use launch::{horizon::{horizon_fit, horizon_versions}, horizon_apis, Launch, Phase, Player, Status, Steps, step, BACKUP_PICTURE};
pub use loaders::{LoaderVersion, loader_versions};
pub use meta::{VersionInfo, client_jar, versions};
pub use net::{amount, sha256_of};
pub use ping::{Ping, ping};
pub use realms::{Realm, realms};
pub use recap::{day_of, month_day, recap, year_offer, year_recap, years};
pub use repair::{Repair, repair};
pub use skins::{Cape, capes, set_cape, set_skin};
pub use store::{Instance, Loader, ModList, Server, ProxySettings, SessionRecord, Settings, Store, VisualProfile};
pub use copy::{Copied, CopyWhat, Difference, compare, copy_between, copy_settings};
pub use transfer::{Export, Found, Progress, duplicate, export, find_profiles, import_file, import_found};
