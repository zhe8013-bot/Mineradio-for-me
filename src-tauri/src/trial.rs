use crate::desktop_core::DesktopCore;
use serde_json::{Value, json};
use std::sync::Arc;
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
    let core = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || core.cache.lyric(&core.paths, &key, payload))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

fn send_hotkey(main: &WebviewWindow, action: &str) {
    let event = json!({"action":action});
    let _ = main.eval(format!(
        "window.dispatchEvent(new CustomEvent('mineradio:global-hotkey',{{detail:{event}}}))"
    ));
}

// Explorer can own keyboard focus while we are embedded. Escape must work
// even when the WebView is locked or the mouse is over the desktop icons.
pub fn sync_desktop_escape(win: &WebviewWindow, active: bool) -> bool {
    let shortcuts = win.app_handle().global_shortcut();
    let assigned = win
        .state::<Arc<DesktopCore>>()
        .escape_action
        .lock()
        .unwrap()
        .is_some();
    let registered = shortcuts.is_registered("Escape");
    if !active && !assigned {
        if registered {
            let _ = shortcuts.unregister("Escape");
        }
        return false;
    }
    registered
        || shortcuts
            .on_shortcut("Escape", |app, _, event| {
                if event.state != ShortcutState::Pressed {
                    return;
                }
                let Some(main) = app.get_webview_window("main") else {
                    return;
                };
                let core = main.state::<Arc<DesktopCore>>();
                let embedded = core.workerw.lock().unwrap().state().active;
                if embedded {
                    show_player(&main);
                } else if let Some(action) = core.escape_action.lock().unwrap().clone() {
                    send_hotkey(&main, &action);
                }
            })
            .is_ok()
}

// Keep replacement on the UI thread together with embed/detach. Concurrent
// unregister_all calls used to remove bindings installed by a newer request.
#[tauri::command]
pub fn global_hotkeys(win: WebviewWindow, bindings: Vec<Value>) -> Result<Value, String> {
    let shortcuts = win.app_handle().global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    let core = win.state::<Arc<DesktopCore>>();
    let embedded = core.workerw.lock().unwrap().state().active;
    *core.escape_action.lock().unwrap() = None;
    let mut results = vec![];
    for binding in bindings.iter().take(64) {
        let Some(key) = binding["accelerator"].as_str() else {
            continue;
        };
        let Some(action) = binding["action"].as_str() else {
            continue;
        };
        let ok = if key.eq_ignore_ascii_case("Escape") || key.eq_ignore_ascii_case("Esc") {
            *core.escape_action.lock().unwrap() = Some(action.to_string());
            sync_desktop_escape(&win, embedded)
        } else {
            let action = action.to_owned();
            shortcuts
                .on_shortcut(key, move |app, _, event| {
                    if event.state == ShortcutState::Pressed
                        && let Some(main) = app.get_webview_window("main")
                    {
                        send_hotkey(&main, &action);
                    }
                })
                .is_ok()
        };
        let mut result = json!({"action":action,"ok":ok,"registered":ok,"accelerator":key});
        if !ok {
            result["conflict"] = json!({"sourceName":if key.parse::<tauri_plugin_global_shortcut::Shortcut>().is_err() {
                "不支持该按键"
            } else { "系统 / 其他软件" }});
        }
        results.push(result);
    }
    let escape = sync_desktop_escape(&win, embedded);
    Ok(
        json!({"ok":results.iter().all(|r|r["ok"]==true),"results":results,"escapeShortcutRegistered":escape}),
    )
}

