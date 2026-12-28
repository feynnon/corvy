//! Where things live. Same defaults as `scripts/lib.sh`; each can be moved
//! with an environment variable (tests use that).

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCAL_INBOX_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join("Library/Application Support/local-inbox"))
}

pub fn secrets_dir() -> PathBuf {
    std::env::var_os("LOCAL_INBOX_SECRETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config/local-inbox"))
}

pub fn index_path() -> PathBuf {
    data_dir().join("index.sqlite")
}

/// The owner's Matrix login, written by `scripts/install.sh`.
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
            .with_context(|| format!("no owner login at {} (run scripts/install.sh)", path.display()))?;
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

/// The bridges local-inbox knows, named after their network, and the port
/// each listens on. Same list as `port_for` in `scripts/lib.sh`.
pub const BRIDGES: [(&str, u16); 7] = [
    ("linkedin", 29301),
    ("whatsapp", 29302),
    ("signal", 29303),
    ("telegram", 29304),
    ("facebook", 29305),
    ("instagram", 29306),
    ("slack", 29307),
];

/// Which networks and chats agents may not read. The app writes it; the MCP
/// server reads it on every call. Kept next to the index, not a secret.
#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct AgentAccess {
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub chats: Vec<String>,
}

/// What the user turned on in the app. Kept next to the index.
#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct Settings {
    /// The user's Claude Code checks voice messages for misheard words and
    /// looks names up on the web. Their text then leaves this Mac, so it is
    /// off unless the user turns it on.
    #[serde(default)]
    pub ask_claude: bool,
}

impl Settings {
    fn path() -> PathBuf {
        data_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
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

    pub fn load() -> AgentAccess {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn hides(&self, chat: &str, network: Option<&str>) -> bool {
        self.chats.iter().any(|c| c == chat)
            || network.is_some_and(|n| self.networks.iter().any(|x| x == n))
    }
}
