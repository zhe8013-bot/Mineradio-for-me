#[cfg(feature = "tauri-desktop")]
mod accounts;
#[cfg(any(test, feature = "tauri-desktop"))]
mod archive;
#[cfg(any(test, feature = "tauri-desktop"))]
mod cache;
pub mod desktop_core;
#[cfg(any(test, feature = "tauri-desktop"))]
mod drop_files;
#[cfg(any(test, feature = "tauri-desktop"))]
mod layout;
#[cfg(any(test, feature = "tauri-desktop"))]
mod migration;
#[cfg(feature = "tauri-desktop")]
mod passport;
#[cfg(feature = "tauri-desktop")]
mod resources;
#[cfg(feature = "tauri-desktop")]
mod trial;
#[cfg(feature = "tauri-desktop")]
mod updates;
#[cfg(feature = "tauri-desktop")]
mod wallpapers;

pub const TAURI_BRIDGE_SCRIPT: &str = include_str!("bridge.js");

#[cfg(feature = "tauri-desktop")]
pub fn run_desktop_app() {
    use crate::desktop_core::DesktopCore;
    use mineradio_core_types::AppPaths;
    use mineradio_server::{ServerState, desktop::serve};
    use mineradio_win_native::DesktopIconShield;
    use serde_json::{Value, json};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tauri::{Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

    fn window_state_json(win: &WebviewWindow) -> Value {
        let desktop = win
            .state::<Arc<DesktopCore>>()
            .workerw
            .lock()
            .unwrap()
            .state()
            .clone();
        let is_maximized = win.is_maximized().unwrap_or(false);
        let is_minimized = win.is_minimized().unwrap_or(false);
        let is_fullscreen = win.is_fullscreen().unwrap_or(false);
        let is_visible = win.is_visible().unwrap_or(true);
        let mut state = json!({
            "isFocused":win.is_focused().unwrap_or(false),
            "isMaximized": is_maximized,
            "isMinimized": is_minimized,
            "isFullScreen": is_fullscreen,
            "isNativeFullScreen": is_fullscreen,
            "isVisible": is_visible,
            "isDesktopEmbedded": desktop.active,
            "isDesktopInteractive": desktop.interactive,
        });
        layout::display_state(win, &mut state);
        state
    }

    #[tauri::command]
    fn desktop_window_start_drag(win: WebviewWindow) -> Result<(), String> {
        win.start_dragging().map_err(|e| e.to_string())
    }

    #[tauri::command]
    fn desktop_window_minimize(win: WebviewWindow) -> Result<Value, String> {
        trial::leave_desktop(&win)?;
        win.minimize().map_err(|e| e.to_string())?;
        Ok(window_state_json(&win))
    }

    fn refresh_window_frame(win: &WebviewWindow) {
        #[cfg(windows)]
        if let Ok(hwnd) = win.hwnd() {
            mineradio_win_native::frame::refresh(hwnd.0 as isize);
            // Wake the host immediately, even if it was waiting while hidden.
            let core = win.state::<Arc<DesktopCore>>();
            if let Ok(scene) = core.scene.try_lock()
                && let Some(scene) = scene.as_ref()
            {
                scene.realign();
            }
        }
    }

    #[tauri::command]
    fn desktop_window_restore(win: WebviewWindow) -> Result<Value, String> {
        let _ = win.unminimize();
        win.show().map_err(|e| e.to_string())?;
        refresh_window_frame(&win);
        let _ = win.set_focus();
        Ok(window_state_json(&win))
    }

    fn is_embedded(win: &WebviewWindow) -> bool {
        win.state::<Arc<DesktopCore>>()
            .workerw
            .lock()
            .unwrap()
            .state()
            .active
    }

    fn fullscreen(win: &WebviewWindow, enable: bool) -> Result<Value, String> {
        if !is_embedded(win) && win.is_fullscreen().map_err(|e| e.to_string())? != enable {
            let target = win.current_monitor().ok().flatten();
            win.set_fullscreen(enable).map_err(|e| e.to_string())?;
            if !enable {
                if win.is_maximized().unwrap_or(false) {
                    win.unmaximize().map_err(|e| e.to_string())?;
                }
                if let Some(monitor) = target {
                    layout::place(win, &monitor).map_err(|e| e.to_string())?;
                }
            }
            refresh_window_frame(win);
        }
        Ok(window_state_json(win))
    }

    #[tauri::command]
    fn desktop_window_toggle_maximize(win: WebviewWindow) -> Result<Value, String> {
        if is_embedded(&win) {
            return Ok(window_state_json(&win));
        }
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
        fullscreen(&win, next)
    }

    #[tauri::command]
    fn desktop_window_exit_fullscreen_windowed(win: WebviewWindow) -> Result<Value, String> {
        fullscreen(&win, false)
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
            trial::leave_desktop(&win)?;
            win.hide().map_err(|e| e.to_string())?;
            trial::window_changed(&win);
        } else {
            win.app_handle().exit(0);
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
        trial::memory_payload(&state)
    }

    #[tauri::command]
    async fn memory_trim_app(win: WebviewWindow, reason: Option<String>) -> Value {
        let mut result = trial::trim_player(&win, reason.as_deref() == Some("manual-force")).await;
        result["after"] =
            trial::memory_payload(&win.state::<Arc<DesktopCore>>())["snapshot"].clone();
        result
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
    async fn login_easter_egg_reset(
        win: WebviewWindow,
        state: State<'_, Arc<DesktopCore>>,
        api: State<'_, Arc<ServerState>>,
        passport: State<'_, passport::Passport>,
    ) -> Result<Value, String> {
        let status = state.easter_egg_reset()?;
        for label in ["login-netease", "login-qq", "login-kugou"] {
            if let Some(w) = win.get_webview_window(label) {
                let _ = w.destroy();
            }
        }
        passport::passport_cancel(win, passport).await?;
        api.clear_sessions()
            .await
            .map_err(|_| "本机登录会话清理失败")?;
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
            None => json!({ "ok": false, "error": "BUILT_IN_PLAYLIST_NOT_FOUND",
                "tracks": [], "total": 0, "nextOffset": 0, "hasMore": false }),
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
        let (ok, duplicate) = state
            .playlists
            .lock()
            .unwrap()
            .add_track_result(&id, &track)
            .map_err(|e| e.to_string())?;
        Ok(json!({ "ok": ok, "duplicate":duplicate }))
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
        win: WebviewWindow,
        state: State<'_, Arc<DesktopCore>>,
        enabled: bool,
    ) -> Value {
        wallpapers::embed(&win, &state, enabled)
    }

    #[tauri::command]
    fn wallpaper_mode_status(win: WebviewWindow, state: State<'_, Arc<DesktopCore>>) -> Value {
        let mode = state.workerw.lock().unwrap().state().clone();
        wallpapers::desktop_status(&win, &mode)
    }

    #[tauri::command]
    fn full_desktop_set_software_lock(state: State<'_, Arc<DesktopCore>>, locked: bool) -> Value {
        let mut controller = state.workerw.lock().unwrap();
        if !controller.state().active {
            return json!({"ok":false});
        }
        controller.set_software_locked(locked);
        json!({"ok":true,"softwareInteractionLocked":locked})
    }

    #[tauri::command]
    fn full_desktop_set_icons_visible(state: State<'_, Arc<DesktopCore>>, visible: bool) -> Value {
        let ok = state.workerw.lock().unwrap().set_icons_visible(visible);
        json!({"ok":ok})
    }

    #[tauri::command]
    fn full_desktop_icon_shields(state: State<'_, Arc<DesktopCore>>, payload: Value) {
        let scale = payload
            .pointer("/viewport/scaleFactor")
            .and_then(Value::as_f64)
            .unwrap_or(1.)
            .clamp(0.25, 8.);
        let shields = payload["rects"]
            .as_array()
            .into_iter()
            .flatten()
            .take(64)
            .filter_map(|v| {
                let px = |k: &str| {
                    v[k].as_f64()
                        .map(|n| (n.clamp(0., 65535.) * scale).round() as i32)
                };
                Some(DesktopIconShield {
                    x: px("x")?,
                    y: px("y")?,
                    width: px("width")?,
                    height: px("height")?,
                    control: v["kind"] == "desktop-controls",
                })
            })
            .collect();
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
    let mut paths = AppPaths::resolve(&app_root);
    if std::env::var_os("MINERADIO_USER_DATA_DIR").is_none_or(|s| s.is_empty()) {
        paths.user_data_dir = paths.user_data_dir.with_file_name("Mineradio-Rust-Trial");
    }
    #[cfg(windows)]
    let legacy = migration::startup(&paths.user_data_dir);
    #[cfg(not(windows))]
    let legacy: Option<serde_json::Value> = None;
    let core = Arc::new(DesktopCore::new(paths));
    let paths = core.paths.clone();
    let library_profile = paths.user_data_dir.join("WebView2");
    let browser_args = core.cache.browser_args();
    let initial_fx = core.read_fx_autosave();
    let init_script = format!(
        "if (window.top === window) {{ window.__MINERADIO_INITIAL_CLOSE_BEHAVIOR__ = {}; window.__MINERADIO_INITIAL_FX_AUTOSAVE__ = {}; }}\n{}",
        json!(core.get_close_behavior()),
        serde_json::to_string(&initial_fx).unwrap_or_else(|_| "null".into()),
        TAURI_BRIDGE_SCRIPT
    );

    let init_script = match legacy {
        Some(values) => format!(
            "{init_script}\n;{}({});",
            include_str!("legacy-settings.js"),
            serde_json::to_string(&values).unwrap()
        ),
        None => init_script,
    };
    let srv_state = ServerState::from_paths(
        paths,
        app_root.join("public"),
        app_root.join("build").join("icon.ico"),
        env!("CARGO_PKG_VERSION"),
    );

    let library = core.local_library.clone();
    let services = srv_state.clone();
    let port = tauri::async_runtime::block_on(async {
        // WebView2 storage is scoped to the origin. Prefer the same port across runs.
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:38761").await {
            Ok(socket) => socket,
            Err(_) => tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind loopback"),
        };
        let port = listener.local_addr().unwrap().port();
        tauri::async_runtime::spawn(async move {
            let _ = serve(listener, srv_state, library).await;
        });
        port
    });

    let core_cleanup = core.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(core)
        .manage(services)
        .manage(Arc::new(resources::Mounted::default()))
        .manage(passport::Passport::default())
        .invoke_handler(tauri::generate_handler![
            migration::legacy_import_complete,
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
            archive::fx_archive,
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
            trial::local_library_pick,
            accounts::provider_login,
            wallpapers::wallpaper_library,
            updates::trial_update,
            updates::open_update_page,
            wallpapers::scene_control,
            trial::memory_configure,
            trial::memory_purge,
            passport::passport_begin,
            passport::passport_reply,
            resources::scene_resources,
            wallpapers::desktop_pointer,
            passport::passport_cancel,
            trial::lyric_cache,
            trial::cache_settings,
            trial::restart_trial,
            trial::global_hotkeys,
            trial::desktop_lyrics,
            trial::move_lyrics,
            trial::lyrics_pointer_capture,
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
            trial::setup_tray(app)?;
            let url = format!("http://127.0.0.1:{port}/").parse().unwrap();
            let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .data_directory(library_profile)
                .additional_browser_args(&browser_args)
                .on_navigation(move |url| {
                    url.scheme() == "http"
                        && url.host_str() == Some("127.0.0.1")
                        && url.port() == Some(port)
                        && matches!(url.path(), "/" | "/index.html")
                })
                .title("Mineradio")
                .inner_size(1280.0, 720.0)
                .decorations(false)
                .visible(false)
                .transparent(true)
                // WebView2 composes its own content. Do not keep a second
                // bitmap of the host frame behind transparent wallpaper areas.
                .no_redirection_bitmap(true)
                .shadow(false)
                .background_color(tauri::window::Color(0, 0, 0, 0))
                .resizable(true)
                .center()
                .initialization_script(&init_script)
                .build()?;
            #[cfg(windows)]
            let native_handle = main.hwnd()?.0 as isize;
            #[cfg(windows)]
            mineradio_win_native::frame::install(native_handle)?;
            if let Some(monitor) = main.current_monitor()?.or(main.primary_monitor()?) {
                layout::place(&main, &monitor)?;
            }
            main.show()?;
            trial::start_memory_timer(main.clone());
            wallpapers::track_desktop(main.clone());
            let handle = app.handle().clone();
            main.on_window_event(move |event| {
                if matches!(
                    event,
                    tauri::WindowEvent::Focused(_)
                        | tauri::WindowEvent::Resized(_)
                        | tauri::WindowEvent::Moved(_)
                        | tauri::WindowEvent::ScaleFactorChanged { .. }
                ) && let Some(win) = handle.get_webview_window("main")
                {
                    trial::window_changed(&win);
                }
                if let tauri::WindowEvent::DragDrop(event) = event
                    && let Some(win) = handle.get_webview_window("main")
                {
                    drop_files::handle(&win, event);
                }
                #[cfg(windows)]
                if matches!(
                    event,
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }
                ) {
                    mineradio_win_native::corners::sync_main(native_handle);
                }
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    if handle.state::<Arc<DesktopCore>>().get_close_behavior() == "tray" {
                        api.prevent_close();
                        if let Some(win) = handle.get_webview_window("main")
                            && trial::leave_desktop(&win).is_ok()
                        {
                            let _ = win.hide();
                            trial::window_changed(&win);
                        }
                    } else {
                        handle.exit(0);
                    }
                }
            });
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
