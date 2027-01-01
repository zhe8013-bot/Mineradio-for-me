use mineradio_audio::LocalMusicLibrary;
use mineradio_core_types::{
    AppPaths, BuiltInPlaylistLibrary, DesktopBehavior, LoginEasterEggGate,
    LoginEasterEggPublicStatus, UpdateStatus, UpdateStatusSnapshot, atomic_write_json,
};
use mineradio_win_native::{
    DesktopIconShield, DesktopModeState, IconLayerController, MemorySnapshot, TrimResult,
    WallpaperEngineDwmManager, WorkerWController, snapshot_memory, trim_app_working_set,
};
use serde_json::{Value, json};
use std::fs;
use std::sync::{Arc, Mutex};

const CURRENT_FX_AUTOSAVE_MAX_BYTES: usize = 12 * 1024 * 1024;

pub struct DesktopCore {
    #[cfg(feature = "tauri-desktop")]
    pub escape_action: Mutex<Option<String>>,
    #[cfg(feature = "tauri-desktop")]
    pub scene: Mutex<Option<crate::wallpapers::Scene>>,
    #[cfg(feature = "tauri-desktop")]
    pub scene_sequence: Arc<std::sync::atomic::AtomicU64>,
    pub wallpaper_index: Mutex<mineradio_win_native::wallpaper_library::ProjectIndex>,
    pub trim_background: std::sync::atomic::AtomicBool,
    #[cfg(feature = "tauri-desktop")]
    pub(crate) cache: crate::cache::Cache,
    pub pending_cache: Mutex<Option<std::path::PathBuf>>,
    pub paths: AppPaths,
    pub playlists: Mutex<BuiltInPlaylistLibrary>,
    pub local_library: Arc<Mutex<LocalMusicLibrary>>,
    pub easter_egg: Mutex<LoginEasterEggGate>,
    pub dwm: Mutex<WallpaperEngineDwmManager>,
    pub workerw: Mutex<WorkerWController>,
    pub icon_layer: Mutex<IconLayerController>,
    #[cfg(feature = "tauri-desktop")]
    pub update_lock: tokio::sync::Mutex<()>,
    pub update_state: Mutex<UpdateStatusSnapshot>,
}

impl DesktopCore {
    pub fn new(paths: AppPaths) -> Self {
        let playlists = BuiltInPlaylistLibrary::open(&paths.user_data_dir);
        let local_library = LocalMusicLibrary::open(&paths.user_data_dir);
        let mut easter_egg = LoginEasterEggGate::from_state_file(paths.login_easter_egg_file());
        let _ = easter_egg.initialize();

        #[cfg(feature = "tauri-desktop")]
        let (paths, cache) = {
            let mut paths = paths;
            let cache = crate::cache::Cache::open(
                &mut paths,
                std::env::var_os("MINERADIO_BEAT_CACHE_DIR").is_some_and(|v| !v.is_empty()),
            );
            (paths, cache)
        };
        Self {
            #[cfg(feature = "tauri-desktop")]
            cache,
            #[cfg(feature = "tauri-desktop")]
            escape_action: Mutex::new(None),
            #[cfg(feature = "tauri-desktop")]
            scene: Mutex::new(None),
            #[cfg(feature = "tauri-desktop")]
            scene_sequence: Default::default(),
            wallpaper_index: Default::default(),
            trim_background: std::sync::atomic::AtomicBool::new(false),
            pending_cache: Mutex::new(None),
            paths,
            playlists: Mutex::new(playlists),
            local_library: Arc::new(Mutex::new(local_library)),
            easter_egg: Mutex::new(easter_egg),
            dwm: Mutex::new(WallpaperEngineDwmManager::new()),
            workerw: Mutex::new(WorkerWController::new()),
            icon_layer: Mutex::new(IconLayerController::default()),
            #[cfg(feature = "tauri-desktop")]
            update_lock: tokio::sync::Mutex::new(()),
            update_state: Mutex::new(UpdateStatusSnapshot {
                supported: cfg!(windows),
                status: UpdateStatus::Idle,
                percent: 0.0,
                version: String::new(),
                error: String::new(),
            }),
        }
    }

