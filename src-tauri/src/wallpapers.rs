use crate::desktop_core::DesktopCore;
use mineradio_core_types::atomic_write_json;
use mineradio_server::ServerState;
use mineradio_win_native::WallpaperEngineLibrary;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{Manager, State, WebviewWindow};

pub fn embed(win: &WebviewWindow, core: &DesktopCore, enabled: bool) -> Value {
    let mut controller = core.workerw.lock().unwrap();
    #[cfg(windows)]
    let result = win.hwnd().map_err(|e| e.to_string()).and_then(|h| {
        let result = controller.embed(h.0 as isize, enabled);
        mineradio_win_native::corners::sync_main(h.0 as isize);
        result
    });
    #[cfg(not(windows))]
    let result: Result<(), String> = Err("WALLPAPER_PLATFORM_UNSUPPORTED".into());
    let status = controller.state().clone();
    drop(controller);
    crate::trial::sync_desktop_escape(win, status.active);
    json!({"ok":result.is_ok(),"enabled":status.active,"error":result.err(),"status":desktop_status(win, &status)})
}

fn root_id(path: &Path) -> String {
    format!("{:x}", Sha256::digest(path.to_string_lossy().as_bytes()))[..24].to_string()
}
fn manual_roots(api: &ServerState) -> Vec<PathBuf> {
    fs::read(api.paths.user_data_dir.join("wallpaper-folders.json"))
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok())
        .unwrap_or_default()
}

fn verified_engine(api: &ServerState) -> Result<PathBuf, String> {
    let exe = api
        .wallpaper_files
        .read()
        .unwrap()
        .get(&("engine".into(), String::new()))
        .cloned()
        .ok_or("WALLPAPER_ENGINE_NOT_INSTALLED")?;
    if !mineradio_win_native::engine_trust::verified(&exe) {
        return Err("WALLPAPER_ENGINE_SIGNATURE_INVALID".into());
    }
    Ok(exe)
}

fn engine_for_scan(api: &ServerState, detected: Option<PathBuf>) -> Option<PathBuf> {
    let saved: Option<PathBuf> = fs::read(api.paths.user_data_dir.join("wallpaper-runtime.json"))
        .ok()
        .and_then(|s| serde_json::from_slice(&s).ok());
    saved.filter(|path| path.is_file()).or(detected)
}

fn workshop_details(id: &str, reveal: bool, api: &ServerState) -> Result<Value, String> {
    if !(5..=32).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("WALLPAPER_ENGINE_WORKSHOP_DETAILS_UNAVAILABLE".into());
    }
    if reveal {
        let engine = verified_engine(api)?;
        if std::process::Command::new(engine)
            .args(["-control", "revealWallpaper", "-id", id])
            .spawn()
            .is_ok()
        {
            return Ok(json!({"ok":true,"opened":"wallpaper-engine","workshopId":id}));
        }
    }
    #[cfg(windows)]
    {
        let explorer = PathBuf::from(std::env::var_os("SystemRoot").ok_or("找不到系统目录")?)
            .join("explorer.exe");
        std::process::Command::new(explorer)
            .arg(format!(
                "https://steamcommunity.com/sharedfiles/filedetails/?id={id}"
            ))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(json!({"ok":true,"opened":"web-workshop","workshopId":id,"fallback":reveal}))
    }
    #[cfg(not(windows))]
    Err("仅支持 Windows".into())
}

#[tauri::command]
pub async fn wallpaper_library(
    core: State<'_, Arc<DesktopCore>>,
    api: State<'_, Arc<ServerState>>,
    action: String,
    id: Option<String>,
) -> Result<Value, String> {
    let api = api.inner().clone();
    let core = core.inner().clone();
    tauri::async_runtime::spawn_blocking(move || index_action(&api, &core, &action, id))
        .await
        .map_err(|e| e.to_string())?
}

