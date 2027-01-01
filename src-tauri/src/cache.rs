use mineradio_core_types::{AppPaths, atomic_write_json, atomic_write_text};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

const FOLDER: &str = "Mineradio-Trial-Cache";
// An imported root may also contain Electron's session data under chromium/.
const WEBVIEW_CACHE: &str = "chromium/webview2-cache";
const ENTRY_BYTES: u64 = 1024 * 1024;
const LYRICS_BYTES: u64 = 96 * ENTRY_BYTES;

pub fn selected_root(dir: PathBuf) -> PathBuf {
    if dir
        .file_name()
        .is_some_and(|p| p.eq_ignore_ascii_case(FOLDER))
    {
        dir
    } else {
        dir.join(FOLDER)
    }
}

fn prepare(root: &Path, beat_override: bool) -> io::Result<()> {
    if !root.is_absolute()
        || root.parent().is_none()
        || root
            .to_str()
            .is_none_or(|s| s.contains(['"', '\r', '\n', '\0']))
    {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "缓存目录无效"));
    }
    for name in ["lyrics", "wallpaper-engine", WEBVIEW_CACHE, "beatmaps"] {
        if name == "beatmaps" && beat_override {
            continue;
        }
        let path = root.join(name);
        fs::create_dir_all(&path)?;
        tempfile::NamedTempFile::new_in(path)?.close()?;
    }
    Ok(())
}

// WebView2 and the HTTP server bind their paths at startup. The other two
// caches look up their root on every new request.
pub struct Cache {
    root: Mutex<Option<PathBuf>>,
    startup_root: Option<PathBuf>,
    beat_override: bool,
    unavailable: Mutex<Option<PathBuf>>,
    lyric_writer: Mutex<()>,
}

impl Cache {
    pub fn open(paths: &mut AppPaths, beat_override: bool) -> Self {
        let mut root: Option<PathBuf> = fs::read(paths.cache_settings_file())
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok());
        let unavailable = root.take_if(|p| prepare(p, beat_override).is_err());
        if !beat_override {
            paths.beatmap_cache_dir = root
                .as_ref()
                .map(|p| p.join("beatmaps"))
                .unwrap_or_else(|| paths.beatmap_cache_dir.with_file_name("beatmaps-trial"));
        }
        Self {
            startup_root: root.clone(),
            root: Mutex::new(root),
            beat_override,
            unavailable: Mutex::new(unavailable),
            lyric_writer: Mutex::new(()),
        }
    }

    pub fn set(&self, paths: &AppPaths, root: PathBuf) -> io::Result<()> {
        prepare(&root, self.beat_override)?;
        let mut current = self.root.lock().unwrap();
        atomic_write_json(&paths.cache_settings_file(), &root)?;
        *current = Some(root);
        *self.unavailable.lock().unwrap() = None;
        Ok(())
    }

    pub fn browser_args(&self) -> String {
        // Supplying arguments replaces Wry's defaults. Use identical options
        // for every window sharing the main WebView2 profile.
        let mut args = String::from(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows",
        );
        if let Some(root) = &self.startup_root {
            args.push_str(&format!(
                " --disk-cache-dir=\"{}\"",
                root.join(WEBVIEW_CACHE).display()
            ));
        }
        args
    }

    pub fn scenes(&self, paths: &AppPaths) -> PathBuf {
        self.root
            .lock()
            .unwrap()
            .as_ref()
            .unwrap_or(&paths.user_data_dir)
            .join("wallpaper-engine")
    }

    pub fn snapshot(&self, paths: &AppPaths) -> Value {
        let root = self.root.lock().unwrap().clone();
        let user = &paths.user_data_dir;
        let lyrics = lyric_dir(paths, root.as_deref());
        let scenes = root.as_ref().unwrap_or(user).join("wallpaper-engine");
        let browser = self
            .startup_root
            .as_ref()
            .map(|p| p.join(WEBVIEW_CACHE))
            .unwrap_or_else(|| user.join("WebView2/EBWebView/Default/Cache"));
        let beats = &paths.beatmap_cache_dir;
        let [lyric_bytes, beat_bytes, web_bytes, scene_bytes, user_bytes] =
            usage([&lyrics, beats, &browser, &scenes, user]);
        json!({"ok":true,"rootPath":root,"settings":{
            "rootPath":root.as_ref().unwrap_or(user),"userDataPath":user,
            "lyricsPath":lyrics,"activeBeatmapsPath":beats,"activeChromiumPath":browser,
            "activeWallpaperEnginePath":scenes,"beatmapsOverridden":self.beat_override,
            "unavailableRoot":*self.unavailable.lock().unwrap(),
            "restartRequired":root != self.startup_root,"trial":true
        },"usage":{
            "lyricsBytes":lyric_bytes,"beatmapsBytes":beat_bytes,"chromiumBytes":web_bytes,
            "userDataBytes":user_bytes,"wallpaperEngineBytes":scene_bytes,
            "totalManagedBytes":lyric_bytes+beat_bytes+web_bytes+scene_bytes+user_bytes
        }})
    }

    pub fn lyric(&self, paths: &AppPaths, key: &str, payload: Option<Value>) -> io::Result<Value> {
        if key.is_empty() || key.len() > 4096 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "INVALID_KEY"));
        }
        let dir = lyric_dir(paths, self.root.lock().unwrap().as_deref());
        let file = dir.join(format!("{:x}.json", Sha256::digest(key.as_bytes())));
        if let Some(payload) = payload {
            if !payload.is_object() {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "INVALID_LYRIC"));
            }
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let record = json!({"version":1,"cachedAt":now,"payload":payload}).to_string();
            if record.len() as u64 > ENTRY_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "LYRIC_CACHE_ENTRY_TOO_LARGE",
                ));
            }
            let _writer = self.lyric_writer.lock().unwrap();
            atomic_write_text(&file, &record)?;
            prune(&dir, LYRICS_BYTES);
            return Ok(json!({"ok":true}));
        }
        let miss = json!({"ok":true,"hit":false});
        let Ok(input) = fs::File::open(&file) else {
            return Ok(miss);
        };
        // Earlier Rust releases stored bare objects of up to 2 MiB.
        if input.metadata()?.len() > 2 * ENTRY_BYTES {
            return Ok(miss);
        }
        let Ok(mut record) = serde_json::from_reader::<_, Value>(&input) else {
            return Ok(miss);
        };
        if !record.is_object() {
            return Ok(miss);
        }
        if record.get("payload").is_some() || record.get("cachedAt").is_some() {
            if record["version"] != 1 || !record["payload"].is_object() {
                return Ok(miss);
            }
            record["cachedAt"] = record["cachedAt"].as_u64().unwrap_or_default().into();
        } else {
            record = json!({"payload":record,"cachedAt":0});
        }
        let _ = fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .and_then(|f| f.set_modified(SystemTime::now()));
        record["ok"] = json!(true);
        record["hit"] = json!(true);
        Ok(record)
    }
}

