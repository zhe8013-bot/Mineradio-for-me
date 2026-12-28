use crate::desktop_core::DesktopCore;
use mineradio_core_types::atomic_write_json;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, sync::Arc};
use tauri::{Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

#[tauri::command]
pub async fn local_library_pick(
    state: State<'_, Arc<DesktopCore>>,
    folder: bool,
) -> Result<Value, String> {
    let library = state.local_library.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        let paths = if folder {
            crate::drop_files::audio_files(
                rfd::FileDialog::new().pick_folder().into_iter().collect(),
            )
        } else {
            rfd::FileDialog::new()
                .add_filter(
                    "Audio",
                    &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"],
                )
                .pick_files()
                .unwrap_or_default()
        };
        #[cfg(not(windows))]
        let paths: Vec<std::path::PathBuf> = Vec::new();
        if paths.is_empty() {
            return Ok(json!({"ok":false,"canceled":true}));
        }
        let mut lib = library.lock().map_err(|e| e.to_string())?;
        let tracks = lib.import_paths(&paths).map_err(|e| e.to_string())?;
        Ok(json!({"ok":!tracks.is_empty(),"tracks":tracks,"count":tracks.len()}))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn lyric_cache(
    state: State<'_, Arc<DesktopCore>>,
    key: String,
    payload: Option<Value>,
) -> Result<Value, String> {
    if key.is_empty() || key.len() > 4096 {
        return Err("INVALID_KEY".into());
    }
    let file = cache_root(&state.paths)
        .map(|p| p.join("lyrics"))
        .unwrap_or_else(|| state.paths.lyric_cache_dir())
        .join(format!("{:x}.json", Sha256::digest(key.as_bytes())));
    if let Some(value) = payload {
        if !value.is_object() || value.to_string().len() > 2 * 1024 * 1024 {
            return Err("INVALID_LYRIC".into());
        }
        atomic_write_json(&file, &value).map_err(|e| e.to_string())?;
        return Ok(json!({"ok":true}));
    }
    let cached = fs::read(file)
        .ok()
        .and_then(|s| serde_json::from_slice::<Value>(&s).ok());
    Ok(json!({"ok":true,"hit":cached.is_some(),"payload":cached}))
}

#[tauri::command]
pub async fn global_hotkeys(win: WebviewWindow, bindings: Vec<Value>) -> Result<Value, String> {
    let shortcuts = win.app_handle().global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    let mut results = vec![];
    for binding in bindings.iter().take(64) {
        let Some(key) = binding["accelerator"].as_str() else {
            continue;
        };
        let Some(action) = binding["action"].as_str() else {
            continue;
        };
        let event = json!({"action":action});
        let ok=shortcuts.on_shortcut(key,move |app,_,e|{
            if e.state==ShortcutState::Pressed && let Some(main)=app.get_webview_window("main"){
                let _=main.eval(format!("window.dispatchEvent(new CustomEvent('mineradio:global-hotkey',{{detail:{event}}}))"));
            }
        }).is_ok();
        results.push(json!({"action":action,"ok":ok,"registered":ok,"accelerator":key}));
    }
    Ok(json!({"ok":true,"results":results}))
}

#[tauri::command]
pub async fn desktop_lyrics(win: WebviewWindow, payload: Value) -> Result<Value, String> {
    let enabled = payload["enabled"].as_bool().unwrap_or(false);
    let current = win.get_webview_window("lyrics");
    if !enabled {
        if let Some(overlay) = current {
            let _ = overlay.destroy();
        }
        return Ok(json!({"ok":true,"enabled":false}));
    }
    let overlay = if let Some(overlay) = current {
        overlay
    } else {
        let url = win
            .url()
            .map_err(|e| e.to_string())?
            .join("/desktop-lyrics.html")
            .map_err(|e| e.to_string())?;
        let origin = url.origin();
        let monitor = win.current_monitor().ok().flatten();
        let mut builder =
            WebviewWindowBuilder::new(win.app_handle(), "lyrics", WebviewUrl::External(url))
                .data_directory(
                    win.state::<Arc<DesktopCore>>()
                        .paths
                        .user_data_dir
                        .join("WebView2"),
                )
                .on_navigation(move |url| {
                    url.origin() == origin && url.path() == "/desktop-lyrics.html"
                })
                .initialization_script(include_str!("lyrics.js"))
                .transparent(true)
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focused(false)
                .resizable(false)
                .inner_size(1000., 200.);
        if let Some(m) = monitor {
            let scale = m.scale_factor();
            let width = m.size().width as f64 / scale;
            builder = builder.inner_size(width * 0.88, 220.).position(
                m.position().x as f64 / scale + width * 0.06,
                (m.position().y as f64 + m.size().height as f64) / scale - 290.,
            );
        }
        builder.build().map_err(|e| e.to_string())?
    };
    let _ = overlay.set_ignore_cursor_events(payload["clickThrough"].as_bool().unwrap_or(false));
    overlay
        .eval(format!(
            "window.__mineradioDesktopLyricsApplyState?.({payload})"
        ))
        .map_err(|e| e.to_string())?;
    Ok(json!({"ok":true,"enabled":true}))
}

fn show_player(main: &WebviewWindow) {
    let status = crate::wallpapers::embed(main, &main.state::<Arc<DesktopCore>>(), false);
    let _ = main.eval(format!(
        "window.dispatchEvent(new CustomEvent('mineradio:wallpaper-mode-state',{{detail:{}}}))",
        status["status"]
    ));
    let _ = main.show();
    let _ = main.unminimize();
    let _ = main.set_focus();
}

pub fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    let show = MenuItem::with_id(app, "show", "显示 Mineradio", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "exit", "退出", true, None::<&str>)?;
    let clean = MenuItem::with_id(
        app,
        "clean",
        "清理系统内存（需先最小化）",
        purge_available(),
        None::<&str>,
    )?;
    let admin = MenuItem::with_id(
        app,
        "clean-admin",
        "以管理员权限清理系统内存…",
        purge_available(),
        None::<&str>,
    )?;
    let menu = Menu::with_items(app, &[&show, &clean, &admin, &quit])?;
    let mut builder = tauri::tray::TrayIconBuilder::new()
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) && let Some(main) = tray.app_handle().get_webview_window("main")
            {
                show_player(&main);
            }
        })
        .tooltip("Mineradio · Rust 试用版")
        .on_menu_event(|app, event| {
            if event.id.as_ref() == "exit" {
                app.exit(0)
            } else if let Some(main) = app.get_webview_window("main") {
                if matches!(event.id.as_ref(), "clean" | "clean-admin") {
                    let elevated = event.id.as_ref() == "clean-admin";
                    let selected = AUTO.lock().unwrap()["mask"].as_u64().unwrap_or(29);
                    tauri::async_runtime::spawn_blocking(move || {
                        let result = perform_purge(
                            &main,
                            &json!({"mask":selected,"autoElevate":elevated}),
                            false,
                        );
                        #[cfg(windows)]
                        {
                            let text = if result["reason"] == "foreground-visible" {
                                "请先最小化或隐藏播放器，再从托盘清理。".into()
                            } else if result["ok"] == true {
                                format!(
                                    "{}，可用内存约增加 {} MB。",
                                    if result["partial"] == true {
                                        "仅完成部分清理"
                                    } else {
                                        "清理完成"
                                    },
                                    result["freedMB"]
                                )
                            } else if result["needAdmin"] == true {
                                "系统拒绝了操作。可通过托盘的管理员清理入口请求权限。".to_string()
                            } else {
                                result["message"]
                                    .as_str()
                                    .unwrap_or("系统清理未完成")
                                    .to_string()
                            };
                            rfd::MessageDialog::new()
                                .set_title("Mineradio · 系统内存")
                                .set_description(text)
                                .show();
                        }
                    });
                    return;
                }
                show_player(&main);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone())
    }
    builder.build(app)?;
    Ok(())
}

