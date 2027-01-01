// One-time, opt-in import of our Windows Electron profile. Never open the
// source database in place. The only web data read is Mineradio's own data.
use mineradio_core_types::{LOGIN_EASTER_EGG_GATE_VERSION, LoginEasterEggGate, atomic_write_json};
use serde_json::{Value, json};
#[cfg(windows)]
use std::path::PathBuf;
use std::{
    collections::{BTreeMap, HashSet},
    fs, io,
    path::Path,
};
type Settings = BTreeMap<String, String>;
const DONE: &str = "electron-import-v1.json";
const NATIVE: &str = "electron-import-native-v1.json";
const MB: u64 = 1024 * 1024;

fn plain(path: &Path) -> bool {
    let Ok(m) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    !m.is_symlink()
}
fn file(path: &Path, limit: u64) -> bool {
    plain(path)
        && path
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= limit)
}
fn read(p: &Path) -> Option<Value> {
    if !file(p, 64 * MB) {
        return None;
    }
    serde_json::from_slice(&fs::read(p).ok()?).ok()
}
fn copy_new(src: &Path, dst: &Path, limit: u64) -> io::Result<()> {
    if dst.try_exists()? || !file(src, limit) {
        return Ok(());
    }
    let mut temp = tempfile::NamedTempFile::new_in(dst.parent().unwrap())?;
    io::copy(&mut fs::File::open(src)?, temp.as_file_mut())?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(dst)?;
    Ok(())
}
fn merge(dir: &Path, name: &str, field: &str, key: &str, items: Vec<Value>) -> io::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let target = dir.join(name);
    let mut doc = if target.try_exists()? {
        let Some(doc) = read(&target) else {
            return Ok(());
        };
        doc
    } else if field.is_empty() {
        json!([])
    } else {
        json!({"version":1,field:[]})
    };
    let Some(list) = (if field.is_empty() {
        &mut doc
    } else {
        &mut doc[field]
    })
    .as_array_mut() else {
        return Ok(());
    };
    let id = |v: &Value| {
        if key.is_empty() {
            v.as_str()
        } else {
            v[key].as_str()
        }
        .unwrap_or_default()
        .to_owned()
    };
    let mut seen: HashSet<_> = list.iter().map(id).collect();
    let count = list.len();
    for item in items {
        let k = id(&item);
        if !k.is_empty() && seen.insert(k) {
            list.push(item)
        }
    }
    if list.len() == count {
        return Ok(());
    }
    if target.exists() {
        copy_new(&target, &dir.join(format!("before-import-{name}")), 64 * MB)?;
    }
    atomic_write_json(&target, &doc)
}
fn local_track(v: &Value) -> Option<Value> {
    let path = Path::new(v["audioPath"].as_str()?);
    if !path.is_absolute() || mineradio_audio::audio_mime_for_path(path).is_none() {
        return None;
    }
    let id = mineradio_audio::local_library::local_file_id(path);
    if v["id"] != id {
        return None;
    }
    let title = v["name"].as_str().unwrap_or_default();
    Some(
        json!({"id":format!("local:{id}"),"localFileId":id,"localPath":path,
      "localUrl":format!("/api/local/audio/{id}"),"provider":"local","source":"local","type":"local",
      "title":title,"name":title,"artist":v["artist"].as_str().unwrap_or_default(),
      "album":v["album"].as_str().unwrap_or_default(),"duration":v["duration"].as_f64().unwrap_or_default(),
      "size":v["size"].as_u64().unwrap_or_default(),"mtimeMs":v["mtimeMs"].as_f64().unwrap_or_default() as u64,
      "hasLyric":v["lyric"].as_str().is_some_and(|s|!s.is_empty())}),
    )
}
fn valid_gate(dir: &Path) -> bool {
    let p = dir.join("login-easter-egg.json");
    file(&p, MB)
        && read(&p).is_some_and(|v| v["cookieResetVersion"] == LOGIN_EASTER_EGG_GATE_VERSION)
        && LoginEasterEggGate::new(dir, vec![]).is_unlocked()
}
fn native(old: &Path, new: &Path) -> io::Result<()> {
    if new.join(NATIVE).exists() {
        return Ok(());
    }
    let array = |name: &str, key: &str| {
        read(&old.join(name))
            .and_then(|v| v[key].as_array().cloned())
            .unwrap_or_default()
    };
    let playlists = "built-in-playlists.json";
    merge(
        new,
        playlists,
        "playlists",
        "id",
        array(playlists, "playlists")
            .into_iter()
            .filter(|v| {
                serde_json::from_value::<mineradio_core_types::BuiltInPlaylist>(v.clone()).is_ok()
            })
            .collect(),
    )?;
    let library = "local-music-library.json";
    let records = array(library, "records");
    let mut tracks = vec![];
    for record in records {
        if let Some(track) = local_track(&record) {
            if let Some(lyric) = record["lyric"]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 512 * 1024)
            {
                let dest = new.join(format!(
                    "local-{}.lrc",
                    track["localFileId"].as_str().unwrap()
                ));
                if !dest.exists() {
                    mineradio_core_types::atomic_write_text(&dest, lyric)?
                }
            }
            tracks.push(track);
        }
    }
    merge(new, library, "tracks", "localFileId", tracks)?;
    let wp = "wallpaper-engine-library.json";
    let mut roots = vec![];
    for (key, is_file) in [("manualRoots", false), ("manualProjectFiles", true)] {
        for value in array(wp, key) {
            if let Some(s) = value.as_str() {
                let p = Path::new(s);
                // A package selection overrides the default scene in its directory.
                let package = p.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("pkg") || ext.eq_ignore_ascii_case("pak")
                });
                let Some(root) = (if is_file && !package {
                    p.parent()
                } else {
                    Some(p)
                }) else {
                    continue;
                };
                if root.is_absolute() && root.parent().is_some() {
                    roots.push(json!(root))
                }
            }
        }
    }
    merge(new, "wallpaper-folders.json", "", "", roots)?;
    let cache = "cache-settings.json";
    if !new.join(cache).exists()
        && let Some(v) = read(&old.join(cache))
        && let Some(p) = v["rootPath"]
            .as_str()
            .map(Path::new)
            .filter(|p| p.is_absolute() && p.parent().is_some())
    {
        atomic_write_json(&new.join(cache), &p)?;
    }
    for name in ["current-fx-autosave.json", "desktop-behavior.json"] {
        if read(&old.join(name)).is_some_and(|v| v.is_object()) {
            copy_new(&old.join(name), &new.join(name), 12 * MB)?;
        }
    }
    copy_new(
        &old.join("cuefield-feedback.jsonl"),
        &new.join("cuefield-feedback.jsonl"),
        64 * MB,
    )?;
    let journal = "listen-sync-journal.json";
    if let Some(doc) = read(&old.join(journal))
        && let Some(entries) = doc["entries"].as_object()
    {
        let mut keys: Vec<_> = entries
            .keys()
            .filter(|s| s.len() < 256)
            .map(|k| json!(k))
            .collect();
        keys.sort_by_key(|k| {
            entries[k.as_str().unwrap()]["submittedAt"]
                .as_u64()
                .unwrap_or_default()
        });
        merge(new, journal, "", "", keys)?;
    }
    // Only the app-owned session files understood by the four providers.
    // Do not export credentials, read browser cookie databases, or infer an
    // unlocked login gate from the existence of session files.
    if valid_gate(old) {
        let gate = "login-easter-egg.json";
        let fresh_lock = read(&new.join(gate)).is_some_and(|v| {
            v["unlocked"] == false
                && v["unlockedAt"].as_i64().unwrap_or(0) == 0
                && v["resetComplete"] == true
                && v["gateVersion"] == LOGIN_EASTER_EGG_GATE_VERSION
        });
        // Earlier Alpha builds initialize a locked profile before the user
        // has imported anything. Carry over a valid, explicitly approved
        // app login state only for an otherwise empty account profile.
        if fresh_lock
            && [".cookie", ".qq-cookie", ".kugou-cookie", ".qishui-cookie"]
                .iter()
                .all(|name| !new.join(name).exists())
        {
            copy_new(
                &new.join(gate),
                &new.join("before-import-login-easter-egg.json"),
                MB,
            )?;
            atomic_write_json(
                &new.join(gate),
                &read(&old.join(gate)).ok_or(io::ErrorKind::InvalidData)?,
            )?;
        } else {
            copy_new(&old.join(gate), &new.join(gate), MB)?;
        }
        if valid_gate(new) {
            for name in [".cookie", ".qq-cookie", ".kugou-cookie", ".qishui-cookie"] {
                copy_new(&old.join(name), &new.join(name), MB)?;
            }
        }
    }
    atomic_write_json(&new.join(NATIVE), &json!({"version":1}))
}