fn lyric_dir(paths: &AppPaths, root: Option<&Path>) -> PathBuf {
    root.map(|p| p.join("lyrics"))
        .unwrap_or_else(|| paths.lyric_cache_dir())
}

fn prune(dir: &Path, limit: u64) {
    let mut total = 0;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("json"))
            || !path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || reparse(&meta) {
            continue;
        }
        total += meta.len();
        files.push((
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            meta.len(),
            path,
        ));
    }
    if total <= limit {
        return;
    }
    files.sort_unstable();
    for (_, size, path) in files {
        if total <= limit {
            break;
        }
        if fs::remove_file(path).is_ok() {
            total -= size;
        }
    }
}

fn reparse(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

// Stop at nested managed roots. Never recurse through a link or junction.
fn usage<const N: usize>(roots: [&Path; N]) -> [u64; N] {
    let roots = roots.map(|p| p.canonicalize().unwrap_or_else(|_| p.to_owned()));
    let mut bytes = [0; N];
    for (i, root) in roots.iter().enumerate() {
        if roots[..i].contains(root) {
            continue;
        }
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                if reparse(&meta) {
                    continue;
                }
                if meta.is_file() {
                    bytes[i] += meta.len();
                } else if meta.is_dir() && !roots.contains(&entry.path()) {
                    stack.push(entry.path());
                }
            }
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_change_separates_live_caches_and_startup_consumers() {
        let tmp = tempfile::tempdir().unwrap();
        let user = tmp.path().join("profile");
        let target = selected_root(user.join("中文 path"));
        assert_eq!(selected_root(target.clone()), target);
        let mut paths = AppPaths::from_user_data_dir(&user);
        let cache = Cache::open(&mut paths, false);
        let initial = cache.snapshot(&paths);
        let profile = user.join("WebView2/EBWebView/Default");
        fs::create_dir_all(profile.join("Cache")).unwrap();
        fs::write(profile.join("Cache/data"), [0; 7]).unwrap();
        fs::write(profile.join("other"), [0; 17]).unwrap();
        cache.set(&paths, target.clone()).unwrap();
        assert_eq!(cache.scenes(&paths), target.join("wallpaper-engine"));
        cache
            .lyric(&paths, "x", Some(json!({"lyric":"test"})))
            .unwrap();
        let later = cache.snapshot(&paths);
        assert_eq!(later["settings"]["restartRequired"], true);
        for key in ["activeChromiumPath", "activeBeatmapsPath"] {
            assert_eq!(later["settings"][key], initial["settings"][key]);
        }
        assert_eq!(later["usage"]["chromiumBytes"], 7);
        assert!(later["usage"]["lyricsBytes"].as_u64().unwrap() > 0);
        assert_eq!(
            later["usage"]["userDataBytes"],
            17 + fs::metadata(paths.cache_settings_file()).unwrap().len()
        );
        fs::write(target.join("chromium/other-profile"), [0; 23]).unwrap();
        fs::write(target.join(WEBVIEW_CACHE).join("data"), [0; 13]).unwrap();
        let reopened = Cache::open(&mut paths, false);
        assert_eq!(reopened.snapshot(&paths)["usage"]["chromiumBytes"], 13);
        assert!(reopened.browser_args().contains(&format!(
            "--disk-cache-dir=\"{}\"",
            target.join(WEBVIEW_CACHE).display()
        )));
        assert_eq!(paths.beatmap_cache_dir, target.join("beatmaps"));
        assert_eq!(
            reopened.snapshot(&paths)["settings"]["restartRequired"],
            false
        );
        assert_eq!(
            reopened.lyric(&paths, "x", None).unwrap()["payload"]["lyric"],
            "test"
        );
        let blocked = tmp.path().join("file");
        fs::write(&blocked, b"").unwrap();
        assert!(reopened.set(&paths, blocked.clone()).is_err());
        assert_eq!(reopened.scenes(&paths), target.join("wallpaper-engine"));
        atomic_write_json(&paths.cache_settings_file(), &blocked).unwrap();
        let fallback = Cache::open(&mut paths, true);
        assert_eq!(
            fallback.snapshot(&paths)["settings"]["unavailableRoot"],
            json!(blocked)
        );
        assert!(!fallback.browser_args().contains("--disk-cache-dir"));
    }

    #[test]
    fn beat_override_does_not_hide_pending_browser_change() {
        let tmp = tempfile::tempdir().unwrap();
        let mut paths = AppPaths::from_user_data_dir(tmp.path());
        let beats = paths.beatmap_cache_dir.clone();
        let cache = Cache::open(&mut paths, true);
        cache
            .set(&paths, selected_root(tmp.path().to_owned()))
            .unwrap();
        assert_eq!(cache.snapshot(&paths)["settings"]["restartRequired"], true);
        let _reopened = Cache::open(&mut paths, true);
        assert_eq!(paths.beatmap_cache_dir, beats);
    }

    #[test]
    fn lyric_compatibility_quota_and_unrelated_files() {
        let tmp = tempfile::tempdir().unwrap();
        let mut paths = AppPaths::from_user_data_dir(tmp.path());
        let cache = Cache::open(&mut paths, false);
        let dir = paths.lyric_cache_dir();
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{:x}.json", Sha256::digest(b"x")));
        let payload = json!({"lrc":{"lyric":"test"}});
        for record in [
            payload.clone(),
            json!({"version":1,"cachedAt":10,"payload":payload}),
        ] {
            atomic_write_json(&file, &record).unwrap();
            assert_eq!(cache.lyric(&paths, "x", None).unwrap()["payload"], payload);
        }
        assert!(
            cache
                .lyric(
                    &paths,
                    "x",
                    Some(json!({"data":"a".repeat(ENTRY_BYTES as usize)}))
                )
                .is_err()
        );
        let other = dir.join("other.json");
        fs::write(&other, b"keep").unwrap();
        let old = dir.join(format!("{}.json", "a".repeat(64)));
        fs::write(&old, [0; 256]).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(SystemTime::UNIX_EPOCH)
            .unwrap();
        prune(&dir, fs::metadata(&file).unwrap().len());
        assert!(file.exists() && other.exists() && !old.exists());
    }

    #[test]
    fn nested_directories_and_aliases_count_once() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("nested");
        let b = a.join("more");
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("one"), [0; 3]).unwrap();
        fs::write(b.join("two"), [0; 4]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(tmp.path(), b.join("loop")).unwrap();
        assert_eq!(usage([tmp.path(), &a, &b, &a]), [0, 3, 4, 0]);
    }
}
