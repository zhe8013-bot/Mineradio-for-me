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

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

#[derive(PartialEq, Eq)]
struct Stamp(SystemTime, SystemTime, u64);
fn stamp(dir: &Path) -> Option<Stamp> {
    let file = dir.join("project.json").metadata().ok()?;
    Some(Stamp(
        dir.metadata().ok()?.modified().ok()?,
        file.modified().ok()?,
        file.len(),
    ))
}

// Cache only project metadata in memory. Actual reads still go through the
// canonical-path and package checks. An explicit refresh rechecks every file.
#[derive(Default)]
pub struct ProjectIndex {
    entries: HashMap<PathBuf, (Stamp, WallpaperProjectEntry)>,
    pub reused: usize,
}
impl ProjectIndex {
    pub fn scan(&mut self, roots: &[PathBuf]) -> Vec<WallpaperProjectEntry> {
        let mut dirs = HashSet::new();
        let mut containers = HashSet::new();
        for root in roots {
            let Ok(root) = root.canonicalize() else {
                continue;
            };
            if !containers.insert(root.clone()) {
                continue;
            }
            if root.join("project.json").is_file() {
                dirs.insert(root);
                continue;
            }
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|ty| ty.is_dir()) {
                    dirs.insert(entry.path());
                }
            }
        }
        let dirs: Vec<_> = dirs.into_iter().collect();
        let workers = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(4)
            .min(dirs.len().div_ceil(32).max(1));
        let old = &self.entries;
        let rows = std::thread::scope(|scope| {
            let jobs: Vec<_> = dirs
                .chunks(dirs.len().div_ceil(workers).max(1))
                .map(|chunk| {
                    scope.spawn(move || {
                        chunk
                            .iter()
                            .filter_map(|dir| {
                                let version = stamp(dir)?;
                                let cached = old.get(dir).filter(|(v, _)| *v == version);
                                let item = match cached {
                                    Some((_, item)) => item.clone(),
                                    None => WallpaperEngineLibrary::inspect_project_dir(dir)?,
                                };
                                Some((dir.clone(), version, item, cached.is_some()))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            jobs.into_iter()
                .flat_map(|job| job.join().expect("project scan"))
                .collect::<Vec<_>>()
        });
        self.entries.clear();
        self.reused = 0;
        let mut results = Vec::with_capacity(rows.len());
        for (dir, version, item, cached) in rows {
            self.reused += usize::from(cached);
            self.entries.insert(dir, (version, item.clone()));
            results.push(item);
        }
        results.sort_unstable_by(|a, b| a.title.cmp(&b.title).then(a.id.cmp(&b.id)));
        results
    }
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
        ProjectIndex::default().scan(&self.roots)
    }

    pub fn inspect_project_dir(dir: &Path) -> Option<WallpaperProjectEntry> {
        let canonical_dir = fs::canonicalize(dir).ok()?;
        let project_file = canonical_dir.join("project.json");
        if project_file.canonicalize().ok()? != project_file
            || project_file.metadata().ok()?.len() > 4 * 1048576
        {
            return None;
        }
        let raw = fs::read_to_string(&project_file).ok()?;
        let parsed: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
        let mut project_type = parsed
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();

        let rel_file = parsed.get("file").and_then(Value::as_str).unwrap_or("");
        let rel_file = if project_type == "scene"
            && !rel_file.to_lowercase().ends_with(".pkg")
            && canonical_dir.join("scene.pkg").is_file()
        {
            "scene.pkg"
        } else {
            rel_file
        };
        if project_type.is_empty() {
            let suffix = Path::new(rel_file)
                .extension()?
                .to_str()?
                .to_ascii_lowercase();
            project_type = match suffix.as_str() {
                "png" | "jpg" | "jpeg" | "gif" | "webp" => "image",
                "mov" | "mp4" | "m4v" | "ogg" | "webm" => "video",
                _ => return None,
            }
            .into();
        }
        let resolve = |file: &str| -> Option<PathBuf> {
            let path = Path::new(file);
            if !path
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            {
                return None;
            }
            let real = canonical_dir.join(path).canonicalize().ok()?;
            (real.starts_with(&canonical_dir) && real.is_file()).then_some(real)
        };
        let preview_file = parsed["preview"]
            .as_str()
            .into_iter()
            .chain([
                "preview.jpg",
                "preview.jpeg",
                "preview.png",
                "preview.webp",
                "preview.gif",
            ])
            .find_map(resolve)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let media_canon = if matches!(project_type.as_str(), "scene" | "video" | "image") {
            resolve(rel_file)?
        } else if !preview_file.is_empty() {
            PathBuf::new()
        } else {
            return None;
        };
        let engine_playable = if project_type == "scene" {
            media_canon
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("pkg"))
                .unwrap_or(false)
                && validate_scene_package(&media_canon)
        } else {
            false
        };
        let id = hex::encode(Sha256::digest(canonical_dir.to_string_lossy().as_bytes()))[..24]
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

/// Apply only explicitly audio-related settings. Do not edit the original project.
pub fn silent_properties(project: &Value) -> Value {
    let mut settings = serde_json::json!({"volume":0});
    for key in analyze_scene_mute_properties(project).into_iter().take(32) {
        let name = key.to_ascii_lowercase();
        if key.is_empty()
            || key.len() > 64
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            || matches!(
                name.as_str(),
                "volume" | "__proto__" | "prototype" | "constructor"
            )
        {
            continue;
        }
        let p = &project["general"]["properties"][&key];
        let label = format!("{} {}", name, p["text"].as_str().unwrap_or("")).to_lowercase();
        if label.contains("mute") || label.contains("静音") {
            settings[&key] = true.into();
        } else if label.contains("volume") || label.contains("音量") {
            settings[&key] = 0.into();
        } else if (p["type"] == "bool" || p["value"].is_boolean())
            && !label.contains("react")
            && !label.contains("spectrum")
        {
            settings[&key] = false.into();
        }
    }
    settings
}
#[test]
fn scene_settings_are_scoped() {
    let p = serde_json::json!({"general":{"properties":{"sound_mute":{},"audio_reactive":{"type":"bool"},"musicVolume":{},"color":{},"bad audio key":{"type":"bool"}}}});
    assert_eq!(
        silent_properties(&p),
        serde_json::json!({"volume":0,"sound_mute":true,"musicVolume":0})
    );
}

#[test]
fn discovers_images_preview_only_and_nested_steam_projects() {
    let base = std::env::temp_dir().join(format!("mr-we-image-{}", std::process::id()));
    let dir = base.join("steamapps/workshop/content/431960/123456");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("preview.gif"), b"GIF89a").unwrap();
    fs::write(
        dir.join("project.json"),
        "\u{feff}{\"file\":\"preview.gif\"}",
    )
    .unwrap();
    let library = WallpaperEngineLibrary::new(
        crate::steam::discover_in(&[], vec![base.join("steamapps")]).containers,
    );
    let result = library.scan();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].project_type, "image");
    assert!(result[0].preview_file.ends_with("preview.gif"));
    fs::write(
        dir.join("project.json"),
        r#"{"type":"web","file":"index.html"}"#,
    )
    .unwrap();
    let entry = library.scan().pop().unwrap();
    assert!(entry.media_file.is_empty() && !entry.engine_playable);
    fs::write(
        dir.join("project.json"),
        r#"{"type":"image","file":"../outside.png"}"#,
    )
    .unwrap();
    assert!(library.scan().is_empty());
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn index_reuses_unchanged_manifests_and_deduplicates_nested_imports() {
    let base = std::env::temp_dir().join(format!("mr-index-{}", std::process::id()));
    let mut cache = ProjectIndex::default();
    for i in 0..500 {
        let dir = base.join(i.to_string());
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("project.json"),
            r#"{"file":"clip.mp4","type":"video","title":"fixture"}"#,
        )
        .unwrap();
        fs::write(dir.join("clip.mp4"), b"fixture").unwrap();
    }
    let roots = [base.clone(), base.clone(), base.join("42")];
    let now = std::time::Instant::now();
    assert_eq!(cache.scan(&roots).len(), 500);
    let cold = now.elapsed();
    assert_eq!(cache.reused, 0);
    let now = std::time::Instant::now();
    assert_eq!(cache.scan(&roots).len(), 500);
    eprintln!("500 projects: cold {cold:?}, warm {:?}", now.elapsed());
    assert_eq!(cache.reused, 500);
    fs::write(
        base.join("42/project.json"),
        r#"{"file":"clip.mp4","type":"video","title":"updated project"}"#,
    )
    .unwrap();
    fs::remove_file(base.join("13/project.json")).unwrap();
    let next = cache.scan(&roots);
    assert_eq!(next.len(), 499);
    assert_eq!(cache.reused, 498);
    assert!(next.iter().any(|p| p.title == "updated project"));
    fs::remove_dir_all(base).unwrap();
}