#[tauri::command]
pub fn move_lyrics(win: WebviewWindow, dx: f64, dy: f64) -> Result<(), String> {
    let mut pos = win.outer_position().map_err(|e| e.to_string())?;
    let scale = win.scale_factor().unwrap_or(1.);
    pos.x = pos.x.saturating_add((dx * scale).round() as i32);
    pos.y = pos.y.saturating_add((dy * scale).round() as i32);
    win.set_position(pos).map_err(|e| e.to_string())
}

pub fn cache_root(paths: &mineradio_core_types::AppPaths) -> Option<std::path::PathBuf> {
    let data = fs::read(paths.cache_settings_file()).ok()?;
    let root: std::path::PathBuf = serde_json::from_slice(&data).ok()?;
    root.is_absolute().then_some(root)
}

pub fn scene_cache(paths: &mineradio_core_types::AppPaths) -> std::path::PathBuf {
    cache_root(paths)
        .unwrap_or_else(|| paths.user_data_dir.clone())
        .join("wallpaper-engine")
}

fn storage_bytes(dir: &std::path::Path) -> u64 {
    let mut bytes = 0;
    let mut stack = vec![dir.to_owned()];
    while let Some(path) = stack.pop() {
        for file in fs::read_dir(path).into_iter().flatten().flatten() {
            let Ok(kind) = file.file_type() else { continue };
            if kind.is_dir() {
                stack.push(file.path())
            } else if kind.is_file() {
                bytes += file.metadata().map(|m| m.len()).unwrap_or(0)
            }
        }
    }
    bytes
}