#[tauri::command]
pub async fn desktop_lyrics(
    win: WebviewWindow,
    payload: Value,
    reposition: Option<bool>,
) -> Result<Value, String> {
    let enabled = payload["enabled"].as_bool().unwrap_or(false);
    let current = win.get_webview_window("lyrics");
    if !enabled {
        if let Some(overlay) = current {
            overlay.destroy().map_err(|e| e.to_string())?;
        }
        return Ok(json!({"ok":true,"enabled":false}));
    }
    let creating = current.is_none();
    let overlay = if let Some(overlay) = current {
        overlay
    } else {
        let url = win
            .url()
            .map_err(|e| e.to_string())?
            .join("/desktop-lyrics.html")
            .map_err(|e| e.to_string())?;
        let origin = url.origin();
        let builder =
            WebviewWindowBuilder::new(win.app_handle(), "lyrics", WebviewUrl::External(url))
                .additional_browser_args(&win.state::<Arc<DesktopCore>>().cache.browser_args())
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
                // Match the main window so the host bitmap cannot cover transparent lyrics.
                .no_redirection_bitmap(true)
                .shadow(false)
                .background_color(tauri::window::Color(0, 0, 0, 0))
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .visible(false)
                .focused(false)
                .resizable(false)
                .inner_size(1000., 200.);
        builder.build().map_err(|e| e.to_string())?
    };
    if creating || reposition.unwrap_or(false) {
        let anchor = if creating { &win } else { &overlay };
        if let Some(m) = anchor.current_monitor().map_err(|e| e.to_string())? {
            let ([x, y], [w, h]) = crate::layout::lyrics_bounds(
                [m.position().x, m.position().y],
                [m.size().width, m.size().height],
                m.scale_factor(),
                payload["y"].as_f64().unwrap_or(0.76),
            );
            overlay
                .set_position(tauri::PhysicalPosition::new(x, y))
                .map_err(|e| e.to_string())?;
            overlay
                .set_size(tauri::PhysicalSize::new(w, h))
                .map_err(|e| e.to_string())?;
        }
    }
    #[cfg(windows)]
    if creating {
        overlay
            .set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
        watch_lyrics_pointer(&overlay)?;
    }
    #[cfg(not(windows))]
    overlay
        .set_ignore_cursor_events(payload["clickThrough"].as_bool().unwrap_or(true))
        .map_err(|e| e.to_string())?;
    if creating {
        overlay.show().map_err(|e| e.to_string())?;
    }
    overlay
        .eval(format!(
            "window.__mineradioDesktopLyricsApplyState?.({payload})"
        ))
        .map_err(|e| e.to_string())?;
    Ok(json!({"ok":true,"enabled":true}))
}

pub fn leave_desktop(main: &WebviewWindow) -> Result<(), String> {
    if !main
        .state::<Arc<DesktopCore>>()
        .workerw
        .lock()
        .unwrap()
        .state()
        .active
    {
        return Ok(());
    }
    let status = crate::wallpapers::embed(main, &main.state::<Arc<DesktopCore>>(), false);
    let _ = main.eval(format!(
        "window.dispatchEvent(new CustomEvent('mineradio:wallpaper-mode-state',{{detail:{}}}))",
        status["status"]
    ));
    if status["ok"] != true {
        return Err(status["error"]
            .as_str()
            .unwrap_or("DESKTOP_MODE_DETACH_FAILED")
            .to_owned());
    }
    Ok(())
}

// Query window state from the bridge after dispatch. Window callbacks can
// run during an embed transition while the WorkerW lock is held.
pub fn window_changed(main: &WebviewWindow) {
    let _ = main.eval("window.dispatchEvent(new Event('mineradio:native-window-changed'))");
}

fn show_player(main: &WebviewWindow) {
    if leave_desktop(main).is_err() {
        return;
    }
    let _ = main.show();
    let _ = main.unminimize();
    let _ = main.set_focus();
    window_changed(main);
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

#[cfg(windows)]
fn watch_lyrics_pointer(overlay: &WebviewWindow) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let handle = overlay.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let closed = Arc::new(AtomicBool::new(false));
    let done = closed.clone();
    overlay.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            done.store(true, Ordering::Release);
        }
    });
    let win = overlay.clone();
    tauri::async_runtime::spawn(async move {
        let mut pointer = mineradio_win_native::lyrics::LyricsPointer::default();
        while !closed.load(Ordering::Acquire) {
            if let Some((point, pressed)) = pointer.changed(handle) {
                let _ = win.eval(format!(
                    "window.__mineradioLyricsPointer?.({},{pressed})",
                    json!(point)
                ));
            }
            tokio::time::sleep(std::time::Duration::from_millis(24)).await;
        }
    });
    Ok(())
}

