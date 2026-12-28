use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;
use mineradio_core_types::atomic_write_json;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const LOCAL_LIBRARY_VERSION: u32 = 1;
const LOCAL_LIBRARY_FILE: &str = "local-music-library.json";
const MAX_LYRIC_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalLibraryTrack {
    pub local_file_id: String,
    pub id: String,
    pub provider: String,
    pub source: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub local_path: String,
    pub local_url: String,
    pub has_lyric: bool,
    pub size: u64,
    pub mtime_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalLibraryFile {
    version: u32,
    tracks: Vec<LocalLibraryTrack>,
}

pub fn audio_mime_for_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "mp3" => Some("audio/mpeg"),
        "flac" => Some("audio/flac"),
        "wav" => Some("audio/wav"),
        "ogg" | "opus" => Some("audio/ogg"),
        "m4a" => Some("audio/mp4"),
        "aac" => Some("audio/aac"),
        _ => None,
    }
}

pub fn local_file_id(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let normalized = if cfg!(windows) {
        raw.to_lowercase()
    } else {
        raw.into_owned()
    };
    let digest = Sha256::digest(normalized.as_bytes());
    hex::encode(digest)[..24].to_string()
}

pub struct LocalMusicLibrary {
    index_file: PathBuf,
    tracks: HashMap<String, LocalLibraryTrack>,
}

impl LocalMusicLibrary {
    pub fn open(user_data_dir: impl AsRef<Path>) -> Self {
        let index_file = user_data_dir.as_ref().join(LOCAL_LIBRARY_FILE);
        let mut tracks = HashMap::new();
        if let Ok(raw) = fs::read_to_string(&index_file)
            && let Ok(parsed) = serde_json::from_str::<LocalLibraryFile>(&raw)
        {
            for t in parsed.tracks {
                tracks.insert(t.local_file_id.clone(), t);
            }
        }
        Self { index_file, tracks }
    }

    pub fn list(&self) -> Vec<LocalLibraryTrack> {
        let mut items: Vec<_> = self.tracks.values().cloned().collect();
        items.sort_by(|a, b| a.name.cmp(&b.name));
        items
    }

    pub fn get(&self, id: &str) -> Option<&LocalLibraryTrack> {
        self.tracks.get(id)
    }

    pub fn import_paths(&mut self, paths: &[PathBuf]) -> std::io::Result<Vec<LocalLibraryTrack>> {
        let mut imported = Vec::new();
        for p in paths {
            let Ok(canonical) = fs::canonicalize(p) else {
                continue;
            };
            if audio_mime_for_path(&canonical).is_none() {
                continue;
            }
            let Ok(meta) = fs::metadata(&canonical) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let file_id = local_file_id(&canonical);
            let stem = canonical
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("未知歌曲")
                .to_string();
            let mut title = stem.clone();
            let mut artist = "本地文件".to_string();
            let mut album = String::new();
            let mut duration = 0.0;

            if let Ok(tagged) = Probe::open(&canonical).and_then(|p| p.read()) {
                duration = tagged.properties().duration().as_secs_f64();
                if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                    if let Some(t) = tag.title() {
                        let s = t.trim();
                        if !s.is_empty() {
                            title = s.to_string();
                        }
                    }
                    if let Some(a) = tag.artist() {
                        let s = a.trim();
                        if !s.is_empty() {
                            artist = s.to_string();
                        }
                    }
                    if let Some(al) = tag.album() {
                        album = al.trim().to_string();
                    }
                }
            }

            let lrc_path = canonical.with_extension("lrc");
            let has_lyric = lrc_path.is_file();
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);

            let track = LocalLibraryTrack {
                id: format!("local:{file_id}"),
                local_url: format!("/api/local/audio/{file_id}"),
                local_file_id: file_id.clone(),
                provider: "local".into(),
                source: "local".into(),
                kind: "local".into(),
                name: title.clone(),
                title,
                artist,
                album,
                duration,
                local_path: canonical.to_string_lossy().into_owned(),
                has_lyric,
                size: meta.len(),
                mtime_ms,
            };
            self.tracks.insert(file_id, track.clone());
            imported.push(track);
        }

        let payload = LocalLibraryFile {
            version: LOCAL_LIBRARY_VERSION,
            tracks: self.list(),
        };
        atomic_write_json(&self.index_file, &payload)?;
        Ok(imported)
    }

    pub fn read_companion_lyric(&self, local_file_id: &str) -> Option<String> {
        let track = self.tracks.get(local_file_id)?;
        let mut lrc_path = Path::new(&track.local_path).with_extension("lrc");
        if !lrc_path.is_file()
            && local_file_id.len() == 24
            && local_file_id.bytes().all(|c| c.is_ascii_hexdigit())
        {
            lrc_path = self
                .index_file
                .with_file_name(format!("local-{local_file_id}.lrc"));
        }
        let meta = fs::metadata(&lrc_path).ok()?;
        if !meta.is_file() || meta.len() > MAX_LYRIC_BYTES {
            return None;
        }
        fs::read_to_string(lrc_path).ok()
    }
}