fn index_action(
    api: &ServerState,
    core: &DesktopCore,
    action: &str,
    id: Option<String>,
) -> Result<Value, String> {
    if matches!(action, "details" | "reveal" | "workshop") {
        let key = id.as_ref().ok_or("缺少项目编号")?;
        let files = api.wallpaper_files.read().unwrap();
        let dir = files
            .get(&("root".into(), key.clone()))
            .cloned()
            .ok_or("项目未找到")?;
        let scene = files.get(&("scene".into(), key.clone())).cloned();
        drop(files);
        let item = match scene {
            Some(path) if path.parent() == Some(dir.as_path()) => {
                WallpaperEngineLibrary::inspect_project_file(&path)
            }
            _ => WallpaperEngineLibrary::inspect_project_dir(&dir),
        }
        .filter(|it| it.id == *key)
        .ok_or("项目已变更，请刷新识别")?;
        if action != "details" {
            return workshop_details(&item.workshop_id, action == "reveal", api);
        }
        let mut project = describe(&item);
        let data: Value = serde_json::from_str(
            fs::read_to_string(item.project_file)
                .map_err(|e| e.to_string())?
                .trim_start_matches('\u{feff}'),
        )
        .map_err(|e| e.to_string())?;
        let muted = mineradio_win_native::wallpaper_library::silent_properties(&data);
        let props:Vec<_>=data.pointer("/general/properties").and_then(Value::as_object).into_iter().flatten().take(256).map(|(key,p)|json!({"key":key,"label":p["text"],"value":p["value"],"type":p["type"],"options":p["options"],"audio":item.mute_properties.contains(key),"autoMuted":muted.get(key).is_some()})).collect();
        project["propertyCount"] = json!(props.len());
        project["mutedAudioPropertyCount"] =
            json!(props.iter().filter(|p| p["autoMuted"] == true).count());
        project["properties"] = json!(props);
        project["ok"] = json!(true);
        return Ok(project);
    }
    if action == "choose-engine" {
        #[cfg(windows)]
        let chosen = rfd::FileDialog::new()
            .set_title("选择 Wallpaper Engine 官方主程序")
            .add_filter("Wallpaper Engine", &["exe"])
            .pick_file();
        #[cfg(not(windows))]
        let chosen: Option<PathBuf> = None;
        let Some(exe) = chosen else {
            return Ok(json!({"ok":false,"canceled":true}));
        };
        if !mineradio_win_native::engine_trust::verified(&exe) {
            return Err("请选择签名有效的官方 wallpaper64.exe 或 wallpaper32.exe".into());
        }
        atomic_write_json(
            &api.paths.user_data_dir.join("wallpaper-runtime.json"),
            &exe,
        )
        .map_err(|e| e.to_string())?;
    }
    let file = api.paths.user_data_dir.join("wallpaper-folders.json");
    let mut roots = manual_roots(api);
    if action == "directory" || action == "project" {
        #[cfg(windows)]
        let chosen = if action == "directory" {
            rfd::FileDialog::new().pick_folder()
        } else {
            rfd::FileDialog::new()
                .add_filter("Wallpaper Engine", &["json", "pkg", "pak"])
                .pick_file()
        };
        #[cfg(not(windows))]
        let chosen: Option<PathBuf> = None;
        let Some(root) = chosen else {
            return Ok(json!({"ok":false,"canceled":true}));
        };
        if action == "project" {
            WallpaperEngineLibrary::inspect_project_file(&root)
                .ok_or("请选择有效的 project.json 或同目录下的 Wallpaper Engine PKGV 场景包")?;
            roots.retain(|p| !p.is_file() || p.parent() != root.parent());
        }
        if !roots.contains(&root) {
            roots.push(root);
        }
    } else if action == "remove" {
        roots.retain(|p| Some(root_id(p)) != id);
    }
    if matches!(action, "remove" | "directory" | "project") {
        atomic_write_json(&file, &roots).map_err(|e| e.to_string())?;
    }
    let started = std::time::Instant::now();
    let mut cache = core.wallpaper_index.lock().map_err(|_| "索引不可用")?;
    if action == "list" && id.as_deref() == Some("refresh") {
        *cache = Default::default();
    }
    let mut found = mineradio_win_native::steam::discover(&roots);
    found
        .containers
        .extend(roots.iter().filter(|p| p.is_file()).cloned());
    let engine = engine_for_scan(api, found.engine);
    let (library, native_verified) = std::thread::scope(|scope| {
        let check = scope.spawn(|| {
            engine
                .as_deref()
                .is_some_and(mineradio_win_native::engine_trust::verified)
        });
        (cache.scan(&found.containers), check.join().unwrap_or(false))
    });
    let mut files = std::collections::HashMap::new();
    if let Some(path) = engine.as_ref() {
        files.insert(("engine".into(), String::new()), path.clone());
    }
    let mut projects = Vec::with_capacity(library.len());
    for item in library {
        if files
            .insert(
                ("root".into(), item.id.clone()),
                PathBuf::from(&item.directory),
            )
            .is_some()
        {
            continue;
        }
        let project = describe(&item);
        if project["playable"] == true {
            files.insert(("media".into(), item.id.clone()), item.media_file.into());
        } else if item.engine_playable {
            files.insert(("scene".into(), item.id.clone()), item.media_file.into());
        }
        if project["hasPreview"] == true {
            files.insert(
                ("preview".into(), item.id.clone()),
                item.preview_file.into(),
            );
        }
        projects.push(project);
    }
    *api.wallpaper_files.write().unwrap() = files;
    let manual: Vec<_> = roots
        .iter()
        .map(
            |p| json!({"id":root_id(p),"name":p.file_name().unwrap_or_default().to_string_lossy()}),
        )
        .collect();
    let count = |key: &str| projects.iter().filter(|p| p[key] == true).count();
    Ok(
        json!({"ok":true,"runtime":{"embeddedScenes":true,"available":engine.is_some(),"nativeVerified":native_verified,"libraryCount":found.library_count},"dynamicCount":projects.iter().filter(|p|p["playable"]==true&&p["mediaAnimated"]==true).count(),"enginePlayableCount":count("enginePlayable"),"previewOnlyCount":count("previewOnly"),"reusedCount":cache.reused,"elapsedMs":started.elapsed().as_millis(),"projects":projects,"count":projects.len(),"manualRoots":manual}),
    )
}

