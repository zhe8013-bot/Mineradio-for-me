use std::{fs, path::PathBuf};

fn library_paths(text: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    for row in text.lines() {
        let mut parts = row.trim_start_matches('\u{feff}').split('"');
        let (Some(key), Some(value)) = (parts.nth(1), parts.nth(1)) else {
            continue;
        };
        if !(key.eq_ignore_ascii_case("path")
            || !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()))
        {
            continue;
        }
        let value = value.replace("\\\\", "\\").replace('/', "\\");
        let bytes = value.as_bytes();
        if bytes.len() < 3
            || !bytes[0].is_ascii_alphabetic()
            || &bytes[1..3] != b":\\"
            || value.split('\\').any(|c| c == "..")
        {
            continue;
        }
        let path = PathBuf::from(value);
        if !out.contains(&path) {
            out.push(path)
        }
    }
    out
}

#[cfg(windows)]
fn installed() -> (Vec<PathBuf>, Vec<PathBuf>) {
    use windows::{Win32::System::Registry::*, core::w};
    let mut roots = vec![];
    let mut engines = vec![];
    for (base, key, name, is_engine) in [
        (
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Steam App 431960"),
            w!("InstallLocation"),
            true,
        ),
        (
            HKEY_LOCAL_MACHINE,
            w!(
                "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Steam App 431960"
            ),
            w!("InstallLocation"),
            true,
        ),
        (
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamPath"),
            false,
        ),
        (
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            w!("SteamExe"),
            false,
        ),
        (
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\WOW6432Node\\Valve\\Steam"),
            w!("InstallPath"),
            false,
        ),
        (
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Valve\\Steam"),
            w!("InstallPath"),
            false,
        ),
    ] {
        let mut buf = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buf) as u32;
        if unsafe {
            RegGetValueW(
                base,
                key,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        }
        .is_ok()
        {
            let end = buf.iter().position(|n| *n == 0).unwrap_or(buf.len());
            let mut path = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
            if path
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("steam.exe"))
            {
                path.pop();
            }
            if path.is_absolute() {
                if is_engine {
                    engines.push(path);
                } else {
                    roots.push(path);
                }
            }
        }
    }
    for drive in 'C'..='Z' {
        use windows::Win32::Storage::FileSystem::GetDriveTypeW;
        let drive_path = [drive as u16, 58, 92, 0];
        // Only probe fixed local volumes, never disconnected mapped drives.
        if unsafe { GetDriveTypeW(windows::core::PCWSTR(drive_path.as_ptr())) } != 3 {
            continue;
        }
        for folder in ["Steam", "SteamLibrary"] {
            roots.push(PathBuf::from(format!("{drive}:\\{folder}")));
        }
    }
    (roots, engines)
}
fn libraries(manual: &[PathBuf], installed_roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<_> = ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|p| PathBuf::from(p).join("Steam"))
        .collect();
    roots.extend(installed_roots);
    for p in manual {
        roots.push(p.clone());
        if let Some(apps) = p.ancestors().find(|a| {
            a.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"))
        }) && let Some(base) = apps.parent()
        {
            roots.push(base.to_owned());
        }
    }
    for root in roots.clone() {
        for name in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            let file = root.join(name);
            if file.metadata().is_ok_and(|m| m.len() < 2097152)
                && let Ok(raw) = fs::read_to_string(file)
            {
                roots.extend(library_paths(&raw));
            }
        }
    }
    let mut apps = vec![];
    for root in roots {
        let path = root.join("steamapps");
        if path.is_dir()
            && !apps.iter().any(|p: &PathBuf| {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
            })
        {
            apps.push(path);
        }
    }
    apps
}

#[derive(Default)]
pub struct Discovery {
    pub containers: Vec<PathBuf>,
    pub engine: Option<PathBuf>,
    pub library_count: usize,
}

fn add_dir(out: &mut Vec<PathBuf>, path: PathBuf) {
    if path.is_dir() && !out.contains(&path) {
        out.push(path);
    }
}

pub fn discover(manual: &[PathBuf]) -> Discovery {
    #[cfg(windows)]
    let (roots, mut engines) = installed();
    #[cfg(not(windows))]
    let (roots, mut engines) = (Vec::new(), Vec::new());
    engines.extend_from_slice(manual);
    discover_in(&engines, libraries(&engines, roots))
}

pub(crate) fn discover_in(manual: &[PathBuf], apps: Vec<PathBuf>) -> Discovery {
    let mut result = Discovery {
        library_count: apps.len(),
        ..Default::default()
    };
    let mut engines = vec![];
    for p in manual {
        add_dir(&mut result.containers, p.clone());
        // Accept a standalone install as well as projects, workshop or content.
        for rel in [
            "projects/myprojects",
            "myprojects",
            "content/431960",
            "431960",
        ] {
            add_dir(&mut result.containers, p.join(rel));
        }
        // Only consider the runtime in Steam's installation tree. A
        // non-Steam installation can be selected with the explicit picker.
        if p.to_string_lossy()
            .replace(char::from(92), "/")
            .to_ascii_lowercase()
            .ends_with("/steamapps/common/wallpaper_engine")
        {
            engines.push(p.clone());
        }
    }
    for app in apps {
        let engine = app.join("common/wallpaper_engine");
        add_dir(&mut result.containers, app.join("workshop/content/431960"));
        add_dir(&mut result.containers, engine.join("projects/myprojects"));
        engines.push(engine);
    }
    result.engine = engines
        .iter()
        .flat_map(|p| ["wallpaper64.exe", "wallpaper32.exe"].map(|name| p.join(name)))
        .find(|p| p.is_file());
    result
}

#[test]
fn workshop_on_another_volume_and_manual_install() {
    let base = std::env::temp_dir().join(format!("mineradio-discovery-{}", std::process::id()));
    let first = base.join("Steam 库/steamapps");
    let second = base.join("Games/steamapps");
    let engine = first.join("common/wallpaper_engine");
    let mine = engine.join("projects/myprojects");
    let item = second.join("workshop/content/431960/123456789");
    fs::create_dir_all(&mine).unwrap();
    fs::create_dir_all(&item).unwrap();
    fs::write(engine.join("wallpaper32.exe"), b"").unwrap();
    fs::write(
        item.join("project.json"),
        r#"{"type":"video","file":"video.mp4"}"#,
    )
    .unwrap();
    fs::write(item.join("video.mp4"), b"").unwrap();
    let found = discover_in(&[], vec![first, second.clone()]);
    assert_eq!(found.engine, Some(engine.join("wallpaper32.exe")));
    assert!(found.containers.contains(&mine));
    assert_eq!(
        crate::WallpaperEngineLibrary::new(found.containers)
            .scan()
            .len(),
        1
    );
    let manual = discover(&[second.join("workshop"), engine.clone()]);
    assert!(
        manual
            .containers
            .contains(&item.parent().unwrap().to_owned())
    );
    assert!(manual.containers.contains(&mine));
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn parses_both_steam_formats_and_excludes_network_roots() {
    let roots = library_paths(
        r#""path" "D:\\Steam 库"
 "2" "E:\\Games"
 "path" "D:/Steam 库"
 "path" "\\\\other\\share"
 "3" "D:/../tmp"
 "label" "C:/Other""#,
    );
    assert_eq!(
        roots,
        vec![PathBuf::from(r"D:\Steam 库"), PathBuf::from(r"E:\Games")]
    );
}
