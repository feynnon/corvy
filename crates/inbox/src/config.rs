//! Where things live. Same defaults as `scripts/lib.sh`; each can be moved
//! with an environment variable (tests use that, see `MOVABLE`).

use anyhow::{Context, Result};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variables that move a whole installation somewhere else. The services
/// get the ones that are set, so they look in the same places.
pub const MOVABLE: [&str; 5] =
    ["LOCAL_INBOX_DATA", "LOCAL_INBOX_SECRETS", "LOCAL_INBOX_LOGS", "LOCAL_INBOX_AGENTS", "LOCAL_INBOX_LABELS"];

pub(crate) fn var(name: &str) -> Option<OsString> {
    #[cfg(test)]
    if let Some(made_up) = crate::setup::every_move::mac::var(name) {
        return made_up;
    }
    std::env::var_os(name)
}

pub(crate) fn home() -> PathBuf {
    PathBuf::from(var("HOME").unwrap_or_default())
}

/// The folder or label this variable names. Set but empty is like not set, as in
/// `scripts/lib.sh`: it would be whichever folder someone is in.
pub fn moved(var: &str) -> Option<PathBuf> {
    self::var(var).filter(|dir| !dir.is_empty()).map(PathBuf::from)
}

fn place(var: &str, usual: &str) -> PathBuf {
    moved(var).unwrap_or_else(|| home().join(usual))
}

pub fn data_dir() -> PathBuf {
    place("LOCAL_INBOX_DATA", "Library/Application Support/local-inbox")
}

pub fn secrets_dir() -> PathBuf {
    place("LOCAL_INBOX_SECRETS", ".config/local-inbox")
}

pub fn logs_dir() -> PathBuf {
    place("LOCAL_INBOX_LOGS", "Library/Logs/local-inbox")
}

/// Where launchd looks for the services at login.
pub fn agents_dir() -> PathBuf {
    place("LOCAL_INBOX_AGENTS", "Library/LaunchAgents")
}

/// What launchd calls a service.
pub fn label(service: &str) -> String {
    let prefix = moved("LOCAL_INBOX_LABELS").unwrap_or_else(|| "org.local-inbox".into());
    format!("{}.{service}", prefix.display())
}

pub fn index_path() -> PathBuf {
    data_dir().join("index.sqlite")
}

/// The app this program is part of (`Corvy.app`), if it is: then the server
/// and the bridges are in it too, under `Contents/Helpers`.
pub fn app_bundle() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(made_up) = crate::setup::every_move::mac::this_program() {
        return bundle_of(&made_up.canonicalize().ok()?);
    }
    bundle_of(&std::env::current_exe().ok()?.canonicalize().ok()?)
}

pub(crate) fn bundle_of(program: &Path) -> Option<PathBuf> {
    let contents = program.parent()?.parent()?;
    let app = contents.parent()?;
    let whole = contents.ends_with("Contents")
        && app.extension().is_some_and(|e| e == "app")
        && contents.join("Helpers/tuwunel").exists();
    whole.then(|| app.to_path_buf())
}

/// The folder with the server, the bridges and `inbox`: in the app, or where
/// `scripts/install.sh` put the ones it built.
pub fn programs_dir() -> PathBuf {
    match app_bundle() {
        Some(app) => app.join("Contents/Helpers"),
        None => data_dir().join("bin"),
    }
}

/// The owner's Matrix login, written by `setup`.
#[derive(Debug, Clone, Deserialize)]
pub struct Owner {
    pub homeserver: String,
    pub user_id: String,
    pub access_token: String,
}

impl Owner {
    pub fn load() -> Result<Owner> {
        let path = secrets_dir().join("owner.json");
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("no owner login at {}: Corvy isn't set up yet", path.display()))?;
        serde_json::from_str(&text).context("owner.json is not valid")
    }
}

/// A bridge's provisioning secret, for asking it which accounts are logged in.
pub fn provisioning_secret(bridge: &str) -> Option<String> {
    std::fs::read_to_string(secrets_dir().join(format!("provisioning-{bridge}")))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// The bridges Corvy knows, named after their network.
pub const BRIDGES: [&str; 7] = ["linkedin", "whatsapp", "signal", "telegram", "facebook", "instagram", "slack"];

/// What the network of a chat is called here: like its bridge, and all that belongs to it.
/// Some bridges call themselves something else in their chats, as `slackgo`. Whose chat it
/// is says the bridge's bot then, `@slackbot:…`; that is in its config.
pub fn network<'a>(called: &'a str, bot: Option<&str>) -> &'a str {
    let ours = |name: &str| BRIDGES.into_iter().find(|b| *b == name);
    let of_the_bot = || ours(bot?.strip_prefix('@')?.split(':').next()?.strip_suffix("bot")?);
    ours(called).or_else(of_the_bot).or_else(|| ours(called.strip_suffix("go")?)).unwrap_or(called)
}

/// The port of the Matrix server. The bridges have the ones after it, in the
/// order of `BRIDGES`. Same list as `port_for` in `scripts/lib.sh`.
pub const USUAL_PORT: u16 = 29300;

/// `setup` picks other ports if the usual ones are taken (another user of
/// this Mac may run Corvy too) and notes them in `port`.
pub fn server_port() -> u16 {
    let noted = std::fs::read_to_string(data_dir().join("port")).ok();
    noted.and_then(|p| p.trim().parse().ok()).unwrap_or(USUAL_PORT)
}

pub fn bridge_port(bridge: &str) -> Option<u16> {
    let nth = BRIDGES.iter().position(|b| *b == bridge)?;
    Some(server_port() + 1 + nth as u16)
}