#[tauri::command]
pub async fn cache_settings(
    state: State<'_, Arc<DesktopCore>>,
    choose: bool,
    root_path: Option<std::path::PathBuf>,
) -> Result<Value, String> {
    let core = state.inner().clone();
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        if choose {
            let Some(dir)=rfd::FileDialog::new().pick_folder() else {return Ok(json!({"ok":false,"canceled":true}))};
            let root=dir.join("Mineradio-Trial-Cache");
            *core.pending_cache.lock().unwrap()=Some(root.clone());
            return Ok(json!({"ok":true,"rootPath":root}));
        }
        if let Some(root)=root_path {
            if core.pending_cache.lock().unwrap().take().as_ref()!=Some(&root) {
                return Err("请通过目录选择器指定缓存目录".to_owned());
            }
            fs::create_dir_all(&root).map_err(|e|e.to_string())?;
            atomic_write_json(&paths.cache_settings_file(),&root).map_err(|e|e.to_string())?;
        }
        let root=cache_root(&paths);
        let lyrics=root.as_ref().map(|p|p.join("lyrics")).unwrap_or_else(||paths.lyric_cache_dir());
        let browser=paths.user_data_dir.join("WebView2");
        let beats=&paths.beatmap_cache_dir;
        let pending=root.as_ref().is_some_and(|p|p.join("beatmaps")!=*beats) && std::env::var_os("MINERADIO_BEAT_CACHE_DIR").is_none();
        let scenes=scene_cache(&paths);
        let (l,b,w,s)=(storage_bytes(&lyrics),storage_bytes(beats),storage_bytes(&browser),storage_bytes(&scenes));
        // Count nested caches only once, including custom directories inside userData.
        let managed=[(&lyrics,l),(beats,b),(&browser,w),(&scenes,s)];
        let nested=managed.iter().filter(|(p,_)|p.starts_with(&paths.user_data_dir)).map(|(_,n)|*n).sum::<u64>();
        let user=storage_bytes(&paths.user_data_dir).saturating_sub(nested);
        Ok(json!({"ok":true,"rootPath":root,"settings":{
            "rootPath":root.as_deref().unwrap_or(&paths.user_data_dir),"userDataPath":paths.user_data_dir,
            "lyricsPath":lyrics,"activeBeatmapsPath":beats,"activeChromiumPath":browser,"activeWallpaperEnginePath":scenes,
            "restartRequired":pending,"trial":true
        },"usage":{"lyricsBytes":l,"beatmapsBytes":b,"chromiumBytes":w,"userDataBytes":user,"wallpaperEngineBytes":s,"totalManagedBytes":l+b+w+s+user}}))
    }).await.map_err(|e|e.to_string())?
}

#[tauri::command]
pub fn restart_trial(app: tauri::AppHandle) {
    app.request_restart();
}

pub fn memory_payload(core: &DesktopCore) -> Value {
    let m = core.memory_snapshot();
    let mb = 1024 * 1024;
    json!({"ok":m.supported,"systemPurgeAvailable":purge_available(),"systemPurgeEnabled":auto_available(),"auto":AUTO.lock().unwrap().clone(),"elevated":m.elevated,
        "snapshot":{"totalMB":m.total_physical_bytes/mb,"freeMB":m.available_physical_bytes/mb,
        "usedMB":m.total_physical_bytes.saturating_sub(m.available_physical_bytes)/mb,"usedPercent":m.used_percent,
        "process":{"rssMB":m.app_working_set_bytes/mb}}})
}
#[tauri::command]
pub fn memory_configure(state: State<'_, Arc<DesktopCore>>, config: Value) -> Value {
    state.trim_background.store(
        config["backgroundTrimEnabled"] == true && config["appTrimEnabled"] == true,
        std::sync::atomic::Ordering::Relaxed,
    );
    configure_auto(config);
    memory_payload(&state)
}