fn describe(item: &mineradio_win_native::WallpaperProjectEntry) -> Value {
    let ext = |p: &str| {
        Path::new(p)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    };
    let media = ext(&item.media_file);
    let preview = ext(&item.preview_file);
    let video = matches!(media.as_str(), "webm" | "mp4" | "m4v" | "ogg" | "mov");
    let image = |ext: &str| matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif");
    let playable =
        matches!(item.project_type.as_str(), "image" | "video") && (video || image(&media));
    let scene = item.engine_playable;
    let workshop = &item.workshop_id;
    // Electron hashed non-verbatim, lower-case project paths on Windows.
    let legacy = item.directory.trim_start_matches(r"\\?\").to_lowercase();
    let legacy_id = &format!("{:x}", Sha256::digest(legacy.as_bytes()))[..24];
    json!({
        "legacyId":legacy_id,"workshopId":workshop,"sourceLabel":if workshop.is_empty(){"本地项目"}else{"创意工坊"},
        "audioPropertyCount":item.mute_properties.len(),"id":item.id,"title":item.title,
        "projectType":item.project_type,"previewAnimated":preview=="gif","mediaAnimated":media=="gif"||video,
        "mediaType":if video{"video"}else{"image"},"hasPreview":image(&preview),"playable":playable,
        "previewOnly":!playable&&!scene,"enginePlayable":scene,
        "safetyMode":if scene{"native-engine"}else if playable{"direct-media"}else{"preview-only"}
    })
}

pub struct Scene {
    stage: Option<mineradio_win_native::silent_scene::Staged>,
    #[cfg(windows)]
    host: Option<mineradio_win_native::dwm_surface::host::Host>,
    muted: bool,
    properties: Value,
    exe: PathBuf,
    session: String,
    title: String,
    ready: bool,
}
#[cfg(windows)]
impl Scene {
    pub(crate) fn realign(&self) {
        if let Some(host) = &self.host {
            host.send(mineradio_win_native::dwm_surface::host::Event::Realign);
        }
    }
}
impl Drop for Scene {
    fn drop(&mut self) {
        let close = std::process::Command::new(&self.exe)
            .args(["-control", "closeWallpaper", "-location", &self.title])
            .spawn();
        if let Some(stage) = self.stage.take() {
            if let Ok(mut child) = close {
                for _ in 0..20 {
                    if !matches!(child.try_wait(), Ok(None)) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
            drop(stage);
        }
    }
}

#[tauri::command]
pub async fn scene_control(
    win: WebviewWindow,
    core: State<'_, Arc<DesktopCore>>,
    api: State<'_, Arc<ServerState>>,
    action: String,
    options: Option<Value>,
) -> Result<Value, String> {
    let opts = options.unwrap_or_default();
    let ticket = if action == "start" || (action == "stop" && opts["all"] == true) {
        core.scene_sequence
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel)
            + 1
    } else {
        0
    };
    #[cfg(windows)]
    let parent = if action == "start" {
        win.hwnd().map_err(|e| e.to_string())?.0 as isize
    } else {
        0
    };
    #[cfg(not(windows))]
    let parent = 0;
    // Only pointer samples are disposable. Wait for capture verification on
    // a worker thread so the final slider value and glass bounds survive it.
    if action != "pointer" {
        let core = core.inner().clone();
        let api = api.inner().clone();
        return tauri::async_runtime::spawn_blocking(move || {
            control(&core, &api, action, opts, parent, ticket)
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    control(&core, &api, action, opts, parent, ticket)
}

fn control(
    core: &DesktopCore,
    api: &ServerState,
    action: String,
    opts: Value,
    parent: isize,
    ticket: u64,
) -> Result<Value, String> {
    let obsolete = || {
        ticket != 0
            && ticket
                != core
                    .scene_sequence
                    .load(std::sync::atomic::Ordering::Acquire)
    };
    if obsolete() {
        return Err("WALLPAPER_ENGINE_START_SUPERSEDED".into());
    }
    let mut active = if action == "pointer" {
        match core.scene.try_lock() {
            Ok(guard) => guard,
            Err(_) => return Ok(json!({"ok":false,"active":false})),
        }
    } else {
        core.scene.lock().map_err(|e| e.to_string())?
    };
    if obsolete() {
        return Err("WALLPAPER_ENGINE_START_SUPERSEDED".into());
    }
    let expected = opts["sessionId"].as_str().unwrap_or_default();
    let matches = active
        .as_ref()
        .is_some_and(|scene| expected == scene.session);
    #[cfg(windows)]
    if matches!(action.as_str(), "visual" | "activate" | "pointer" | "glass") {
        use mineradio_win_native::dwm_surface::{Visual, host::Event};
        let scene = active
            .as_ref()
            .filter(|_| matches)
            .ok_or("SCENE_SESSION_CLOSED")?;
        let Some(host) = scene.host.as_ref() else {
            return Ok(json!({"ok":false,"active":false}));
        };
        let event = match action.as_str() {
            "visual" => Event::Style(Visual {
                opacity: opts["opacity"].as_f64().unwrap_or(1.),
                scale: opts["scale"].as_f64().unwrap_or(1.08),
                x: opts["positionX"].as_f64().unwrap_or_default(),
                y: opts["positionY"].as_f64().unwrap_or_default(),
            }),
            "glass" => Event::Glass(
                serde_json::from_value(opts.clone())
                    .map_err(|_| "WALLPAPER_GLASS_GEOMETRY_INVALID")?,
            ),
            "pointer" => {
                let unit = |key: &str| {
                    opts[key]
                        .as_u64()
                        .and_then(|n| u16::try_from(n).ok())
                        .ok_or("WALLPAPER_POINTER_INVALID")
                };
                Event::Pointer(unit("xUnit")?, unit("yUnit")?)
            }
            _ => Event::Realign,
        };
        let ok = host.send(event);
        return Ok(
            json!({"ok":ok,"active":ok,"title":scene.title,"audioMuted":scene.muted,"alreadyActive":true}),
        );
    }
    match action.as_str() {
        "status" => {
            return Ok(
                json!({"ok":true,"available":active.is_some()||api.wallpaper_files.read().unwrap().contains_key(&("engine".into(),String::new())),"supported":cfg!(windows),"active":active.is_some(),"captureReady":active.as_ref().is_some_and(|s|s.ready)}),
            );
        }
        "stop" => {
            if matches || opts["all"] == true {
                drop(active.take());
            }
            return Ok(json!({"ok":true}));
        }
        "capture" => {
            if !matches {
                return Ok(json!({"ok":false,"accepted":false}));
            }
            let ready = opts["ok"] == true;
            if let Some(scene) = active.as_mut() {
                if ready && !scene.muted {
                    // Give a cold engine one longer acknowledgement window.
                    // Never confirm a scene with unverified audio suppression.
                    scene.muted = mute(&scene.exe, &scene.title, &scene.properties, 3500);
                    if !scene.muted {
                        drop(active.take());
                        return Ok(json!({"ok":false,"accepted":false,"captureReady":false,
                            "error":"WALLPAPER_ENGINE_AUDIO_SUPPRESSION_FAILED"}));
                    }
                }
                scene.ready = ready;
            }
            if !ready {
                drop(active.take());
            }
            return Ok(json!({"ok":true,"accepted":true,"captureReady":ready}));
        }
        "start" => {}
        _ => return Err("未知操作".into()),
    }
    let id = opts["id"].as_str().ok_or("无效的壁纸项目")?;
    let file = api
        .wallpaper_files
        .read()
        .unwrap()
        .get(&("scene".into(), id.to_string()))
        .cloned()
        .ok_or("请先导入项目")?;
    if fs::canonicalize(&file).ok().as_ref() != Some(&file)
        || !mineradio_win_native::validate_scene_package(&file)
    {
        return Err("场景包无效".into());
    }
    let root = api
        .wallpaper_files
        .read()
        .unwrap()
        .get(&("root".into(), id.to_string()))
        .cloned()
        .ok_or("项目已移除")?;
    let manifest = root.join("project.json");
    if manifest.canonicalize().ok().as_ref() != Some(&manifest) {
        return Err("无效项目".into());
    }
    let project: Value = serde_json::from_str(
        fs::read_to_string(&manifest)
            .map_err(|_| "项目不可用")?
            .trim_start_matches('\u{feff}'),
    )
    .map_err(|_| "无效项目")?;
    let properties = mineradio_win_native::wallpaper_library::silent_properties(&project);
    let needs_alias = mineradio_win_native::silent_scene::needs_package_alias(&file, &project);
    let session = format!("{:024x}", rand::random::<u128>() >> 32);
    let title = format!("Mineradio-Scene-{session}");
    let (exe, stage) = std::thread::scope(|scope| {
        let verify = scope.spawn(|| verified_engine(api));
        let dir = core.cache.scenes(&core.paths);
        let stage = fs::create_dir_all(&dir)
            .and_then(|_| {
                mineradio_win_native::silent_scene::Staged::create(
                    dir.join(format!("mineradio-scene-{:032x}", rand::random::<u128>())),
                    &file,
                    project,
                    &properties,
                )
            })
            .ok();
        (
            verify
                .join()
                .unwrap_or_else(|_| Err("WALLPAPER_ENGINE_SIGNATURE_INVALID".into())),
            stage,
        )
    });
    let exe = exe?;
    if needs_alias && stage.is_none() {
        return Err("WALLPAPER_ENGINE_SILENT_STAGE_FAILED".into());
    }
    let manifest = stage.as_ref().map(|s| s.project()).unwrap_or(manifest);
    let width = opts["width"]
        .as_u64()
        .unwrap_or(1280)
        .clamp(640, 3840)
        .to_string();
    let height = opts["height"]
        .as_u64()
        .unwrap_or(720)
        .clamp(360, 2160)
        .to_string();
    if obsolete() {
        return Err("WALLPAPER_ENGINE_START_SUPERSEDED".into());
    }
    if let Some(mut previous) = active.take() {
        // Detach previous DWM surfaces immediately. Waiting for its private
        // temp copy to be unlocked must not delay this independent session.
        #[cfg(windows)]
        drop(previous.host.take());
        tauri::async_runtime::spawn_blocking(move || drop(previous));
    }
    #[cfg(windows)]
    let (x, y) = mineradio_win_native::scene_window::launch_position();
    #[cfg(not(windows))]
    let (x, y) = (0, 0);
    std::process::Command::new(&exe)
        .args(["-control", "openWallpaper", "-file"])
        .arg(manifest)
        .args([
            "-playInWindow",
            &title,
            "-width",
            &width,
            "-height",
            &height,
            "-x",
            &x.to_string(),
            "-y",
            &y.to_string(),
            "-borderless",
        ])
        .spawn()
        .map_err(|e| e.to_string())?;
    // Overlap the first mute attempt with native window discovery.
    let (host, native, early_ok) = std::thread::scope(|scope| {
        let early = scope.spawn(|| mute(&exe, &title, &properties, 120));
        #[cfg(windows)]
        let host = mineradio_win_native::dwm_surface::host::Host::launch(
            parent,
            title.clone(),
            exe.clone(),
            core.scene_sequence.clone(),
            ticket,
        );
        #[cfg(windows)]
        let native = host.is_some();
        #[cfg(not(windows))]
        let native = false;
        #[cfg(not(windows))]
        let host = None::<()>;
        (host, native, early.join().unwrap_or(false))
    });
    // A launch command can exit successfully before the window exists.
    // Reapply mute once the target is actually ready.
    let muted = if native {
        mute(&exe, &title, &properties, 120)
    } else {
        early_ok
    };
    let status = json!({"ok":true,"sessionId":session,"captureMode":"dwm-thumbnail","glassMode":"native-dwm","audioMuted":muted});
    let scene = Scene {
        stage,
        #[cfg(windows)]
        host,
        properties,
        muted,
        exe,
        session,
        title,
        ready: false,
    };
    if obsolete() {
        return Err("WALLPAPER_ENGINE_START_SUPERSEDED".into());
    }
    if !native {
        return Err("WALLPAPER_ENGINE_DWM_SURFACE_FAILED".into());
    }
    *active = Some(scene);
    Ok(status)
}

fn mute(exe: &Path, title: &str, properties: &Value, timeout_ms: u32) -> bool {
    let mut command = std::process::Command::new(exe);
    command.args(["-control", "applyProperties", "-properties"]);
    // WE parses this block from the original Windows command line. Ordinary
    // argv quoting escapes JSON quotes. Only the filtered silent_properties
    // object goes through raw_arg, never a path or general project text.
    let raw = format!("RAW~({properties})~END");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.raw_arg(raw);
    }
    #[cfg(not(windows))]
    command.arg(raw);
    let Ok(mut child) = command.args(["-location", title]).spawn() else {
        return false;
    };
    // The command continues to run after the handle closes. Bound how
    // long the visual transition waits for each acknowledgement.
    for _ in 0..timeout_ms.div_ceil(10) {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(_) => return false,
        }
    }
    false
}

pub fn desktop_status(win: &WebviewWindow, mode: &mineradio_win_native::DesktopModeState) -> Value {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let mut status = json!({"enabled":mode.active,"active":mode.active,"attaching":false,
        "mode":mode.mode,"interactive":mode.interactive,"desktopIconsVisible":mode.icons_visible,
        "softwareInteractionLocked":mode.software_locked,"supported":cfg!(windows),
        "escapeShortcutRegistered":mode.active && win.app_handle().global_shortcut().is_registered("Escape")});
    if mode.active
        && let Ok(Some(m)) = win.current_monitor()
    {
        let area = m.work_area();
        let scale = m.scale_factor();
        let rect = |position: tauri::PhysicalPosition<i32>, size: tauri::PhysicalSize<u32>| {
            json!({"x":position.x as f64 / scale, "y":position.y as f64 / scale,
                "width":size.width as f64 / scale, "height":size.height as f64 / scale})
        };
        status["bounds"] = rect(*m.position(), *m.size());
        status["workArea"] = rect(area.position, area.size);
    }
    status
}
pub fn track_desktop(win: WebviewWindow) {
    #[cfg(windows)]
    if let Ok(hwnd) = win.hwnd() {
        let handle = hwnd.0 as isize;
        let core = win.state::<Arc<DesktopCore>>().inner().clone();
        tauri::async_runtime::spawn(async move {
            loop {
                let mode = core.workerw.lock().unwrap().state().clone();
                core.icon_layer.lock().unwrap().sync_desktop(handle, &mode);
                tokio::time::sleep(std::time::Duration::from_millis(if mode.interactive {
                    32
                } else {
                    500
                }))
                .await;
            }
        });
    }
}
#[tauri::command]
pub fn desktop_pointer(
    win: WebviewWindow,
    core: State<'_, Arc<DesktopCore>>,
    payload: Value,
) -> Value {
    let mode = core.workerw.lock().unwrap().state().clone();
    if !mode.interactive {
        return json!({"ok":false});
    }
    if payload["focus"] == true {
        return json!({"ok":!mode.software_locked&&win.set_focus().is_ok()});
    }
    core.icon_layer.lock().unwrap().update_pointer_route(
        payload["overSoftwareUi"] == true,
        payload["overDesktopControls"] == true,
    );
    json!({"ok":true})
}
