use crate::paths::atomic_write_json;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

const BUILT_IN_PLAYLIST_VERSION: u32 = 1;
const BUILT_IN_PLAYLIST_FILE: &str = "built-in-playlists.json";
const MAX_PLAYLISTS: usize = 100;
const MAX_TRACKS_PER_PLAYLIST: usize = 5000;
const MAX_TRACK_BYTES: usize = 48 * 1024;

const TRACK_FIELDS: &[&str] = &[
    "provider",
    "source",
    "type",
    "id",
    "providerSongId",
    "provider_song_id",
    "trackId",
    "track_id",
    "mid",
    "songmid",
    "mediaMid",
    "media_mid",
    "qqId",
    "hash",
    "fileHash",
    "audioHash",
    "albumId",
    "album_id",
    "albumMid",
    "albummid",
    "albumAudioId",
    "album_audio_id",
    "mixSongId",
    "mix_song_id",
    "hqHash",
    "hq_hash",
    "sqHash",
    "sq_hash",
    "resHash",
    "res_hash",
    "name",
    "title",
    "artist",
    "artistId",
    "artistMid",
    "album",
    "cover",
    "duration",
    "durationMs",
    "dt",
    "fee",
    "Fee",
    "playable",
    "playbackMode",
    "recommendationSource",
    "localKey",
    "localFileId",
    "localUrl",
    "localPath",
    "localMissing",
    "hasLyric",
    "lyricSource",
    "vipRequired",
    "needVip",
    "onlyVipPlayable",
    "only_vip_playable",
    "privilege",
    "Privilege",
    "mediaPrivilege",
    "media_privilege",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltInPlaylist {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub tracks: Vec<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltInPlaylistSummary {
    pub id: String,
    pub name: String,
    pub track_count: usize,
    pub cover: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaylistStoreFile {
    version: u32,
    playlists: Vec<BuiltInPlaylist>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistPage {
    pub ok: bool,
    pub playlist: BuiltInPlaylistSummary,
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    pub next_offset: usize,
    pub has_more: bool,
    pub tracks: Vec<Value>,
}

fn clean_text(raw: &str, fallback: &str, max_len: usize) -> String {
    let cleaned = raw.replace('\0', "");
    let trimmed = cleaned.trim();
    let chosen = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    chosen.chars().take(max_len).collect()
}

fn value_as_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn normalize_provider(obj: &Map<String, Value>) -> &'static str {
    let has = |key: &str| !value_as_string(obj.get(key)).trim().is_empty();
    let raw = ["provider", "source", "type"]
        .iter()
        .find_map(|k| {
            obj.get(*k)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if raw == "spotify" || has("spotifyId") || has("spotifyUri") {
        return "unsupported";
    }
    if raw == "local" || has("localFileId") || has("localKey") || has("localUrl") {
        return "local";
    }
    if raw == "qq" {
        return "qq";
    }
    if raw == "kugou" || has("hash") || has("fileHash") || has("audioHash") {
        return "kugou";
    }
    if raw == "qishui" {
        return "qishui";
    }
    "netease"
}

fn track_identity(track: &Map<String, Value>, provider: &str) -> Option<String> {
    let raw = match provider {
        "local" => ["localFileId", "localKey", "id"]
            .iter()
            .map(|k| value_as_string(track.get(*k)))
            .find(|s| !s.trim().is_empty())
            .map(|s| s.strip_prefix("local:").unwrap_or(&s).to_string()),
        "qq" => ["mid", "songmid", "id"]
            .iter()
            .map(|k| value_as_string(track.get(*k)))
            .find(|s| !s.trim().is_empty()),
        "kugou" => ["hash", "fileHash", "audioHash", "id"]
            .iter()
            .map(|k| value_as_string(track.get(*k)))
            .find(|s| !s.trim().is_empty()),
        "qishui" => ["id", "providerSongId", "trackId", "track_id"]
            .iter()
            .map(|k| value_as_string(track.get(*k)))
            .find(|s| !s.trim().is_empty()),
        _ => Some(value_as_string(track.get("id"))).filter(|s| !s.trim().is_empty()),
    }?;
    let val = clean_text(&raw, "", 512);
    if val.is_empty() {
        return None;
    }
    let normalized = if provider == "kugou" {
        val.to_ascii_lowercase()
    } else {
        val
    };
    Some(format!("{provider}:{normalized}"))
}

pub fn sanitize_track(input: &Value) -> Option<Value> {
    let src = input.as_object()?;
    let provider = normalize_provider(src);
    if provider == "unsupported" {
        return None;
    }
    let mut out = Map::new();
    for &field in TRACK_FIELDS {
        if let Some(val) = src.get(field)
            && !val.is_null()
            && val.as_str() != Some("")
        {
            out.insert(field.to_string(), val.clone());
        }
    }
    out.insert("provider".into(), Value::String(provider.into()));
    out.insert("source".into(), Value::String(provider.into()));
    if !out.contains_key("type") {
        let kind = match provider {
            "local" => "local",
            "qq" => "qq",
            _ => "song",
        };
        out.insert("type".into(), Value::String(kind.into()));
    }
    let name_src = value_as_string(out.get("name").or_else(|| out.get("title")));
    let name = clean_text(&name_src, "未知歌曲", 1000);
    let title_src = value_as_string(out.get("title"));
    let title = clean_text(&title_src, &name, 1000);
    let artist_src = value_as_string(out.get("artist"));
    let artist = clean_text(
        &artist_src,
        if provider == "local" {
            "本地文件"
        } else {
            "未知歌手"
        },
        1000,
    );
    out.insert("name".into(), Value::String(name));
    out.insert("title".into(), Value::String(title));
    out.insert("artist".into(), Value::String(artist));
    let identity = track_identity(&out, provider)?;
    // Imported Electron URLs carry a session-scoped mineradio-local:// handle.
    // Rebuild from the library key on every read, including prior migrations.
    if let Some(id) = identity.strip_prefix("local:")
        && id.len() == 24
        && id.bytes().all(|c| c.is_ascii_hexdigit())
    {
        out.insert("localFileId".into(), Value::String(id.to_owned()));
        out.insert("localKey".into(), Value::String(id.to_owned()));
        out.insert(
            "localUrl".into(),
            Value::String(format!("/api/local/audio/{id}")),
        );
    }
    out.insert("builtInIdentity".into(), Value::String(identity));
    let val = Value::Object(out);
    if serde_json::to_vec(&val).ok()?.len() > MAX_TRACK_BYTES {
        return None;
    }
    Some(val)
}

fn new_playlist_id() -> String {
    let mut bytes = [0u8; 12];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn summarize(p: &BuiltInPlaylist) -> BuiltInPlaylistSummary {
    let cover = p
        .tracks
        .first()
        .and_then(|t| t.get("cover").and_then(Value::as_str))
        .unwrap_or("")
        .to_string();
    BuiltInPlaylistSummary {
        id: p.id.clone(),
        name: p.name.clone(),
        track_count: p.tracks.len(),
        cover,
        created_at: p.created_at,
        updated_at: p.updated_at,
    }
}

pub struct BuiltInPlaylistLibrary {
    file_path: PathBuf,
    playlists: Vec<BuiltInPlaylist>,
}

impl BuiltInPlaylistLibrary {
    pub fn open(user_data_dir: impl AsRef<Path>) -> Self {
        let file_path = user_data_dir.as_ref().join(BUILT_IN_PLAYLIST_FILE);
        let playlists = Self::load(&file_path);
        Self {
            file_path,
            playlists,
        }
    }

    fn load(path: &Path) -> Vec<BuiltInPlaylist> {
        let Ok(raw) = fs::read_to_string(path) else {
            return Vec::new();
        };
        let Ok(store) = serde_json::from_str::<PlaylistStoreFile>(&raw) else {
            return Vec::new();
        };
        store
            .playlists
            .into_iter()
            .take(MAX_PLAYLISTS)
            .map(|mut pl| {
                let mut seen = HashSet::new();
                pl.tracks = pl
                    .tracks
                    .iter()
                    .take(MAX_TRACKS_PER_PLAYLIST)
                    .filter_map(sanitize_track)
                    .filter(|t| {
                        t.get("builtInIdentity")
                            .and_then(Value::as_str)
                            .map(|id| seen.insert(id.to_string()))
                            .unwrap_or(false)
                    })
                    .collect();
                pl
            })
            .collect()
    }

    fn save(&self) -> std::io::Result<()> {
        let store = PlaylistStoreFile {
            version: BUILT_IN_PLAYLIST_VERSION,
            playlists: self.playlists.clone(),
        };
        atomic_write_json(&self.file_path, &store)
    }

    pub fn list(&self) -> Vec<BuiltInPlaylistSummary> {
        self.playlists.iter().map(summarize).collect()
    }

    pub fn create(&mut self, name: &str) -> std::io::Result<BuiltInPlaylistSummary> {
        if self.playlists.len() >= MAX_PLAYLISTS {
            return Err(std::io::Error::other("PLAYLIST_LIMIT_REACHED"));
        }
        let now = now_ms();
        let pl = BuiltInPlaylist {
            id: new_playlist_id(),
            name: clean_text(name, "未命名歌单", 80),
            created_at: now,
            updated_at: now,
            tracks: Vec::new(),
        };
        let summary = summarize(&pl);
        self.playlists.insert(0, pl);
        self.save()?;
        Ok(summary)
    }

    pub fn rename(
        &mut self,
        id: &str,
        name: &str,
    ) -> std::io::Result<Option<BuiltInPlaylistSummary>> {
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) else {
            return Ok(None);
        };
        pl.name = clean_text(name, "未命名歌单", 80);
        pl.updated_at = now_ms();
        let summary = summarize(pl);
        self.save()?;
        Ok(Some(summary))
    }

    pub fn delete(&mut self, id: &str) -> std::io::Result<bool> {
        let before = self.playlists.len();
        self.playlists.retain(|p| p.id != id);
        if self.playlists.len() == before {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    pub fn read_page(&self, id: &str, offset: usize, limit: usize) -> Option<PlaylistPage> {
        let pl = self.playlists.iter().find(|p| p.id == id)?;
        let capped_limit = limit.clamp(1, 500);
        let tracks: Vec<_> = pl
            .tracks
            .iter()
            .skip(offset)
            .take(capped_limit)
            .cloned()
            .collect();
        let next_offset = offset.saturating_add(tracks.len());
        Some(PlaylistPage {
            ok: true,
            playlist: summarize(pl),
            total: pl.tracks.len(),
            offset,
            limit: capped_limit,
            next_offset,
            has_more: next_offset < pl.tracks.len(),
            tracks,
        })
    }

    pub fn add_track(&mut self, id: &str, raw_track: &Value) -> std::io::Result<bool> {
        self.add_track_result(id, raw_track).map(|(ok, _)| ok)
    }

    /// Return (accepted, duplicate) so the UI can distinguish an existing song.
    pub fn add_track_result(
        &mut self,
        id: &str,
        raw_track: &Value,
    ) -> std::io::Result<(bool, bool)> {
        let Some(track) = sanitize_track(raw_track) else {
            return Ok((false, false));
        };
        let identity = track
            .get("builtInIdentity")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) else {
            return Ok((false, false));
        };
        if pl
            .tracks
            .iter()
            .any(|t| t.get("builtInIdentity").and_then(Value::as_str) == Some(identity.as_str()))
        {
            return Ok((true, true));
        }
        if pl.tracks.len() >= MAX_TRACKS_PER_PLAYLIST {
            return Err(std::io::Error::other("TRACK_LIMIT_REACHED"));
        }
        pl.tracks.push(track);
        pl.updated_at = now_ms();
        self.save()?;
        Ok((true, false))
    }

    pub fn remove_track(&mut self, id: &str, index: usize) -> std::io::Result<bool> {
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        if index >= pl.tracks.len() {
            return Ok(false);
        }
        pl.tracks.remove(index);
        pl.updated_at = now_ms();
        self.save()?;
        Ok(true)
    }

    pub fn reorder_track(&mut self, id: &str, from: usize, to: usize) -> std::io::Result<bool> {
        let Some(pl) = self.playlists.iter_mut().find(|p| p.id == id) else {
            return Ok(false);
        };
        if from >= pl.tracks.len() || to >= pl.tracks.len() {
            return Ok(false);
        }
        let item = pl.tracks.remove(from);
        pl.tracks.insert(to, item);
        pl.updated_at = now_ms();
        self.save()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn playlists_reject_spotify_deduplicate_and_persist() {
        let dir = std::env::temp_dir().join(format!("mineradio-pl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let mut lib = BuiltInPlaylistLibrary::open(&dir);
        let pl = lib.create("测试歌单").unwrap();
        assert!(
            !lib.add_track(&pl.id, &json!({"provider": "spotify", "id": "1"}))
                .unwrap()
        );
        assert!(
            lib.add_track(
                &pl.id,
                &json!({"provider": "netease", "id": "101", "name": "晴天"})
            )
            .unwrap()
        );
        assert!(
            lib.add_track(
                &pl.id,
                &json!({"provider": "netease", "id": "101", "name": "晴天"})
            )
            .unwrap()
        );
        assert!(
            lib.add_track(
                &pl.id,
                &json!({"provider": "kugou", "hash": "ABCD", "name": "七里香"})
            )
            .unwrap()
        );

        assert_eq!(
            lib.add_track_result(
                &pl.id,
                &json!({"provider":"netease","id":"101","name":"晴天"})
            )
            .unwrap(),
            (true, true)
        );
        let reloaded = BuiltInPlaylistLibrary::open(&dir);
        let page = reloaded.read_page(&pl.id, 0, 50).unwrap();
        assert_eq!(page.total, 2);
        let first = serde_json::to_value(reloaded.read_page(&pl.id, 0, 1).unwrap()).unwrap();
        assert_eq!(first["nextOffset"], 1);
        assert_eq!(first["hasMore"], true);
        let last = reloaded.read_page(&pl.id, 1, 1).unwrap();
        assert_eq!(last.tracks[0]["provider"], "kugou");
        assert_eq!(last.next_offset, 2);
        assert!(!last.has_more);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_provider_hints_do_not_override_online_tracks() {
        let saved = sanitize_track(&json!({"provider":"","source":"qq","mid":"abc","qqId":42,
            "artistMid":"artist","localKey":"","hash":"","spotifyUri":null}))
        .unwrap();
        assert_eq!(saved["provider"], "qq");
        assert_eq!(saved["qqId"], 42);
        assert_eq!(saved["artistMid"], "artist");
    }
}