static AUTO: std::sync::Mutex<Value> = std::sync::Mutex::new(Value::Null);
static PURGE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn purge_available() -> bool {
    cfg!(windows)
        && std::env::var("MINERADIO_DISABLE_SYSTEM_MEMORY_PURGE").as_deref() != Ok("1")
        && std::env::current_exe().is_ok_and(|p| p.with_file_name("mineradio-memory.exe").is_file())
}
fn auto_available() -> bool {
    purge_available()
        && std::env::var("MINERADIO_DISABLE_AUTOMATIC_SYSTEM_MEMORY_PURGE").as_deref() != Ok("1")
}
fn configure_auto(mut config: Value) {
    if !config.is_object() {
        return;
    }
    config["enabled"] = json!(
        auto_available() && config["enabled"] == true && config["backgroundTrimEnabled"] != false
    );
    config["intervalMin"] = json!(config["intervalMin"].as_u64().unwrap_or(30).clamp(5, 180));
    config["thresholdPercent"] = json!(
        config["thresholdPercent"]
            .as_u64()
            .unwrap_or(78)
            .clamp(0, 100)
    );
    let mut previous = AUTO.lock().unwrap();
    for field in ["lastRunAt", "lastResult"] {
        config[field] = previous[field].clone();
    }
    *previous = config;
}
fn perform_purge(win: &WebviewWindow, options: &Value, automatic: bool) -> Value {
    let Ok(_lock) = PURGE.try_lock() else {
        return json!({"ok":false,"message":"正在清理"});
    };
    if !purge_available() || automatic && !auto_available() {
        return json!({"ok":false,"skipped":true,"reason":"disabled"});
    }
    if win.is_visible().unwrap_or(true) && !win.is_minimized().unwrap_or(false) {
        return json!({"ok":false,"skipped":true,"reason":"foreground-visible"});
    }
    if automatic
        && u64::from(mineradio_win_native::snapshot_memory().used_percent)
            < options["thresholdPercent"].as_u64().unwrap_or(78)
    {
        return json!({"ok":true,"skipped":true,"reason":"below-threshold"});
    }
    #[cfg(windows)]
    {
        let mask = options["mask"].as_u64().unwrap_or(29) & 29;
        return mineradio_win_native::memory::purge_system(
            if mask == 0 { 29 } else { mask as u32 },
            options["autoElevate"] == true,
        )
        .unwrap_or_else(|message| json!({"ok":false,"message":message}));
    }
    #[cfg(not(windows))]
    json!({"ok":false,"reason":"unsupported"})
}
#[tauri::command]
pub async fn memory_purge(
    win: WebviewWindow,
    state: State<'_, Arc<DesktopCore>>,
    options: Value,
) -> Result<Value, String> {
    let result = tauri::async_runtime::spawn_blocking(move || perform_purge(&win, &options, false))
        .await
        .map_err(|e| e.to_string())?;
    let mut response = memory_payload(&state);
    response["result"] = result;
    Ok(response)
}
pub fn start_memory_timer(win: WebviewWindow) {
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let mut since = started;
        let mut trim = mineradio_win_native::memory::BackgroundTrim::default();
        let core = win.state::<Arc<DesktopCore>>().inner().clone();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let allowed = core
                .trim_background
                .load(std::sync::atomic::Ordering::Relaxed);
            let background = allowed
                && (!win.is_visible().unwrap_or(true) || win.is_minimized().unwrap_or(false));
            if trim.tick(started.elapsed().as_secs(), background) {
                core.memory_trim();
            }
            let config = {
                let mut auto = AUTO.lock().unwrap();
                if auto["enabled"] != true {
                    since = std::time::Instant::now();
                    continue;
                }
                if auto["runNow"] != true
                    && since.elapsed().as_secs() < auto["intervalMin"].as_u64().unwrap_or(30) * 60
                {
                    continue;
                }
                auto["runNow"] = json!(false);
                auto.clone()
            };
            since = std::time::Instant::now();
            let w = win.clone();
            if let Ok(result) =
                tauri::async_runtime::spawn_blocking(move || perform_purge(&w, &config, true)).await
            {
                let mut auto = AUTO.lock().unwrap();
                auto["lastResult"] = result;
                auto["lastRunAt"] = json!(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis()
                );
            }
        }
    });
}
