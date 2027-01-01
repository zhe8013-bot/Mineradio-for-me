use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
const MB: u64 = 1048576;

#[cfg(windows)]
pub fn display_fps(device: &str) -> Option<u32> {
    use windows::{
        Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW},
        core::PCWSTR,
    };
    let name: Vec<u16> = device.encode_utf16().chain([0]).collect();
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    // Tauri's Windows monitor name is the GDI device name from MONITORINFOEX.
    let found =
        unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode) };
    (found.as_bool() && mode.dmDisplayFrequency > 1).then(|| mode.dmDisplayFrequency.clamp(24, 240))
}
fn allowed(namespace: &str, path: &str) -> bool {
    if path.len() > 1024
        || path
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':' | '%'))
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == ".." || s.ends_with([' ', '.']))
    {
        return false;
    }
    let path = path.to_ascii_lowercase();
    let Some(ext) = Path::new(&path).extension().and_then(|v| v.to_str()) else {
        return false;
    };
    match namespace{
 "project"=>"pkg pak json tex mdl js vert frag h glsl png jpg jpeg webp gif mp4 webm wav ogg mp3 ttf otf woff woff2".split_whitespace().any(|s|s==ext),
 "builtin"=>path.starts_with("materials/")&&ext=="tex"||path.starts_with("fonts/")&&matches!(ext,"ttf"|"otf"|"woff"|"woff2"),
 _=>false,
 }
}
pub struct Resources {
    pub id: String,
    pub root: PathBuf,
    pub builtin: Option<PathBuf>,
}
impl Resources {
    pub fn read(&self, namespace: &str, path: &str) -> Result<Vec<u8>, String> {
        if !allowed(namespace, path) {
            return Err("SCENE_PATH_DENIED".into());
        }
        let root = if namespace == "project" {
            &self.root
        } else if let Some(dir) = &self.builtin {
            dir
        } else {
            return Ok(vec![]);
        };
        let file = match root.join(path).canonicalize() {
            Ok(p) => p,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(_) => return Err("SCENE_PATH_DENIED".into()),
        };
        if !file.starts_with(root) || !file.is_file() {
            return Err("SCENE_PATH_DENIED".into());
        }
        let max = if matches!(
            file.extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .as_str(),
            "pkg" | "pak"
        ) {
            512 * MB
        } else {
            128 * MB
        };
        let handle = fs::File::open(&file).map_err(|_| "SCENE_READ_FAILED")?;
        let len = handle.metadata().map_err(|_| "SCENE_READ_FAILED")?.len();
        if len > max {
            return Err("SCENE_RESOURCE_LIMIT".into());
        }
        let mut data = Vec::with_capacity(len as usize);
        handle
            .take(len)
            .read_to_end(&mut data)
            .map_err(|_| "SCENE_READ_FAILED")?;
        if data.len() as u64 != len {
            return Err("SCENE_READ_FAILED".into());
        }
        if file
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pkg") || ext.eq_ignore_ascii_case("pak"))
        {
            crate::silent_scene::mute_in_memory(&mut data);
        }
        Ok(data)
    }
    pub fn names(&self) -> Result<Vec<String>, String> {
        let Some(root) = &self.builtin else {
            return Ok(vec![]);
        };
        let base = root.join("materials");
        if !base.is_dir() || base.canonicalize().ok().as_ref() != Some(&base) {
            return Ok(vec![]);
        }
        let mut stack = vec![base.clone()];
        let mut names = vec![];
        let mut scanned = 0;
        while let Some(dir) = stack.pop() {
            for file in fs::read_dir(dir)
                .map_err(|_| "SCENE_INDEX_FAILED")?
                .flatten()
            {
                scanned += 1;
                if scanned > 100000 || names.len() >= 10000 {
                    return Err("SCENE_BUILTIN_LIMIT".into());
                }
                let p = file.path();
                if p.canonicalize().ok().as_ref() != Some(&p) {
                    continue;
                }
                if p.is_dir() {
                    stack.push(p)
                } else if p.extension().is_some_and(|v| v == "tex") {
                    names.push(
                        p.strip_prefix(&base)
                            .unwrap()
                            .with_extension("")
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        names.sort();
        Ok(names)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scene_scope() {
        assert!(allowed("project", "scene.pkg"));
        assert!(allowed("builtin", "materials/x.tex"));
        for bad in [
            "../test.json",
            "a/../b.pkg",
            "C:/a.js",
            "a\\b.mp4",
            "b.exe",
            "x%2fy.tex",
            "/a.png",
            "a./b.js",
        ] {
            assert!(!allowed("project", bad))
        }
        assert!(!allowed("builtin", "materials/test.js"));
        assert!(!allowed("other", "scene.pkg"));
    }
    #[test]
    fn mounted_scene_reads_only_local_resources() {
        let root = std::env::temp_dir().join(format!("scene-test-{}", std::process::id()));
        fs::create_dir_all(root.join("materials")).unwrap();
        fs::write(root.join("materials/a.tex"), b"sample").unwrap();
        let root = root.canonicalize().unwrap();
        let session = Resources {
            id: "test".into(),
            root: root.clone(),
            builtin: Some(root.clone()),
        };
        assert_eq!(session.names().unwrap(), vec!["a"]);
        assert_eq!(
            session.read("builtin", "materials/a.tex").unwrap(),
            b"sample"
        );
        assert!(session.read("project", "missing.png").unwrap().is_empty());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/dev/null", root.join("outside.tex")).unwrap();
            assert!(session.read("project", "outside.tex").is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