#[tauri::command]
pub fn lyrics_pointer_capture(win: WebviewWindow, active: bool) -> Result<(), String> {
    win.set_ignore_cursor_events(!active)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn move_lyrics(win: WebviewWindow, dx: f64, dy: f64) -> Result<(), String> {
    let mut pos = win.outer_position().map_err(|e| e.to_string())?;
    let scale = win.scale_factor().unwrap_or(1.);
    pos.x = pos.x.saturating_add((dx * scale).round() as i32);
    pos.y = pos.y.saturating_add((dy * scale).round() as i32);
    win.set_position(pos).map_err(|e| e.to_string())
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
            let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                return Ok(json!({"ok":false,"canceled":true}));
            };
            let root = crate::cache::selected_root(dir);
            *core.pending_cache.lock().unwrap() = Some(root.clone());
            return Ok(json!({"ok":true,"rootPath":root}));
        }
        if let Some(root) = root_path {
            if core.pending_cache.lock().unwrap().take().as_ref() != Some(&root) {
                return Err("请通过目录选择器指定缓存目录".to_owned());
            }
            core.cache.set(&paths, root).map_err(|e| e.to_string())?;
        }
        Ok(core.cache.snapshot(&paths))
    })
    .await
    .map_err(|e| e.to_string())?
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
        if mask == 0 {
            return json!({"ok":false,"reason":"invalid-mask","message":"请至少选择一个释放范围"});
        }
        return mineradio_win_native::memory::purge_system(
            mask as u32,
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
// Query WebView2's own environment on its UI thread. Never accept process
// identifiers from the renderer or enumerate unrelated browser instances.
#[cfg(windows)]
fn trim_webviews(view: tauri::webview::PlatformWebview) -> windows::core::Result<(u32, u32)> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment8;
    use windows::{
        Win32::{
            Foundation::CloseHandle,
            System::{
                ProcessStatus::EmptyWorkingSet,
                Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA},
            },
        },
        core::Interface,
    };
    let environment: ICoreWebView2Environment8 = view.environment().cast()?;
    let mut count = 0;
    let mut trimmed = 0;
    unsafe {
        let processes = environment.GetProcessInfos()?;
        processes.Count(&mut count)?;
        for i in 0..count {
            let mut pid = 0;
            if processes
                .GetValueAtIndex(i)
                .and_then(|p| p.ProcessId(&mut pid))
                .is_err()
                || pid <= 0
            {
                continue;
            }
            if let Ok(process) = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                false,
                pid as u32,
            ) {
                if EmptyWorkingSet(process).is_ok() {
                    trimmed += 1;
                }
                let _ = CloseHandle(process);
            }
        }
    }
    Ok((trimmed, count))
}

pub async fn trim_player(win: &WebviewWindow, manual: bool) -> Value {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let main = win.clone();
    let _ = win.with_webview(move |view| {
        let core = main.state::<Arc<DesktopCore>>();
        if !manual {
            if main.is_visible().unwrap_or(true) && !main.is_minimized().unwrap_or(false) {
                let _ = tx.send(json!({"ok":false,"skipped":true,"reason":"foreground-visible"}));
                return;
            }
            if !core
                .trim_background
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let _ = tx.send(json!({"ok":false,"skipped":true,"reason":"disabled"}));
                return;
            }
        }
        #[cfg(windows)]
        let webviews = trim_webviews(view).ok();
        let mut result = serde_json::to_value(core.memory_trim()).unwrap_or_default();
        #[cfg(windows)]
        {
            result["partial"] = json!(webviews.is_none_or(|(done, total)| done < total));
            result["webviewsTrimmed"] = json!(webviews.map(|(done, _)| done));
        }
        let _ = tx.send(result);
    });
    rx.await
        .unwrap_or_else(|_| json!({"ok":false,"reason":"window-unavailable"}))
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
            let hidden = !win.is_visible().unwrap_or(true) || win.is_minimized().unwrap_or(false);
            let background = allowed && hidden;
            if trim.tick(started.elapsed().as_secs(), background) {
                trim_player(&win, false).await;
            }
            let config = {
                let mut auto = AUTO.lock().unwrap();
                if auto["enabled"] != true || !hidden {
                    if auto.is_object() {
                        auto["runNow"] = json!(false);
                    }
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
