use crate::paths::atomic_write_json;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const LOGIN_EASTER_EGG_GATE_VERSION: &str = "world-peace-v1";
pub const LOGIN_EASTER_EGG_STATE_FILE: &str = "login-easter-egg.json";
const LOGIN_EASTER_EGG_PASSWORD: &str = "世界和平";

pub const LOGIN_EASTER_EGG_PROTECTED_ROUTES: &[&str] = &[
    "/api/login/cookie",
    "/api/login/qr/key",
    "/api/login/qr/create",
    "/api/login/qr/check",
    "/api/qq/login/cookie",
    "/api/kugou/login/cookie",
    "/api/qishui/login/qrcode",
    "/api/qishui/login/check",
];

const CREDENTIAL_FILES: &[&str] = &[
    ".cookie",
    ".qq-cookie",
    ".kugou-cookie",
    ".kugou-vip-evidence.json",
    ".qishui-cookie",
    ".qishui-token",
    ".spotify-token.json",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginEasterEggState {
    #[serde(default = "default_schema")]
    pub schema: u32,
    #[serde(default)]
    pub gate_version: String,
    #[serde(default)]
    pub cookie_reset_version: String,
    #[serde(default)]
    pub reset_complete: bool,
    #[serde(default)]
    pub unlocked: bool,
    #[serde(default)]
    pub reset_at: i64,
    #[serde(default)]
    pub unlocked_at: i64,
    #[serde(default)]
    pub reset_error: String,
}

fn default_schema() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LoginEasterEggPublicStatus {
    pub ok: bool,
    pub gate_version: String,
    pub unlocked: bool,
    pub reset_complete: bool,
}

#[derive(Debug, Clone)]
pub struct LoginEasterEggGate {
    user_data_path: PathBuf,
    credential_roots: Vec<PathBuf>,
    state_file: PathBuf,
    state: LoginEasterEggState,
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl LoginEasterEggGate {
    pub fn new(user_data_path: impl Into<PathBuf>, extra_roots: Vec<PathBuf>) -> Self {
        let user_data_path = user_data_path.into();
        let state_file = user_data_path.join(LOGIN_EASTER_EGG_STATE_FILE);
        let state = Self::read_state_from(&state_file);
        Self {
            user_data_path,
            credential_roots: extra_roots,
            state_file,
            state,
        }
    }

    pub fn from_state_file(state_file: impl Into<PathBuf>) -> Self {
        let state_file = state_file.into();
        let user_data_path = state_file
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let state = Self::read_state_from(&state_file);
        Self {
            user_data_path,
            credential_roots: Vec::new(),
            state_file,
            state,
        }
    }

    fn read_state_from(path: &Path) -> LoginEasterEggState {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str::<LoginEasterEggState>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn reload(&mut self) {
        self.state = Self::read_state_from(&self.state_file);
    }

    pub fn public_status(&self) -> LoginEasterEggPublicStatus {
        let same_version = self.state.gate_version == LOGIN_EASTER_EGG_GATE_VERSION;
        LoginEasterEggPublicStatus {
            ok: true,
            gate_version: LOGIN_EASTER_EGG_GATE_VERSION.to_string(),
            unlocked: same_version && self.state.unlocked,
            reset_complete: same_version && self.state.reset_complete,
        }
    }

    pub fn is_unlocked(&self) -> bool {
        let status = self.public_status();
        status.unlocked && status.reset_complete
    }

    pub fn is_protected_route(pathname: &str) -> bool {
        LOGIN_EASTER_EGG_PROTECTED_ROUTES.contains(&pathname)
    }

    pub fn clear_credential_files(&self) -> std::io::Result<()> {
        let mut seen = HashSet::new();
        for root in std::iter::once(&self.user_data_path).chain(self.credential_roots.iter()) {
            if !seen.insert(root.clone()) {
                continue;
            }
            for name in CREDENTIAL_FILES {
                let target = root.join(name);
                if target.exists() {
                    fs::remove_file(&target)?;
                }
            }
        }
        Ok(())
    }

    pub fn initialize(&mut self) -> std::io::Result<LoginEasterEggPublicStatus> {
        self.reload();
        if self.state.gate_version == LOGIN_EASTER_EGG_GATE_VERSION
            && self.state.cookie_reset_version == LOGIN_EASTER_EGG_GATE_VERSION
            && self.state.reset_complete
        {
            return Ok(self.public_status());
        }
        self.clear_credential_files()?;
        self.state = LoginEasterEggState {
            schema: 1,
            gate_version: LOGIN_EASTER_EGG_GATE_VERSION.to_string(),
            cookie_reset_version: LOGIN_EASTER_EGG_GATE_VERSION.to_string(),
            reset_complete: true,
            unlocked: false,
            reset_at: now_ms(),
            unlocked_at: 0,
            reset_error: String::new(),
        };
        atomic_write_json(&self.state_file, &self.state)?;
        Ok(self.public_status())
    }

    pub fn unlock(
        &mut self,
        password: &str,
    ) -> std::io::Result<(bool, LoginEasterEggPublicStatus)> {
        self.reload();
        if !self.state.reset_complete || self.state.gate_version != LOGIN_EASTER_EGG_GATE_VERSION {
            self.initialize()?;
        }
        if !constant_time_eq(
            password.trim().as_bytes(),
            LOGIN_EASTER_EGG_PASSWORD.as_bytes(),
        ) {
            return Ok((false, self.public_status()));
        }
        self.state.gate_version = LOGIN_EASTER_EGG_GATE_VERSION.to_string();
        self.state.unlocked = true;
        self.state.unlocked_at = now_ms();
        atomic_write_json(&self.state_file, &self.state)?;
        Ok((true, self.public_status()))
    }

    pub fn reset(&mut self) -> std::io::Result<LoginEasterEggPublicStatus> {
        self.clear_credential_files()?;
        self.state = LoginEasterEggState {
            schema: 1,
            gate_version: LOGIN_EASTER_EGG_GATE_VERSION.to_string(),
            cookie_reset_version: LOGIN_EASTER_EGG_GATE_VERSION.to_string(),
            reset_complete: true,
            unlocked: false,
            reset_at: now_ms(),
            unlocked_at: 0,
            reset_error: String::new(),
        };
        atomic_write_json(&self.state_file, &self.state)?;
        Ok(self.public_status())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easter_egg_gate_clears_cookies_and_unlocks_with_exact_password() {
        let dir = std::env::temp_dir().join(format!("mineradio-egg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(".cookie"), "MUSIC_U=old").unwrap();

        let mut gate = LoginEasterEggGate::new(&dir, vec![]);
        let status = gate.initialize().unwrap();
        assert!(!status.unlocked);
        assert!(status.reset_complete);
        assert!(!dir.join(".cookie").exists());

        let (ok, _) = gate.unlock("wrong").unwrap();
        assert!(!ok);
        assert!(!gate.is_unlocked());

        let (ok, status) = gate.unlock("世界和平").unwrap();
        assert!(ok);
        assert!(status.unlocked);
        assert!(gate.is_unlocked());

        let _ = fs::remove_dir_all(&dir);
    }
}