fn snapshot(from: &Path, to: &Path, depth: u8, remaining: &mut u64) -> io::Result<()> {
    if depth == 0 || !plain(from) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        if !plain(&src) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            snapshot(&src, &dst, depth - 1, remaining)?
        } else if src.is_file() && entry.file_name() != "LOCK" {
            *remaining = remaining
                .checked_sub(entry.metadata()?.len())
                .ok_or(io::ErrorKind::InvalidData)?;
            fs::copy(src, dst)?;
        }
    }
    Ok(())
}
fn decode(raw: &[u8]) -> Option<String> {
    match raw.split_first()? {
        (1, bytes) => Some(bytes.iter().map(|b| char::from(*b)).collect()),
        (0, bytes) if bytes.len() % 2 == 0 => String::from_utf16(
            &bytes
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect::<Vec<_>>(),
        )
        .ok(),
        _ => None,
    }
}
fn read_settings(src: &Path, new: &Path, port: u16) -> io::Result<Settings> {
    let mut values = Settings::new();
    if !src.join("CURRENT").is_file() {
        return Ok(values);
    }
    let tmp = tempfile::tempdir_in(new)?;
    snapshot(src, tmp.path(), 1, &mut (128 * MB))?;
    let current = fs::read_to_string(tmp.path().join("CURRENT"))?;
    if !current
        .trim()
        .strip_prefix("MANIFEST-")
        .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut db = rusty_leveldb::DB::open(
        tmp.path(),
        rusty_leveldb::Options {
            create_if_missing: false,
            ..Default::default()
        },
    )
    .map_err(|_| io::ErrorKind::InvalidData)?;
    for name in include_str!("legacy-settings.txt").lines() {
        let key = format!("_http://127.0.0.1:{port}\0\x01{name}");
        if let Some(raw) = db.get(key.as_bytes())
            && raw.len() <= 10 * MB as usize
            && let Some(value) = decode(&raw)
        {
            values.insert(name.to_owned(), value);
        }
    }
    Ok(values)
}
// Chromium stores the origin in DatabaseNameKey records too. Renaming the
// directory alone leaves WebView2 with two apparently empty databases.
// Only look up global name records in an isolated snapshot. Keep the
// original tables intact, including the browser-specific object key order.
struct MediaNames;
impl rusty_leveldb::Cmp for MediaNames {
    fn id(&self) -> &'static str {
        "idb_cmp1"
    }
    fn cmp(&self, a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        fn names(k: &[u8]) -> Option<(&[u8], &[u8])> {
            let bytes = k.strip_prefix(&[0, 0, 0, 0, 201])?;
            let (n, bytes) = bytes.split_first()?;
            let (origin, tail) = bytes.split_at_checked(*n as usize * 2)?;
            let (m, name) = tail.split_first()?;
            (name.len() == *m as usize * 2).then_some((origin, name))
        }
        match (names(a), names(b)) {
            (Some(x), Some(y)) => x.cmp(&y),
            _ => a.cmp(b),
        }
    }
    fn find_shortest_sep(&self, from: &[u8], _: &[u8]) -> Vec<u8> {
        from.to_vec()
    }
    fn find_short_succ(&self, key: &[u8]) -> Vec<u8> {
        key.to_vec()
    }
}
fn database_name(port: u16, name: &str) -> Vec<u8> {
    let mut key = vec![0, 0, 0, 0, 201];
    for text in [format!("http_127.0.0.1_{port}@1"), name.to_owned()] {
        // These two fixed ASCII names and the loopback origin are <128 units.
        key.push(text.len() as u8);
        key.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
    }
    key
}
fn rebind_media(dir: &Path, port: u16) -> io::Result<()> {
    if port == 38761 {
        return Ok(());
    }
    let invalid = |_| io::Error::from(io::ErrorKind::InvalidData);
    let tables = || -> io::Result<HashSet<_>> {
        fs::read_dir(dir)?
            .filter_map(|e| match e {
                Ok(f)
                    if f.path()
                        .extension()
                        .is_some_and(|x| x == "ldb" || x == "sst") =>
                {
                    Some(Ok(f.file_name()))
                }
                Err(e) => Some(Err(e)),
                _ => None,
            })
            .collect()
    };
    let original = tables()?;
    let mut db = rusty_leveldb::DB::open(
        dir,
        rusty_leveldb::Options {
            cmp: std::rc::Rc::new(Box::new(MediaNames)),
            create_if_missing: false,
            write_buffer_size: 64 * MB as usize,
            ..Default::default()
        },
    )
    .map_err(invalid)?;
    for name in [
        "mineradio-custom-background-v1",
        "mineradio-home-dashboard-video-v1",
    ] {
        let old = database_name(port, name);
        if let Some(value) = db.get(&old) {
            db.put(&database_name(38761, name), &value)
                .map_err(invalid)?;
            db.delete(&old).map_err(invalid)?;
        }
    }
    db.close().map_err(invalid)?;
    // Permit journal writes only. Discard the staged copy if the LevelDB
    // implementation attempted to reorganize Chromium's object tables.
    if original != tables()? {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
// Both engines use Chromium's per-origin IndexedDB tree. Only seed an
// unoccupied origin, staging metadata and binary blobs before startup.
fn media(session: &Path, new: &Path, port: u16) -> io::Result<()> {
    let src = session.join("IndexedDB");
    if !plain(&src) {
        return Ok(());
    }
    let dest = new.join("WebView2/EBWebView/Default/IndexedDB");
    let old_name = format!("http_127.0.0.1_{port}.indexeddb");
    let name = "http_127.0.0.1_38761.indexeddb";
    if !src.join(format!("{old_name}.leveldb")).is_dir()
        || dest.join(format!("{name}.leveldb")).exists()
    {
        return Ok(());
    }
    let tmp = tempfile::tempdir_in(new)?;
    let mut limit = 4096 * MB;
    for ext in ["blob", "leveldb"] {
        let from = src.join(format!("{old_name}.{ext}"));
        if from.is_dir() {
            snapshot(
                &from,
                &tmp.path().join(format!("{name}.{ext}")),
                8,
                &mut limit,
            )?;
        }
    }
    rebind_media(&tmp.path().join(format!("{name}.leveldb")), port)?;
    fs::create_dir_all(&dest)?;
    for ext in ["blob", "leveldb"] {
        let file = format!("{name}.{ext}");
        if tmp.path().join(&file).exists() && !dest.join(&file).exists() {
            fs::rename(tmp.path().join(&file), dest.join(file))?;
        }
    }
    Ok(())
}
fn migrate(old: &Path, new: &Path) -> io::Result<Settings> {
    fs::create_dir_all(new)?;
    if !plain(old) || !plain(new) || fs::canonicalize(old)? == fs::canonicalize(new)? {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if new.join(DONE).exists() {
        return Ok(Settings::new());
    }
    let port = read(&old.join("startup-state.json"))
        .and_then(|v| v["port"].as_u64())
        .filter(|n| (3000..=65535).contains(n))
        .unwrap_or(3000) as u16;
    let mut sessions = vec![];
    if let Some(v) = read(&old.join("cache-settings.json"))
        && let Some(path) = v["rootPath"]
            .as_str()
            .map(Path::new)
            .filter(|p| p.is_absolute())
    {
        sessions.push(path.join("chromium/Mineradio"));
    }
    #[cfg(windows)]
    sessions.push(PathBuf::from(r"D:\MineradioCache\chromium\Mineradio"));
    sessions.extend([
        old.join("cache/chromium/Mineradio"),
        old.join("cache-fallback/chromium/Mineradio"),
        old.to_path_buf(),
    ]);
    let mut settings = Settings::new();
    for session in sessions {
        let local = session.join("Local Storage");
        if !plain(&session) || !plain(&local) {
            continue;
        }
        for p in [port, 3000] {
            let data = read_settings(&local.join("leveldb"), new, p)?;
            if !data.is_empty()
                || session
                    .join(format!("IndexedDB/http_127.0.0.1_{p}.indexeddb.leveldb"))
                    .exists()
            {
                media(&session, new, p)?;
                settings = data;
                break;
            }
            if port == 3000 {
                break;
            }
        }
        if !settings.is_empty() {
            break;
        }
    }
    native(old, new)?;
    Ok(settings)
}
#[cfg(all(feature = "tauri-desktop", windows))]
pub fn startup(new: &Path) -> Option<Settings> {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
    let home = PathBuf::from(std::env::var_os("APPDATA")?);
    let old = home.join("Mineradio");
    if new != home.join("Mineradio-Rust-Trial")
        || !home.is_absolute()
        || !plain(&old)
        || new.join(DONE).exists()
        || ![
            "startup-state.json",
            "built-in-playlists.json",
            "current-fx-autosave.json",
            "login-easter-egg.json",
            "local-music-library.json",
            "desktop-behavior.json",
            "cache-settings.json",
            "wallpaper-engine-library.json",
        ]
        .iter()
        .any(|s| file(&old.join(s), 64 * MB))
    {
        return None;
    }
    if !new.join(NATIVE).exists() {
        let answer=MessageDialog::new().set_title("Mineradio · 导入旧版数据").set_description("检测到本机的旧版 Mineradio。请先退出旧版。是否导入本账户的登录会话、歌单、曲库、播放记录、壁纸和设置？\n\n只在本机复制，保留原版和新版已有内容。过期会话需重新登录。\n是：导入　否：不再询问　取消：下次再问").set_buttons(MessageButtons::YesNoCancel).show();
        if answer == MessageDialogResult::No {
            let _ = atomic_write_json(&new.join(DONE), &json!({"skipped":true}));
        }
        if answer != MessageDialogResult::Yes {
            return None;
        }
    }
    match migrate(&old, new) {
        Ok(data) => Some(data),
        Err(_) => {
            MessageDialog::new()
                .set_title("Mineradio")
                .set_description(
                    "导入未完成，旧版数据仍保留。请退出旧版，检查磁盘空间和目录权限，重启后重试。",
                )
                .show();
            None
        }
    }
}
#[cfg(feature = "tauri-desktop")]
#[tauri::command]
pub fn legacy_import_complete(
    state: tauri::State<'_, std::sync::Arc<crate::desktop_core::DesktopCore>>,
    count: usize,
) -> Result<(), String> {
    let dir = &state.paths.user_data_dir;
    if !dir.join(NATIVE).is_file() {
        return Err("没有待完成的导入".into());
    }
    atomic_write_json(&dir.join(DONE), &json!({"version":1,"settings":count}))
        .map_err(|_| "无法记录导入状态".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_owned_data_is_imported_once_without_replacing_existing_records() {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("Mineradio");
        let new = root.path().join("Mineradio-Rust-Trial");
        let write = |d: &Path, n: &str, v: Value| atomic_write_json(&d.join(n), &v).unwrap();
        let song = old.join("音乐.mp3");
        let id = mineradio_audio::local_library::local_file_id(&song);
        write(
            &old,
            "local-music-library.json",
            json!({"version":1,"records":[{"audioPath":song,"id":id,"name":"歌","lyric":"[00:00]歌词"},{"audioPath":song,"id":"bad"}]}),
        );
        let pl = |id: &str, name: &str| json!({"id":id,"name":name,"createdAt":1,"updatedAt":2,"tracks":[{"id":15,"name":"One"}]});
        write(
            &old,
            "built-in-playlists.json",
            json!({"version":1,"playlists":[pl("a","old"),pl("b","imported")]}),
        );
        write(
            &new,
            "built-in-playlists.json",
            json!({"version":1,"playlists":[pl("a","keep")]}),
        );
        write(
            &old,
            "wallpaper-engine-library.json",
            json!({"manualRoots":[old.join("wall")],"manualProjectFiles":[old.join("scene/project.json"),old.join("another/custom.pak")]}),
        );
        write(
            &old,
            "cache-settings.json",
            json!({"rootPath":old.join("cache")}),
        );
        write(
            &old,
            "listen-sync-journal.json",
            json!({"entries":{"example":{"submittedAt":101}}}),
        );
        write(
            &old,
            "desktop-behavior.json",
            json!({"closeBehavior":"tray"}),
        );
        write(
            &old,
            "login-easter-egg.json",
            json!({"gateVersion":LOGIN_EASTER_EGG_GATE_VERSION,"cookieResetVersion":LOGIN_EASTER_EGG_GATE_VERSION,"unlocked":true,"resetComplete":true}),
        );
        fs::write(old.join(".cookie"), "synthetic").unwrap();
        fs::write(old.join(".qq-cookie"), "synthetic-old").unwrap();
        fs::write(new.join(".qq-cookie"), "synthetic-new").unwrap();
        fs::write(old.join(".other"), "ignored").unwrap();
        migrate(&old, &new).unwrap();
        assert!(valid_gate(&new));
        assert_eq!(
            fs::read_to_string(new.join(".qq-cookie")).unwrap(),
            "synthetic-new"
        );
        assert!(!new.join(".other").exists());
        assert_eq!(
            read(&new.join("wallpaper-folders.json")).unwrap(),
            json!([
                old.join("wall"),
                old.join("scene"),
                old.join("another/custom.pak")
            ])
        );
        assert_eq!(
            read(&new.join("listen-sync-journal.json")).unwrap(),
            json!(["example"])
        );
        assert_eq!(
            read(&new.join("cache-settings.json")).unwrap(),
            json!(old.join("cache"))
        );
        let core = crate::desktop_core::DesktopCore::new(
            mineradio_core_types::AppPaths::from_user_data_dir(&new),
        );
        assert_eq!(core.get_close_behavior(), "tray");
        let list = core.playlists.lock().unwrap().list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "keep");
        assert_eq!(list[1].track_count, 1);
        let lib = core.local_library.lock().unwrap();
        assert_eq!(lib.list().len(), 1);
        assert_eq!(lib.read_companion_lyric(&id).unwrap(), "[00:00]歌词");
        fs::remove_file(new.join(".cookie")).unwrap();
        migrate(&old, &new).unwrap();
        assert!(!new.join(".cookie").exists());
        assert!(old.join(".cookie").exists());
    }
    #[test]
    fn scoped_storage_reads_unicode_and_never_opens_the_original_database_for_writes() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Local Storage/leveldb");
        fs::create_dir_all(&dir).unwrap();
        let new = root.path().join("new");
        fs::create_dir(&new).unwrap();
        {
            let mut db = rusty_leveldb::DB::open(&dir, Default::default()).unwrap();
            let mut raw = vec![0];
            raw.extend("中文🎧".encode_utf16().flat_map(u16::to_le_bytes));
            db.put(
                b"_http://127.0.0.1:3001\0\x01mineradio-search-history",
                &raw,
            )
            .unwrap();
            db.put(b"_http://127.0.0.1:3001\0\x01unrelated", b"\x01excluded")
                .unwrap();
            db.put(
                b"_http://127.0.0.1:3000\0\x01apex-player-volume",
                b"\x010.5",
            )
            .unwrap();
            db.flush().unwrap();
        }
        let current = fs::read(dir.join("CURRENT")).unwrap();
        let settings = read_settings(&dir, &new, 3001).unwrap();
        assert_eq!(settings.len(), 1);
        assert_eq!(settings["mineradio-search-history"], "中文🎧");
        assert_eq!(
            read_settings(&dir, &new, 3000).unwrap()["apex-player-volume"],
            "0.5"
        );
        assert_eq!(fs::read(dir.join("CURRENT")).unwrap(), current);
    }
    #[test]
    fn media_names_follow_the_new_origin_and_keep_the_database_ids() {
        let tmp = tempfile::tempdir().unwrap();
        let options = || rusty_leveldb::Options {
            cmp: std::rc::Rc::new(Box::new(MediaNames)),
            ..Default::default()
        };
        let name = "mineradio-custom-background-v1";
        {
            let mut db = rusty_leveldb::DB::open(tmp.path(), options()).unwrap();
            db.put(&database_name(3001, name), &[7]).unwrap();
            db.close().unwrap();
        }
        rebind_media(tmp.path(), 3001).unwrap();
        let mut db = rusty_leveldb::DB::open(tmp.path(), options()).unwrap();
        assert_eq!(db.get(&database_name(38761, name)).unwrap().as_ref(), &[7]);
        assert!(db.get(&database_name(3001, name)).is_none());
    }
    #[test]
    fn invalid_or_locked_profile_cannot_supply_sessions() {
        let old = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        fs::write(old.path().join(".cookie"), "synthetic").unwrap();
        fs::write(old.path().join("login-easter-egg.json"), "{}").unwrap();
        native(old.path(), new.path()).unwrap();
        assert!(!new.path().join(".cookie").exists());
    }
}
