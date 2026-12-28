use crate::ServerState;
use axum::{
    Json,
    extract::{Query, State},
};
use mineradio_core_types::atomic_write_json;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::{collections::HashMap, fs, path::Path, sync::Arc};

// Match safeBeatMapCacheFile in server.js. SHA-1 is only a legacy file naming convention.
fn filename(key: &str) -> Option<String> {
    let key = key.trim();
    if key.is_empty() || key.encode_utf16().count() > 240 {
        return None;
    }
    let mut label = String::new();
    let mut separator = false;
    for c in key.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
            if separator {
                label.push('_');
            }
            separator = false;
            label.push(c);
        } else {
            separator = true;
        }
    }
    let label = label.trim_matches('_');
    let label = if label.is_empty() {
        "beatmap"
    } else {
        &label[..label.len().min(48)]
    };
    Some(format!("{label}-{:x}.json", Sha1::digest(key.as_bytes())))
}

fn drive(dir: &Path) -> String {
    #[cfg(windows)]
    if let Ok(path) = std::path::absolute(dir)
        && let Some(std::path::Component::Prefix(prefix)) = path.components().next()
    {
        use std::path::Prefix;
        return match prefix.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                format!("{}:", (d as char).to_ascii_uppercase())
            }
            _ => prefix.as_os_str().to_string_lossy().into_owned(),
        };
    }
    #[cfg(not(windows))]
    let _ = dir;
    String::new()
}

fn ensure_dir(dir: &Path) -> Result<(), &'static str> {
    if drive(dir) == "C:" {
        return Err("C_DRIVE_DISABLED");
    }
    fs::create_dir_all(dir).map_err(|_| "TARGET_DRIVE_UNAVAILABLE")
}

fn disabled(dir: &Path, reason: &str) -> Json<Value> {
    Json(
        json!({"ok":false, "enabled":false, "hit":false, "mode":"memory-only",
        "reason":reason, "dir":dir, "drive":drive(dir)}),
    )
}

pub(super) async fn beatmap_cache_status(State(state): State<Arc<ServerState>>) -> Json<Value> {
    let dir = &state.paths.beatmap_cache_dir;
    match ensure_dir(dir) {
        Ok(()) => {
            Json(json!({"enabled":true,"dir":dir,"drive":drive(dir),"mode":"disk","reason":""}))
        }
        Err(reason) => disabled(dir, reason),
    }
}

fn read_entry(dir: &Path, key: &str) -> Option<Value> {
    let name = filename(key)?;
    let raw = fs::read(dir.join(name)).ok()?;
    let entry: Value = serde_json::from_slice(&raw).ok()?;
    (entry["key"] == key && entry["map"].is_object()).then_some(entry)
}

pub(super) fn read_map(state: &ServerState, key: &str) -> Value {
    let dir = &state.paths.beatmap_cache_dir;
    if drive(dir) == "C:" {
        return Value::Null;
    }
    read_entry(dir, key.trim())
        .map(|mut entry| entry["map"].take())
        .unwrap_or_default()
}

pub(super) async fn beatmap_cache_get(
    State(state): State<Arc<ServerState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let key = q.get("key").map_or("", |s| s.trim());
    let dir = &state.paths.beatmap_cache_dir;
    if let Err(reason) = ensure_dir(dir) {
        return disabled(dir, reason);
    }
    match read_entry(dir, key) {
        Some(mut entry) => Json(
            json!({"ok":true,"hit":true,"key":key,"map":entry["map"].take(),
            "meta":entry.get("meta").unwrap_or(&json!({})), "savedAt":entry["savedAt"].as_i64().unwrap_or(0)}),
        ),
        None => Json(json!({"ok":true,"hit":false,"key":key})),
    }
}

pub(super) async fn beatmap_cache_post(
    State(state): State<Arc<ServerState>>,
    Json(mut body): Json<Value>,
) -> Json<Value> {
    let key = body["key"].as_str().unwrap_or_default().trim().to_owned();
    if key.is_empty() || !body["map"].is_object() {
        return Json(json!({"ok":false,"error":"INVALID_BEATMAP_CACHE_PAYLOAD"}));
    }
    let Some(name) = filename(&key) else {
        return Json(json!({"ok":false,"error":"INVALID_BEATMAP_CACHE_KEY"}));
    };
    let dir = &state.paths.beatmap_cache_dir;
    if let Err(reason) = ensure_dir(dir) {
        return disabled(dir, reason);
    }
    let saved = chrono::Utc::now().timestamp_millis();
    let field = |name: &str, max, default: &str| {
        body[name]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(default)
            .chars()
            .take(max)
            .collect::<String>()
    };
    let meta = json!({"provider":field("provider",32,""),"title":field("title",160,""),
        "artist":field("artist",160,""),"mode":field("mode",32,"mr")});
    let entry = json!({"v":1,"key":key,"savedAt":saved,"meta":meta,"map":body["map"].take()});
    match atomic_write_json(&dir.join(name), &entry) {
        Ok(()) => Json(json!({"ok":true,"key":key,"savedAt":saved,"dir":dir})),
        Err(_) => disabled(dir, "BEAT_CACHE_WRITE_FAILED"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mineradio_core_types::AppPaths;

    #[test]
    fn matches_electron_filenames_without_merging_distinct_keys() {
        assert_eq!(
            filename(" mr:qq:42 ").unwrap(),
            "mr_qq_42-859aba383d2469e5e94efbfc1ff755fed7b5401a.json"
        );
        assert_ne!(filename("mr:qq:42"), filename("mrqq42"));
        assert_ne!(filename("歌曲甲"), filename("歌曲乙"));
        assert!(filename(&"🎧".repeat(121)).is_none());
        assert!(filename("  ").is_none());
    }

    #[tokio::test]
    async fn frontend_and_cuefield_share_the_same_map() {
        let dir = std::env::temp_dir().join(format!("mineradio-beat-{}", std::process::id()));
        let state = ServerState::from_paths(
            AppPaths::from_user_data_dir(&dir),
            dir.clone(),
            dir.join("icon.ico"),
            "test",
        );
        let key = "mr:qq:42";
        let map = json!({"v":1,"cameraBeats":[0,1],"pulseBeats":[]});
        let Json(saved) = beatmap_cache_post(
            State(state.clone()),
            Json(json!({
                "key":key,"map":map,"title":"test","extra":"discard"
            })),
        )
        .await;
        if drive(&dir) == "C:" {
            assert_eq!(saved["reason"], "C_DRIVE_DISABLED");
            assert_eq!(saved["mode"], "memory-only");
            return;
        }
        assert_eq!(saved["ok"], true);
        let file = state.paths.beatmap_cache_dir.join(filename(key).unwrap());
        let disk: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert!(disk.get("extra").is_none());
        let query = || Query(HashMap::from([("key".into(), key.into())]));
        let Json(hit) = beatmap_cache_get(State(state.clone()), query()).await;
        assert_eq!(hit["hit"], true);
        assert_eq!(hit["map"], map);
        assert_eq!(hit["meta"]["title"], "test");
        assert_eq!(hit["savedAt"], saved["savedAt"]);
        assert_eq!(read_map(&state, key), map);
        fs::write(&file, r#"{"key":"other","map":{}}"#).unwrap();
        let Json(miss) = beatmap_cache_get(State(state.clone()), query()).await;
        assert_eq!(miss["hit"], false);
        assert!(read_map(&state, key).is_null());
        fs::remove_dir_all(dir).unwrap();
    }
}
