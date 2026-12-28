// File paths come exclusively from an OS drop or the native file picker.
// Never accept paths sent by scripts in the renderer.
use mineradio_audio::{LocalMusicLibrary, audio_mime_for_path};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub fn audio_files(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = paths;
    let mut audio = Vec::new();
    let mut seen = std::collections::HashSet::new();
    while let Some(path) = dirs.pop() {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        #[cfg(windows)]
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            continue;
        }
        if meta.is_dir() {
            dirs.extend(
                fs::read_dir(path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path()),
            );
        } else if meta.is_file()
            && audio_mime_for_path(&path).is_some()
            && seen.insert(path.clone())
        {
            audio.push(path);
        }
    }
    audio.sort();
    audio
}
fn cover(path: &Path) -> Option<Value> {
    use base64::Engine;
    use std::io::Read;
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => return None,
    };
    const LIMIT: u64 = 12 * 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    Some(
        json!({"name":path.file_name()?.to_str()?,"type":mime,"base64":base64::engine::general_purpose::STANDARD.encode(bytes)}),
    )
}
fn prepare(library: &Mutex<LocalMusicLibrary>, paths: Vec<PathBuf>) -> Result<Value, String> {
    let mut image = None;
    let mut archives = Vec::new();
    let mut budget = 12 * 1024 * 1024;
    for path in &paths {
        if !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
            continue;
        }
        if image.is_none() {
            image = cover(path);
        }
        if crate::archive::is_json(path)
            && let Ok(text) = crate::archive::read(path)
            && text.len() <= budget
        {
            budget -= text.len();
            archives.push(json!({"text":text,"name":path.file_name().and_then(|f|f.to_str())}));
        }
    }
    let files = audio_files(paths);
    let tracks = if files.is_empty() {
        Vec::new()
    } else {
        library
            .lock()
            .map_err(|e| e.to_string())?
            .import_paths(&files)
            .map_err(|e| e.to_string())?
    };
    Ok(json!({"tracks":tracks,"cover":image,"archives":archives}))
}

#[cfg(feature = "tauri-desktop")]
pub fn handle(win: &tauri::WebviewWindow, event: &tauri::DragDropEvent) {
    use std::sync::Arc;
    use tauri::{DragDropEvent, Manager};
    match event {
        DragDropEvent::Enter { .. } | DragDropEvent::Leave => {
            let visible = matches!(event, DragDropEvent::Enter { .. });
            let _ = win.eval(format!(
                "document.getElementById('drop-overlay')?.classList.toggle('show',{visible})"
            ));
        }
        DragDropEvent::Drop { paths, position } => {
            let _ = win.eval("document.getElementById('drop-overlay')?.classList.remove('show')");
            let library = win
                .state::<Arc<crate::desktop_core::DesktopCore>>()
                .local_library
                .clone();
            let win = win.clone();
            let files = paths.clone();
            let point = position.to_logical::<f64>(win.scale_factor().unwrap_or(1.));
            tauri::async_runtime::spawn_blocking(move || {
                let mut data = prepare(&library, files).unwrap_or_else(|_| json!({"error":true}));
                data["x"] = json!(point.x);
                data["y"] = json!(point.y);
                let _=win.eval(format!("window.dispatchEvent(new CustomEvent('mineradio:files-dropped',{{detail:{data}}}))"));
            });
        }
        _ => {}
    }
}

#[test]
fn dropped_tracks_survive_restart_with_lyrics_and_cover() {
    let dir = std::env::temp_dir().join(format!("mineradio-drop-{}", std::process::id()));
    fs::create_dir_all(dir.join("music")).unwrap();
    let song = dir.join("music/example.mp3");
    let cover = dir.join("cover.png");
    let preset = dir.join("preset.json");
    fs::write(&song, b"test").unwrap();
    fs::write(&cover, b"image").unwrap();
    fs::write(&preset, b"{\"snapshot\":{}}").unwrap();
    fs::write(song.with_extension("lrc"), "[00:01]sample").unwrap();
    let library = Mutex::new(LocalMusicLibrary::open(&dir));
    let data = prepare(&library, vec![song, dir.join("music"), cover, preset]).unwrap();
    assert_eq!(data["tracks"].as_array().unwrap().len(), 1);
    assert_eq!(data["cover"]["type"], "image/png");
    assert_eq!(data["archives"][0]["name"], "preset.json");
    let reopened = LocalMusicLibrary::open(&dir);
    let id = data["tracks"][0]["localFileId"].as_str().unwrap();
    assert_eq!(
        reopened.read_companion_lyric(id).as_deref(),
        Some("[00:01]sample")
    );
    fs::remove_dir_all(dir).unwrap();
}