    pub fn read_fx_autosave(&self) -> Value {
        let path = self.paths.current_fx_autosave_file();
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null)
    }

    pub fn save_fx_autosave(&self, payload: &Value) -> Result<Value, String> {
        let bytes = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
        if bytes.len() > CURRENT_FX_AUTOSAVE_MAX_BYTES {
            return Err("FX_AUTOSAVE_TOO_LARGE".into());
        }
        atomic_write_json(&self.paths.current_fx_autosave_file(), payload)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": true }))
    }

    pub fn get_close_behavior(&self) -> String {
        fs::read_to_string(self.paths.desktop_behavior_file())
            .ok()
            .and_then(|s| serde_json::from_str::<DesktopBehavior>(&s).ok())
            .map(|b| b.close_behavior)
            .unwrap_or_else(|| "exit".into())
    }

    pub fn set_close_behavior(&self, behavior: &str) -> Result<String, String> {
        let normalized = if behavior == "tray" { "tray" } else { "exit" };
        let val = DesktopBehavior {
            close_behavior: normalized.into(),
        };
        atomic_write_json(&self.paths.desktop_behavior_file(), &val).map_err(|e| e.to_string())?;
        Ok(normalized.into())
    }

    pub fn memory_snapshot(&self) -> MemorySnapshot {
        snapshot_memory()
    }

    pub fn memory_trim(&self) -> TrimResult {
        trim_app_working_set()
    }

    pub fn easter_egg_status(&self) -> LoginEasterEggPublicStatus {
        self.easter_egg.lock().unwrap().public_status()
    }

    pub fn easter_egg_unlock(
        &self,
        value: &str,
    ) -> Result<(bool, LoginEasterEggPublicStatus), String> {
        self.easter_egg
            .lock()
            .unwrap()
            .unlock(value)
            .map_err(|e| e.to_string())
    }

    pub fn easter_egg_reset(&self) -> Result<LoginEasterEggPublicStatus, String> {
        self.easter_egg
            .lock()
            .unwrap()
            .reset()
            .map_err(|e| e.to_string())
    }

    pub fn set_wallpaper_mode(&self, enabled: bool, mode: &str) -> DesktopModeState {
        self.workerw
            .lock()
            .unwrap()
            .set_enabled(enabled, mode)
            .clone()
    }

    pub fn update_icon_shields(&self, shields: Vec<DesktopIconShield>) {
        self.icon_layer.lock().unwrap().update_shields(shields);
    }

    pub fn shutdown_cleanup(&self) {
        #[cfg(feature = "tauri-desktop")]
        {
            self.scene_sequence
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            drop(self.scene.lock().unwrap().take());
        }
        self.dwm.lock().unwrap().unregister();
        self.workerw.lock().unwrap().set_enabled(false, "windowed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_core_persists_fx_autosave_and_close_behavior() {
        let dir = std::env::temp_dir().join(format!("mineradio-desk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let core = DesktopCore::new(AppPaths::from_user_data_dir(&dir));

        assert_eq!(core.get_close_behavior(), "exit");
        assert_eq!(core.set_close_behavior("tray").unwrap(), "tray");
        assert_eq!(core.get_close_behavior(), "tray");

        let fx = json!({ "depth": 0.2, "lyricDisplayMode": "cinema" });
        core.save_fx_autosave(&fx).unwrap();
        assert_eq!(core.read_fx_autosave(), fx);

        let (ok, status) = core.easter_egg_unlock("世界和平").unwrap();
        assert!(ok && status.unlocked);

        core.shutdown_cleanup();
        let _ = fs::remove_dir_all(&dir);
    }
}
