use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Netease,
    Qq,
    Kugou,
    Qishui,
    Local,
}

impl ProviderId {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Netease => "netease",
            Self::Qq => "qq",
            Self::Kugou => "kugou",
            Self::Qishui => "qishui",
            Self::Local => "local",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "netease" | "wy" | "ncm" => Some(Self::Netease),
            "qq" | "qqmusic" => Some(Self::Qq),
            "kugou" | "kg" => Some(Self::Kugou),
            "qishui" | "soda" | "luna" => Some(Self::Qishui),
            "local" => Some(Self::Local),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVersionResponse {
    pub name: String,
    pub product_name: String,
    pub version: String,
    pub update: AppVersionUpdateInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVersionUpdateInfo {
    pub provider: String,
    pub configured: bool,
    pub owner: String,
    pub repo: String,
    pub preview: bool,
    pub manifest_override: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStatus {
    pub logged_in: bool,
    pub provider: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default)]
    pub is_vip: bool,
    #[serde(default)]
    pub is_svip: bool,
    #[serde(default)]
    pub vip_type: i64,
    #[serde(default)]
    pub vip_level: i64,
    #[serde(default)]
    pub vip_state: String,
    #[serde(default)]
    pub expire_at: i64,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub extra: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheSettings {
    pub root_dir: String,
    pub beatmap_enabled: bool,
    pub lyric_cache_enabled: bool,
    pub max_lyric_entries: usize,
}

impl Default for CacheSettings {
    fn default() -> Self {
        Self {
            root_dir: String::new(),
            beatmap_enabled: true,
            lyric_cache_enabled: true,
            max_lyric_entries: 4000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopBehavior {
    pub close_behavior: String,
}

impl Default for DesktopBehavior {
    fn default() -> Self {
        Self {
            close_behavior: "exit".to_string(),
        }
    }
}
