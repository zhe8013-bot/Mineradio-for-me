// Work only on a private copy. Keep all archive offsets unchanged.
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};
// Parse just the PKGV directory. The on-disk path should not read megabytes
// of unrelated texture data to decide whether a mute copy is necessary.
fn directory_range(reader: impl Read, size: usize, limit: u64) -> Option<std::ops::Range<usize>> {
    fn number(reader: &mut impl Read) -> Option<usize> {
        let mut raw = [0u8; 4];
        reader.read_exact(&mut raw).ok()?;
        Some(u32::from_le_bytes(raw) as usize)
    }
    let mut reader = reader.take(limit);
    if number(&mut reader)? != 8 {
        return None;
    }
    let mut header = [0; 8];
    reader.read_exact(&mut header).ok()?;
    if !header.starts_with(b"PKGV") || !header[4..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let count = number(&mut reader)?;
    if count > 100000 {
        return None;
    }
    let mut scene = None;
    let mut key = [0u8; 4096];
    for _ in 0..count {
        let n = number(&mut reader)?;
        if n == 0 || n > key.len() {
            return None;
        }
        reader.read_exact(&mut key[..n]).ok()?;
        let offset = number(&mut reader)?;
        let len = number(&mut reader)?;
        if key[..n].eq_ignore_ascii_case(b"scene.json") {
            if scene.is_some() || len > 16 * 1024 * 1024 {
                return None;
            }
            scene = Some((offset, len));
        }
    }
    let (offset, len) = scene?;
    let start = ((limit - reader.limit()) as usize).checked_add(offset)?;
    let end = start.checked_add(len)?;
    (end <= size).then_some(start..end)
}
fn scene_range(index: &[u8], size: usize) -> Option<std::ops::Range<usize>> {
    directory_range(index, size, index.len() as u64)
}
fn silence(v: &mut Value) -> bool {
    match v {
        Value::Array(rows) => rows
            .iter_mut()
            .fold(false, |changed, row| silence(row) || changed),
        Value::Object(obj) => {
            let audio = obj
                .get("sound")
                .is_some_and(|v| v.is_array() || v.is_string());
            if audio {
                obj.insert("startsilent".into(), true.into());
                obj.insert("volume".into(), 0.into());
            }
            obj.values_mut()
                .fold(audio, |changed, row| silence(row) || changed)
        }
        _ => false,
    }
}
fn patch(scene: &[u8]) -> Option<Vec<u8>> {
    let mut value: Value =
        serde_json::from_slice(scene.strip_prefix(&[239, 187, 191]).unwrap_or(scene)).ok()?;
    if !silence(&mut value) {
        return None;
    }
    let mut bytes = serde_json::to_vec(&value).ok()?;
    if bytes.len() > scene.len() {
        return None;
    }
    bytes.resize(scene.len(), b' ');
    Some(bytes)
}
pub fn mute_in_memory(package: &mut [u8]) {
    if let Some(range) = scene_range(package, package.len())
        && let Some(replacement) = patch(&package[range.clone()])
    {
        package[range].copy_from_slice(&replacement);
    }
}
pub struct Staged {
    directory: PathBuf,
    package: PathBuf,
}

fn manifest_package(project: &Value) -> Option<&str> {
    let file = project["file"].as_str()?.rsplit(['/', '\\']).next()?;
    let extension = file.rsplit_once('.')?.1;
    (extension.eq_ignore_ascii_case("pkg") || extension.eq_ignore_ascii_case("pak")).then_some(file)
}

pub fn needs_package_alias(path: &Path, project: &Value) -> bool {
    let file = manifest_package(project).unwrap_or("scene.pkg");
    !path
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case(file))
}
impl Staged {
    pub fn project(&self) -> PathBuf {
        self.directory.join("project.json")
    }
    pub fn create(
        dir: PathBuf,
        path: &Path,
        mut project: Value,
        settings: &Value,
    ) -> io::Result<Self> {
        let mut source = fs::File::open(path)?;
        let size = source.metadata()?.len();
        if size > 512 * 1024 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let range = directory_range(
            io::BufReader::with_capacity(32768, &mut source),
            size as usize,
            8 * 1024 * 1024,
        );
        // A hand-picked .pak can differ from the package implied by
        // project.json. Make the selected file the staged scene in that case,
        // even when there are no editable audio objects.
        let mut changed = needs_package_alias(path, &project);
        if let Some(props) = project
            .pointer_mut("/general/properties")
            .and_then(Value::as_object_mut)
        {
            for (k, v) in settings.as_object().into_iter().flatten() {
                if let Some(p) = props
                    .get_mut(k)
                    .filter(|p| p.is_object() && p["value"] != *v)
                {
                    p["value"] = v.clone();
                    changed = true;
                }
            }
        }
        let replacement = if let Some(range) = range {
            source.seek(SeekFrom::Start(range.start as u64))?;
            let mut data = vec![0; range.len()];
            source.read_exact(&mut data)?;
            patch(&data).map(|bytes| (range.start, bytes))
        } else {
            None
        };
        if !changed && replacement.is_none() {
            return Err(io::ErrorKind::Unsupported.into());
        }
        // Keep a declared .pak filename, but never recreate manifest directories.
        let name = match manifest_package(&project) {
            Some(file)
                if file.len() <= 180
                    && file
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_. -".contains(&b)) =>
            {
                file
            }
            _ => "scene.pkg",
        };
        fs::create_dir(&dir)?;
        let stage = Self {
            package: dir.join(name),
            directory: dir,
        };
        if manifest_package(&project).is_some() {
            project["file"] = name.into();
        }
        let mut out = fs::File::create_new(&stage.package)?;
        source.rewind()?;
        if io::copy(&mut source.take(size), &mut out)? != size {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if let Some((start, bytes)) = replacement {
            out.seek(SeekFrom::Start(start as u64))?;
            out.write_all(&bytes)?;
        }
        fs::File::create_new(stage.project())?.write_all(project.to_string().as_bytes())?;
        Ok(stage)
    }
}
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.project());
        let _ = fs::remove_file(&self.package);
        let _ = fs::remove_dir(&self.directory);
    }
}
#[test]
fn only_scene_json_changes_and_source_is_preserved() {
    let mut data = Vec::new();
    let mut blob = |b: &[u8]| {
        data.extend((b.len() as u32).to_le_bytes());
        data.extend(b);
    };
    blob(b"PKGV0001");
    blob(b"x");
    data.pop();
    data.extend(10u32.to_le_bytes());
    data.extend(b"scene.json");
    data.extend(0u32.to_le_bytes());
    data.extend(128u32.to_le_bytes());
    let start = data.len();
    data.extend(br#"{"objects":[{"sound":"fixture"}]}"#);
    data.resize(start + 128, b' ');
    data.extend(b"other");
    let original = data.clone();
    let mut cursor = io::Cursor::new(&original);
    assert_eq!(
        directory_range(&mut cursor, original.len(), 8 * 1024 * 1024),
        Some(start..start + 128)
    );
    assert_eq!(cursor.position(), start as u64);
    assert!(directory_range(original.as_slice(), original.len(), start as u64 - 1).is_none());
    mute_in_memory(&mut data);
    assert_eq!(&original[..start], &data[..start]);
    assert_eq!(&data[start + 128..], b"other");
    let value: Value = serde_json::from_slice(&data[start..start + 128]).unwrap();
    assert_eq!(value["objects"][0]["startsilent"], true);
    assert_eq!(value["objects"][0]["volume"], 0);
    for n in 0..start + 128 {
        assert!(scene_range(&original[..n], n).is_none())
    }
    let root = std::env::temp_dir().join(format!("mr-silent-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let file = root.join("input.pkg");
    fs::write(&file, &original).unwrap();
    let stage = Staged::create(
        root.join("copy"),
        &file,
        serde_json::json!({"file":"input.pkg"}),
        &Value::Null,
    )
    .unwrap();
    let manifest: Value = serde_json::from_slice(&fs::read(stage.project()).unwrap()).unwrap();
    assert_eq!(manifest["file"], "input.pkg");
    assert_eq!(fs::read(root.join("copy/input.pkg")).unwrap(), data);
    drop(stage);
    assert!(!root.join("copy").exists());
    assert_eq!(fs::read(&file).unwrap(), original);
    fs::remove_file(file).unwrap();
    fs::remove_dir(root).unwrap();
}