/// Which networks and chats agents may not read. The app writes it; the MCP
/// server reads it on every call. Kept next to the index, not a secret.
#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct AgentAccess {
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub chats: Vec<String>,
}

/// What the user can turn on and off. Kept next to the index. Each one is also
/// in the list in settings.rs, which has its name and what it does.
#[derive(Debug, Clone, serde::Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Writes down what is said in voice messages.
    pub voice_text: bool,
    /// The user's Claude Code checks voice messages for misheard words and
    /// looks names up on the web. Their text then leaves this Mac, so it is
    /// off unless the user turns it on.
    pub ask_claude: bool,
    /// Offers to record voice messages. Off unless the user turns it on: whoever
    /// gets text can read it anywhere.
    pub record_voice: bool,
    /// Reads the text in pictures.
    pub picture_text: bool,
    /// Sorts new chats into Work and Private.
    pub sort_chats: bool,
    /// Shows places on a map. OpenFreeMap then learns their area (map.rs), not
    /// the place. On unless the user turns it off: without it a place is only
    /// a name.
    pub maps: bool,
    /// Tells WhatsApp which chat is open here, so that it says who is online and
    /// typing (viewing.rs). The user is online there meanwhile and their phone
    /// gets no notifications. On unless they turn it off, as in WhatsApp's own
    /// window.
    pub whatsapp_online: bool,
    /// Asks GitHub once a day whether there is a new version.
    pub look_for_updates: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings { voice_text: true, ask_claude: false, record_voice: false, picture_text: true, sort_chats: true, maps: true, whatsapp_online: true, look_for_updates: true }
    }
}

impl Settings {
    fn path() -> PathBuf {
        data_dir().join("settings.json")
    }

    /// What is set. If the file can't be read, all of it is off: nobody knows
    /// then what the user turned off, so that waits until it can be.
    pub fn load() -> Settings {
        let off = Settings { voice_text: false, ask_claude: false, record_voice: false, picture_text: false, sort_chats: false, maps: false, whatsapp_online: false, look_for_updates: false };
        Self::load_strictly().unwrap_or(off)
    }

    /// The same, but a file that can't be read is an error. For changing one of
    /// them, so the others in it aren't lost.
    pub fn load_strictly() -> Result<Settings> {
        let path = Self::path();
        let broken = || format!("{} can't be read. Move it away to go back to the usual settings", path.display());
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).with_context(broken),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e).with_context(broken),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }
}

impl AgentAccess {
    pub fn path() -> PathBuf {
        data_dir().join("agent-access.json")
    }

    /// Without the file nothing is hidden. A file that can't be read is an
    /// error: agents then get nothing, rather than what the user hid.
    pub fn load() -> Result<AgentAccess> {
        Self::read(&Self::path())
    }

    fn read(path: &std::path::Path) -> Result<AgentAccess> {
        let broken = || format!("{} can't be read, so it is unknown what agents may see", path.display());
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut access: AgentAccess = serde_json::from_str(&text).with_context(broken)?;
                // Kept from them under the name its chats had before.
                access.networks.iter_mut().for_each(|n| *n = network(n, None).into());
                Ok(access)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AgentAccess::default()),
            Err(e) => Err(e).with_context(broken),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    /// Without a network it isn't known yet: that could be one that is hidden.
    pub fn hides(&self, chat: &str, network: Option<&str>) -> bool {
        self.chats.iter().any(|c| c == chat)
            || network.map_or(!self.networks.is_empty(), |n| self.networks.iter().any(|x| x == n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_network_is_called_like_its_bridge() {
        for b in BRIDGES {
            let bot = format!("@{b}bot:inbox.localhost");
            for called in [b.to_string(), format!("{b}go"), "new-name".into()] {
                assert_eq!(network(&called, Some(&bot)), b, "{called}");
            }
            assert_eq!(network(&format!("{b}go"), None), b);
        }
        for (called, bot) in [("gmail", Some("@gmailbot:x")), ("go", Some("bot")), ("discordgo", Some("@slack:x")), ("", None)] {
            assert_eq!(network(called, bot), called);
        }
        assert_eq!(network("signal", Some("@slackbot:x")), "signal");
    }

    #[test]
    fn a_chat_of_an_unknown_network_is_hidden_as_soon_as_one_is() {
        let access = |networks: &[&str]| AgentAccess { networks: networks.iter().map(|n| n.to_string()).collect(), chats: vec!["!a:x".into()] };
        assert!(!access(&[]).hides("!b:x", None) && access(&[]).hides("!a:x", None));
        assert!(access(&["signal"]).hides("!b:x", None) && !access(&["signal"]).hides("!b:x", Some("whatsapp")));
    }

    #[test]
    fn a_broken_list_of_hidden_chats_is_an_error_and_not_an_empty_one() {
        let path = std::env::temp_dir().join(format!("local-inbox-access-{}.json", std::process::id()));
        assert!(AgentAccess::read(&path).unwrap().networks.is_empty());
        std::fs::write(&path, r#"{"networks":["signal"]}"#).unwrap();
        assert!(AgentAccess::read(&path).unwrap().hides("!a:x", Some("signal")));
        std::fs::write(&path, r#"{"networks":["slackgo"]}"#).unwrap();
        assert!(AgentAccess::read(&path).unwrap().hides("!a:x", Some("slack")), "as it was called before");
        for broken in ["", r#"{"networks":["signal"]"#, r#"{"networks":"signal"}"#] {
            std::fs::write(&path, broken).unwrap();
            assert!(AgentAccess::read(&path).is_err(), "{broken:?}");
        }
        std::fs::remove_file(&path).unwrap();
    }
}
