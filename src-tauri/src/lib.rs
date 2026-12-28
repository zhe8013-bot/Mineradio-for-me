pub mod desktop_core;

pub const TAURI_BRIDGE_SCRIPT: &str = include_str!("bridge.js");

#[cfg(feature = "tauri-desktop")]
pub fn run_desktop_app() {
    use crate::desktop_core::DesktopCore;
    use mineradio_core_types::AppPaths;
    use mineradio_server::{ServerState, serve_tcp};
    use mineradio_win_native::DesktopIconShield;
    use serde_json::{Value, json};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tauri::{State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

    fn window_state_json(win: &WebviewWindow) -> Value {
        let is_maximized = win.is_maximized().unwrap_or(false);
        let is_minimized = win.is_minimized().unwrap_or(false);
        let is_fullscreen = win.is_fullscreen().unwrap_or(false);
        let is_visible = win.is_visible().unwrap_or(true);
        json!({
            "isMaximized": is_maximized,
            "isMinimized": is_minimized,
            "isFullScreen": is_fullscreen,
            "isNativeFullScreen": is_fullscreen,
            "isVisible": is_visible,
            "isDesktopEmbedded": false,
            "isDesktopInteractive": false,
        })
    }

    #[tauri::command]
    fn desktop_window_start_drag(win: WebviewWindow) -> Result<(), String> {
        win.start_dragging().map_err(|e| e.to_string())
    }

    #[tauri::command]
    fn desktop_window_minimize(win: WebviewWindow) -> Result<Value, String> {
        win.minimize().map_err(|e| e.to_string())?;
        Ok(window_state_json(&win))
    }

    #[tauri::command]
    fn desktop_window_restore(win: WebviewWindow) -> Result<Value, String> {
        let _ = win.unminimize();
        let _ = win.set_fullscreen(false);
        let _ = win.unmaximize();
        let _ = win.set_focus();
        Ok(window_state_json(&win))
    }

    #[tauri::command]
    fn desktop_window_toggle_maximize(win: WebviewWindow) -> Result<Value, String> {
        if win.is_maximized().unwrap_or(false) {
            win.unmaximize().map_err(|e| e.to_string())?;
        } else {
            win.maximize().map_err(|e| e.to_string())?;
        }
        Ok(window_state_json(&win))
    }

    #[tauri::command]
    fn desktop_window_toggle_fullscreen(win: WebviewWindow) -> Result<Value, String> {
        let next = !win.is_fullscreen().unwrap_or(false);
        win.set_fullscreen(next).map_err(|e| e.to_string())?;
        Ok(window_state_json(&win))
    }

    #[tauri::command]
    fn desktop_window_exit_fullscreen_windowed(win: WebviewWindow) -> Result<Value, String> {
        win.set_fullscreen(false).map_err(|e| e.to_string())?;
        Ok(window_state_json(&win))
    }

    #[tauri::command]
    fn desktop_window_get_state(win: WebviewWindow) -> Value {
        window_state_json(&win)
    }

    #[tauri::command]
    fn desktop_window_close(
        win: WebviewWindow,
        state: State<'_, Arc<DesktopCore>>,
        behavior: Option<String>,
    ) -> Result<Value, String> {
        let mode = behavior
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| state.get_close_behavior());
        if mode == "tray" {
            let _ = win.minimize();
        } else {
            let _ = win.close();
        }
        Ok(json!({ "ok": true }))
    }

    #[tauri::command]
    fn fx_autosave_save(
        state: State<'_, Arc<DesktopCore>>,
        payload: Value,
    ) -> Result<Value, String> {
        state.save_fx_autosave(&payload)
    }

    #[tauri::command]
    fn memory_get_snapshot(state: State<'_, Arc<DesktopCore>>) -> Value {
        serde_json::to_value(state.memory_snapshot()).unwrap_or_default()
    }

    #[tauri::command]
    fn memory_trim_app(state: State<'_, Arc<DesktopCore>>) -> Value {
        serde_json::to_value(state.memory_trim()).unwrap_or_default()
    }

    #[tauri::command]
    fn desktop_window_get_close_behavior(state: State<'_, Arc<DesktopCore>>) -> String {
        state.get_close_behavior()
    }

    #[tauri::command]
    fn desktop_window_set_close_behavior(
        state: State<'_, Arc<DesktopCore>>,
        behavior: String,
    ) -> Result<String, String> {
        state.set_close_behavior(&behavior)
    }

    #[tauri::command]
    fn login_easter_egg_status(state: State<'_, Arc<DesktopCore>>) -> Value {
        serde_json::to_value(state.easter_egg_status()).unwrap_or_default()
    }

    #[tauri::command]
    fn login_easter_egg_unlock(
        state: State<'_, Arc<DesktopCore>>,
        value: String,
    ) -> Result<Value, String> {
        let (ok, status) = state.easter_egg_unlock(&value)?;
        Ok(json!({
            "ok": ok,
            "unlocked": status.unlocked,
            "resetComplete": status.reset_complete,
            "gateVersion": status.gate_version,
        }))
    }

    #[tauri::command]
    fn login_easter_egg_reset(state: State<'_, Arc<DesktopCore>>) -> Result<Value, String> {
        let status = state.easter_egg_reset()?;
        Ok(serde_json::to_value(status).unwrap_or_default())
    }

    #[tauri::command]
    fn built_in_playlists_list(state: State<'_, Arc<DesktopCore>>) -> Value {
        let playlists = state.playlists.lock().unwrap().list();
        json!({ "ok": true, "playlists": playlists })
    }

    #[tauri::command]
    fn built_in_playlist_page(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
        options: Option<Value>,
    ) -> Value {
        let offset = options
            .as_ref()
            .and_then(|o| o.get("offset"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let limit = options
            .as_ref()
            .and_then(|o| o.get("limit"))
            .and_then(Value::as_u64)
            .unwrap_or(200) as usize;
        match state
            .playlists
            .lock()
            .unwrap()
            .read_page(&id, offset, limit)
        {
            Some(page) => serde_json::to_value(page).unwrap_or_default(),
            None => json!({ "ok": false, "tracks": [], "total": 0 }),
        }
    }

    #[tauri::command]
    fn built_in_playlist_create(
        state: State<'_, Arc<DesktopCore>>,
        name: String,
    ) -> Result<Value, String> {
        let created = state
            .playlists
            .lock()
            .unwrap()
            .create(&name)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": true, "playlist": created }))
    }

    #[tauri::command]
    fn built_in_playlist_rename(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
        name: String,
    ) -> Result<Value, String> {
        let renamed = state
            .playlists
            .lock()
            .unwrap()
            .rename(&id, &name)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": renamed.is_some(), "playlist": renamed }))
    }

    #[tauri::command]
    fn built_in_playlist_delete(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
    ) -> Result<Value, String> {
        let deleted = state
            .playlists
            .lock()
            .unwrap()
            .delete(&id)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": deleted }))
    }

    #[tauri::command]
    fn built_in_playlist_add_track(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
        track: Value,
    ) -> Result<Value, String> {
        let ok = state
            .playlists
            .lock()
            .unwrap()
            .add_track(&id, &track)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": ok }))
    }

    #[tauri::command]
    fn built_in_playlist_remove_track(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
        index: usize,
    ) -> Result<Value, String> {
        let ok = state
            .playlists
            .lock()
            .unwrap()
            .remove_track(&id, index)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": ok }))
    }

    #[tauri::command]
    fn built_in_playlist_reorder_track(
        state: State<'_, Arc<DesktopCore>>,
        id: String,
        from_index: usize,
        to_index: usize,
    ) -> Result<Value, String> {
        let ok = state
            .playlists
            .lock()
            .unwrap()
            .reorder_track(&id, from_index, to_index)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": ok }))
    }

    #[tauri::command]
    fn local_library_list(state: State<'_, Arc<DesktopCore>>) -> Value {
        let tracks = state.local_library.lock().unwrap().list();
        json!({ "ok": true, "tracks": tracks })
    }

    #[tauri::command]
    fn local_library_lyric(state: State<'_, Arc<DesktopCore>>, local_file_id: String) -> Value {
        let lrc = state
            .local_library
            .lock()
            .unwrap()
            .read_companion_lyric(&local_file_id)
            .unwrap_or_default();
        json!({ "ok": !lrc.is_empty(), "lyric": lrc })
    }

    #[tauri::command]
    fn update_get_state(state: State<'_, Arc<DesktopCore>>) -> Value {
        serde_json::to_value(&*state.update_state.lock().unwrap()).unwrap_or_default()
    }

    #[tauri::command]
    fn wallpaper_mode_set(
        state: State<'_, Arc<DesktopCore>>,
        enabled: bool,
        payload: Option<Value>,
    ) -> Value {
        let mode = payload
            .as_ref()
            .and_then(|p| p.get("mode"))
            .and_then(Value::as_str)
            .unwrap_or("desktop");
        serde_json::to_value(state.set_wallpaper_mode(enabled, mode)).unwrap_or_default()
    }

    #[tauri::command]
    fn wallpaper_mode_status(state: State<'_, Arc<DesktopCore>>) -> Value {
        serde_json::to_value(state.workerw.lock().unwrap().state()).unwrap_or_default()
    }

    #[tauri::command]
    fn full_desktop_set_software_lock(state: State<'_, Arc<DesktopCore>>, locked: bool) -> Value {
        serde_json::to_value(state.workerw.lock().unwrap().set_software_locked(locked))
            .unwrap_or_default()
    }

    #[tauri::command]
    fn full_desktop_set_icons_visible(state: State<'_, Arc<DesktopCore>>, visible: bool) -> Value {
        serde_json::to_value(state.workerw.lock().unwrap().set_icons_visible(visible))
            .unwrap_or_default()
    }

    #[tauri::command]
    fn full_desktop_icon_shields(state: State<'_, Arc<DesktopCore>>, payload: Value) {
        let shields: Vec<DesktopIconShield> = payload
            .get("shields")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        state.update_icon_shields(shields);
    }

    fn resolve_app_root() -> PathBuf {
        if let Some(env_root) = std::env::var_os("MINERADIO_APP_ROOT").filter(|s| !s.is_empty()) {
            let p = PathBuf::from(env_root);
            if p.join("public").join("index.html").is_file() {
                return p;
            }
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            for candidate in [
                exe_dir.to_path_buf(),
                exe_dir.join("resources"),
                exe_dir.join("..").join(".."),
            ] {
                if candidate.join("public").join("index.html").is_file() {
                    return candidate;
                }
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    let app_root = resolve_app_root();
    let paths = AppPaths::resolve(&app_root);
    let core = Arc::new(DesktopCore::new(paths.clone()));
    let initial_fx = core.read_fx_autosave();
    let init_script = format!(
        "window.__MINERADIO_INITIAL_FX_AUTOSAVE__ = {};\n{}",
        serde_json::to_string(&initial_fx).unwrap_or_else(|_| "null".into()),
        TAURI_BRIDGE_SCRIPT
    );

    let srv_state = ServerState::from_paths(
        paths,
        app_root.join("public"),
        app_root.join("build").join("icon.ico"),
        env!("CARGO_PKG_VERSION"),
    );

    let port = tauri::async_runtime::block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        tauri::async_runtime::spawn(async move {
            let _ = serve_tcp(listener, srv_state).await;
        });
        port
    });

    let core_cleanup = core.clone();
    tauri::Builder::default()
        .manage(core)
        .invoke_handler(tauri::generate_handler![
            desktop_window_start_drag,
            desktop_window_minimize,
            desktop_window_restore,
            desktop_window_toggle_maximize,
            desktop_window_toggle_fullscreen,
            desktop_window_exit_fullscreen_windowed,
            desktop_window_get_state,
            desktop_window_close,
            desktop_window_get_close_behavior,
            desktop_window_set_close_behavior,
            fx_autosave_save,
            memory_get_snapshot,
            memory_trim_app,
            login_easter_egg_status,
            login_easter_egg_unlock,
            login_easter_egg_reset,
            built_in_playlists_list,
            built_in_playlist_page,
            built_in_playlist_create,
            built_in_playlist_rename,
            built_in_playlist_delete,
            built_in_playlist_add_track,
            built_in_playlist_remove_track,
            built_in_playlist_reorder_track,
            local_library_list,
            local_library_lyric,
            update_get_state,
            wallpaper_mode_set,
            wallpaper_mode_status,
            full_desktop_set_software_lock,
            full_desktop_set_icons_visible,
            full_desktop_icon_shields,
        ])
        .setup(move |app| {
            let url = format!("http://127.0.0.1:{port}/").parse().unwrap();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Mineradio")
                .inner_size(1280.0, 720.0)
                .min_inner_size(960.0, 540.0)
                .decorations(false)
                .transparent(true)
                .resizable(true)
                .center()
                .initialization_script(&init_script)
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("build tauri app")
        .run(move |_app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                core_cleanup.shutdown_cleanup();
            }
        });
}
