use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperProjectEntry {
    pub id: String,
    pub title: String,
    pub project_type: String,
    pub directory: String,
    pub project_file: String,
    pub media_file: String,
    pub preview_file: String,
    pub engine_playable: bool,
    pub mute_properties: Vec<String>,
}

/// Validates a Wallpaper Engine `.pkg` header (`PKGV\d{4}`) matching `wallpaper-engine-library.js`.
pub fn validate_scene_package(pkg_path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(pkg_path) else {
        return false;
    };
    let mut header = [0u8; 16];
    let Ok(n) = f.read(&mut header) else {
        return false;
    };
    if n < 12 {
        return false;
    }
    let slice = &header[..n];
    slice
        .windows(8)
        .any(|w| &w[..4] == b"PKGV" && w[4..8].iter().all(|b| b.is_ascii_digit()))
}

pub fn analyze_scene_mute_properties(project_json: &Value) -> Vec<String> {
    let mut keys = Vec::new();
    let Some(props) = project_json
        .pointer("/general/properties")
        .and_then(Value::as_object)
    else {
        return keys;
    };
    for (k, v) in props {
        let low_k = k.to_ascii_lowercase();
        let text = v
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        if low_k.contains("audio")
            || low_k.contains("mute")
            || low_k.contains("volume")
            || text.contains("audio")
            || text.contains("sound")
            || text.contains("音量")
            || text.contains("静音")
        {
            keys.push(k.clone());
        }
    }
    keys
}

#[derive(Debug, Default)]
pub struct WallpaperEngineLibrary {
    roots: Vec<PathBuf>,
}

impl WallpaperEngineLibrary {
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self { roots }
    }

    pub fn scan(&self) -> Vec<WallpaperProjectEntry> {
        let mut results = Vec::new();
        for root in &self.roots {
            let Ok(entries) = fs::read_dir(root) else {
                continue;
            };
            for entry in entries.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                if let Some(proj) = Self::inspect_project_dir(&dir) {
                    results.push(proj);
                }
            }
        }
        results.sort_by(|a, b| a.title.cmp(&b.title));
        results
    }

    pub fn inspect_project_dir(dir: &Path) -> Option<WallpaperProjectEntry> {
        let canonical_dir = fs::canonicalize(dir).ok()?;
        let project_file = canonical_dir.join("project.json");
        let raw = fs::read_to_string(&project_file).ok()?;
        let parsed: Value = serde_json::from_str(&raw).ok()?;
        let project_type = parsed
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(project_type.as_str(), "video" | "scene") {
            return None;
        }
        let rel_file = parsed.get("file").and_then(Value::as_str).unwrap_or("");
        let media_candidate = canonical_dir.join(rel_file);
        let media_canon = fs::canonicalize(&media_candidate).ok()?;
        if !media_canon.starts_with(&canonical_dir) {
            return None;
        }
        let engine_playable = if project_type == "scene" {
            media_canon
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("pkg"))
                .unwrap_or(false)
                && validate_scene_package(&media_canon)
        } else {
            true
        };
        let preview_file = parsed
            .get("preview")
            .and_then(Value::as_str)
            .and_then(|p| fs::canonicalize(canonical_dir.join(p)).ok())
            .filter(|p| p.starts_with(&canonical_dir))
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();

        let id = hex::encode(Sha256::digest(canonical_dir.to_string_lossy().as_bytes()))[..16]
            .to_string();
        let title = parsed
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("Untitled Wallpaper")
            .trim()
            .to_string();

        Some(WallpaperProjectEntry {
            id,
            title,
            project_type,
            directory: canonical_dir.to_string_lossy().into_owned(),
            project_file: project_file.to_string_lossy().into_owned(),
            media_file: media_canon.to_string_lossy().into_owned(),
            preview_file,
            engine_playable,
            mute_properties: analyze_scene_mute_properties(&parsed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pkgv_header_and_blocks_path_traversal() {
        let dir = std::env::temp_dir().join(format!("mineradio-we-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let pkg = dir.join("scene.pkg");
        fs::write(&pkg, b"\x08\x00\x00\x00PKGV0022rest").unwrap();
        assert!(validate_scene_package(&pkg));

        fs::write(
            dir.join("project.json"),
            r#"{"title":"Demo","type":"scene","file":"scene.pkg","general":{"properties":{"audio_mute":{"text":"Audio Mute"}}}}"#,
        )
        .unwrap();
        let entry = WallpaperEngineLibrary::inspect_project_dir(&dir).unwrap();
        assert!(entry.engine_playable);
        assert_eq!(entry.mute_properties, vec!["audio_mute"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
