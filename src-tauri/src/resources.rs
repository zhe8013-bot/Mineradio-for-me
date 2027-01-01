use mineradio_server::ServerState;
use mineradio_win_native::resources::Resources;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::State;

#[derive(Default)]
pub struct Mounted {
    current: Mutex<Option<Arc<Resources>>>,
    index: Mutex<Option<(PathBuf, std::time::Instant, Vec<String>)>>,
}

impl Mounted {
    fn names(&self, session: &Resources) -> Result<Vec<String>, String> {
        let Some(base) = session.builtin.as_ref() else {
            return Ok(Vec::new());
        };
        let mut cache = self.index.lock().map_err(|_| "SCENE_INDEX_FAILED")?;
        if let Some((root, at, names)) = cache.as_ref()
            && base == root
            && at.elapsed().as_secs() < 300
        {
            return Ok(names.clone());
        }
        let names = session.names()?;
        *cache = Some((base.clone(), std::time::Instant::now(), names.clone()));
        Ok(names)
    }
}

fn builtins(dir: &Path, engine: Option<&PathBuf>) -> Option<PathBuf> {
    let local = dir
        .ancestors()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"))
        })
        .map(Path::to_path_buf);
    local
        .map(|base| base.join("common/wallpaper_engine/assets"))
        .chain(engine.and_then(|p| p.parent().map(|d| d.join("assets"))))
        .find_map(|dir| dir.canonicalize().ok())
}

#[tauri::command]
pub async fn scene_resources(
    win: tauri::WebviewWindow,
    api: State<'_, Arc<ServerState>>,
    mounted: State<'_, Arc<Mounted>>,
    options: Value,
) -> Result<tauri::ipc::Response, String> {
    let display = matches!(options["action"].as_str(), Some("open" | "display"));
    #[cfg(windows)]
    let device = if display {
        win.current_monitor()
            .ok()
            .flatten()
            .and_then(|m| m.name().cloned())
    } else {
        None
    };
    #[cfg(not(windows))]
    let _ = (win, display);
    let mount = mounted.inner().clone();
    let api = api.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        let fps = device
            .as_deref()
            .and_then(mineradio_win_native::resources::display_fps)
            .unwrap_or(60);
        #[cfg(not(windows))]
        let fps = 60;
        dispatch(&mount, &api, options, fps)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn dispatch(
    mount: &Mounted,
    api: &ServerState,
    options: Value,
    fps: u32,
) -> Result<tauri::ipc::Response, String> {
    let action = options["action"].as_str().unwrap_or_default();
    let response = |v: Value| Ok(tauri::ipc::Response::new(v.to_string()));
    if action == "display" {
        return response(json!({"ok":true,"displayFps":fps}));
    }
    let mut slot = mount.current.lock().map_err(|_| "SCENE_SESSION_CLOSED")?;
    if action == "open" {
        let id = options["id"].as_str().ok_or("SCENE_INVALID")?;
        let files = api.wallpaper_files.read().unwrap();
        let file = files
            .get(&("scene".into(), id.into()))
            .ok_or("SCENE_NOT_FOUND")?;
        let root = files
            .get(&("root".into(), id.into()))
            .ok_or("SCENE_NOT_FOUND")?;
        let manifest = root.join("project.json");
        if manifest.canonicalize().ok().as_ref() != Some(&manifest)
            || file.canonicalize().ok().as_ref() != Some(file)
            || !file.starts_with(root)
            || !mineradio_win_native::validate_scene_package(file)
        {
            return Err("SCENE_PATH_DENIED".into());
        }
        let meta = file.metadata().map_err(|_| "SCENE_NOT_FOUND")?;
        if meta.len() > 512 * 1048576 {
            return Err("SCENE_PACKAGE_TOO_LARGE".into());
        }
        let project = std::fs::read_to_string(manifest).map_err(|_| "SCENE_INVALID")?;
        let project: Value = serde_json::from_str(project.trim_start_matches('\u{feff}'))
            .map_err(|_| "SCENE_INVALID")?;
        let builtin = builtins(root, files.get(&("engine".into(), String::new())));
        let session = format!(
            "{:032x}{:016x}",
            rand::random::<u128>(),
            rand::random::<u64>()
        );
        let updated = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .unwrap_or_default()
            .as_millis();
        let package = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let reply = json!({"ok":true,"sessionId":session,"project":project,"packagePath":package,
            "key":format!("{id}:{package}:{}:{updated}",meta.len()),"hasBuiltins":builtin.is_some(),"displayFps":fps});
        *slot = Some(Arc::new(Resources {
            id: session,
            root: root.clone(),
            builtin,
        }));
        return response(reply);
    }
    let mounted = slot
        .as_ref()
        .filter(|v| options["sessionId"] == v.id)
        .cloned()
        .ok_or("SCENE_SESSION_CLOSED")?;
    if action == "close" {
        slot.take();
        return response(json!({"ok":true}));
    }
    // Keep the session alive for the read, but don't serialize unrelated file IO.
    drop(slot);
    match action {
        "read" => Ok(tauri::ipc::Response::new(mounted.read(
            options["namespace"].as_str().unwrap_or_default(),
            options["path"].as_str().unwrap_or_default(),
        )?)),
        "index" => response(json!({"ok":true,"names":mount.names(&mounted)?})),
        _ => Err("SCENE_ACTION_INVALID".into()),
    }
}
