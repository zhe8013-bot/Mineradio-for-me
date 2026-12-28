use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

/// Resolves all Mineradio persistent data paths with 100% compatibility
/// with existing 2.2.x Electron userData layouts (`%APPDATA%\Mineradio`).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub user_data_dir: PathBuf,
    pub app_root_dir: PathBuf,
    pub beatmap_cache_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve(app_root: impl Into<PathBuf>) -> Self {
        let app_root_dir = app_root.into();
        let user_data_dir = std::env::var_os("MINERADIO_USER_DATA_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("APPDATA")
                    .filter(|v| !v.is_empty())
                    .map(|p| PathBuf::from(p).join("Mineradio"))
            })
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|p| PathBuf::from(p).join(".config").join("Mineradio"))
            })
            .unwrap_or_else(|| app_root_dir.clone());

        let beatmap_cache_dir = std::env::var_os("MINERADIO_BEAT_CACHE_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    PathBuf::from(r"D:\MineradioCache\beatmaps")
                } else {
                    user_data_dir.join("beatmaps")
                }
            });

        Self {
            user_data_dir,
            app_root_dir,
            beatmap_cache_dir,
        }
    }

    pub fn from_user_data_dir(user_data_dir: impl Into<PathBuf>) -> Self {
        let dir = user_data_dir.into();
        Self {
            beatmap_cache_dir: dir.join("beatmaps"),
            app_root_dir: dir.clone(),
            user_data_dir: dir,
        }
    }

    pub fn netease_cookie_file(&self) -> PathBuf {
        self.env_or("MINERADIO_COOKIE_FILE", ".cookie")
    }

    pub fn qq_cookie_file(&self) -> PathBuf {
        self.env_or("MINERADIO_QQ_COOKIE_FILE", ".qq-cookie")
    }

    pub fn kugou_cookie_file(&self) -> PathBuf {
        self.env_or("MINERADIO_KUGOU_COOKIE_FILE", ".kugou-cookie")
    }

    pub fn qishui_cookie_file(&self) -> PathBuf {
        self.env_or("MINERADIO_QISHUI_COOKIE_FILE", ".qishui-cookie")
    }

    pub fn qishui_qr_identity_file(&self) -> PathBuf {
        self.user_data_dir.join(".qishui-qr-identity.json")
    }

    pub fn current_fx_autosave_file(&self) -> PathBuf {
        self.user_data_dir.join("current-fx-autosave.json")
    }

    pub fn cache_settings_file(&self) -> PathBuf {
        self.user_data_dir.join("cache-settings.json")
    }

    pub fn desktop_behavior_file(&self) -> PathBuf {
        self.user_data_dir.join("desktop-behavior.json")
    }

    pub fn login_easter_egg_file(&self) -> PathBuf {
        std::env::var_os("MINERADIO_LOGIN_EASTER_EGG_GATE_FILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.user_data_dir.join("login-easter-egg.json"))
    }

    pub fn cuefield_feedback_file(&self) -> PathBuf {
        std::env::var_os("CUEFIELD_FEEDBACK_FILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.user_data_dir.join("cuefield-feedback.jsonl"))
    }

    pub fn listen_sync_journal_file(&self) -> PathBuf {
        std::env::var_os("MINERADIO_LISTEN_SYNC_FILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.user_data_dir.join("listen-sync-journal.json"))
    }

    pub fn built_in_playlists_file(&self) -> PathBuf {
        self.user_data_dir.join("built-in-playlists.json")
    }

    pub fn local_music_library_file(&self) -> PathBuf {
        self.user_data_dir.join("local-music-library.json")
    }

    pub fn lyric_cache_dir(&self) -> PathBuf {
        self.user_data_dir.join("lyric-cache")
    }

    fn env_or(&self, env_key: &str, filename: &str) -> PathBuf {
        std::env::var_os(env_key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.user_data_dir.join(filename))
    }
}

pub fn atomic_write_text(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{file_name}.{}.{stamp}.tmp", std::process::id()));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let serialized = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    atomic_write_text(path, &serialized)
}
