//! Offline only. Run from repository root with cargo run --locked -p mineradio-core-types
//! --example check-release -- (stage DIR | rust DIR | assistant DIR | published [RUST_DIR ASSISTANT_DIR]).
use base64::{Engine, engine::general_purpose::STANDARD};
use mineradio_core_types::updater::LatestYml;
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use std::{env, fs, path::Path};

const RELEASES: &str = "https://github.com/zhe8013-bot/Mineradio-for-me/releases";
const RUST: &str = env!("CARGO_PKG_VERSION");
const PREVIEW: &str = "latest-rust.yml";
const BRIDGE: &str = "latest.yml";
const SUMS: &str = "SHA256SUMS.txt";

fn text(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .replace("\r\n", "\n")
}

fn source(file: &str) -> String {
    text(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(file),
    )
}

fn once(s: &str, marker: &str) {
    assert_eq!(s.matches(marker).count(), 1, "expected one {marker}");
}

fn setup(v: &str) -> String {
    format!("Mineradio-{v}-Setup.exe")
}
fn zip(v: &str) -> String {
    format!("Mineradio-{v}-Windows-x64.zip")
}
fn url(v: &str, file: &str) -> String {
    format!("{RELEASES}/download/v{v}/{file}")
}

fn check_frontend(root: &Path, version: &str) {
    for (file, marker, end) in [
        ("index.html", "class=\"update-version\">v", '<'),
        (
            "js/modules/00-state/01-perf-render-state.js",
            "currentVersion: '",
            '\'',
        ),
        (
            "js/modules/00-state/01-perf-render-state.js",
            "version: '",
            '\'',
        ),
    ] {
        let body = text(&root.join(file));
        once(&body, marker);
        once(&body, &format!("{marker}{version}{end}"));
    }
}

fn source_versions() -> (String, String) {
    let json = |file| serde_json::from_str::<Value>(&source(file)).unwrap();
    let electron = json("package.json")["version"].as_str().unwrap().to_owned();
    let lock = json("package-lock.json");
    assert_eq!(lock["version"], electron);
    assert_eq!(lock["packages"][""]["version"], electron);
    check_frontend(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public"),
        &electron,
    );
    assert_eq!(json("src-tauri/tauri.conf.json")["version"], RUST);
    let nsi = source("scripts/upgrade-assistant.nsi");
    let assistant = nsi
        .split_once("VIProductVersion \"")
        .unwrap()
        .1
        .split_once(".0\"")
        .unwrap()
        .0;
    assert_ne!(assistant, electron);
    once(&nsi, &format!("OutFile \"release\\{}\"", setup(assistant)));
    for field in ["ProductVersion", "FileVersion"] {
        once(
            &nsi,
            &format!("VIAddVersionKey \"{field}\" \"{assistant}\""),
        );
    }
    let workflow = source(".github/workflows/legacy-upgrade.yml");
    let script = source("scripts/test-upgrade-assistant.ps1");
    once(&script, &format!("$name = '{}'", setup(assistant)));
    once(&script, &format!("version: {assistant}\n"));
    once(&script, &format!("$url = \"$base/v{assistant}/$name\""));
    once(&workflow, &format!("gh release create v{assistant} "));
    once(&workflow, &format!("bridge-{assistant}.md"));
    once(
        &workflow,
        &format!(
            "{} latest.yml latest-rust.yml SHA256SUMS.txt",
            setup(assistant)
        ),
    );
    (electron, assistant.into())
}

fn manifest(data: &str, rust: bool) -> LatestYml {
    let doc: LatestYml = serde_yaml::from_str(data).unwrap();
    let version = &doc.version;
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let base = if rust {
        let (base, n) = version.split_once("-alpha.").unwrap();
        assert!(numeric(n));
        base
    } else {
        version
    };
    assert!(base.split('.').count() == 3 && base.split('.').all(numeric));
    assert_eq!(doc.files.len(), 1);
    let file = &doc.files[0];
    assert_eq!(file.url, url(version, &setup(version)));
    assert_eq!(doc.path.as_ref(), Some(&file.url));
    assert_eq!(doc.sha512.as_ref(), Some(&file.sha512));
    assert_eq!(STANDARD.decode(&file.sha512).unwrap().len(), 64);
    assert!(file.size > 0);
    doc
}

fn current_release(body: &str) -> &str {
    body.split_once("\n---\n").expect("history boundary").0
}

fn asset<'a>(release: &'a str, version: &str, name: &str) -> (u64, &'a str) {
    let marker = format!("| [{name}]({}) | ", url(version, name));
    once(release, &marker);
    let row = release
        .split_once(&marker)
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    let (size, hash) = row.split_once(" | ").unwrap();
    let hash = hash.trim_end_matches(" |").trim_matches('`');
    assert_eq!(hex::decode(hash).unwrap().len(), 32);
    let size = size.parse().unwrap();
    assert!(size > 0);
    (size, hash)
}

// Published manifests anchor the public snapshot. A newer source build may coexist.
fn published(electron: &str) -> (LatestYml, LatestYml) {
    let rust = manifest(&source("docs/update/latest-rust.yml"), true);
    let assistant = manifest(&source("docs/update/latest.yml"), false);
    let (r, a) = (&rust.version, &assistant.version);
    let alpha = format!("Alpha.{}", r.split_once("-alpha.").unwrap().1);
    let release = source("RELEASE.md");
    let current = current_release(&release);
    let readme = source("README.md");
    let downloads = readme
        .split_once("\n## 选择版本与下载\n")
        .unwrap()
        .1
        .split_once("\n## 从旧版迁移")
        .unwrap()
        .0;
    let changes = source("CHANGELOG.md");
    let title = changes
        .split_once("\n## ")
        .unwrap()
        .1
        .lines()
        .next()
        .unwrap();
    for header in [title, current.lines().next().unwrap()] {
        once(
            header,
            &format!("Rust {alpha} 预发布版]({RELEASES}/tag/v{r})"),
        );
        once(header, &format!("升级助手 {a}]({RELEASES}/tag/v{a})"));
    }
    once(current.split_once("## 项目简介").unwrap().1, &alpha);
    once(
        readme.split_once("\n## ").unwrap().0,
        &format!("[下载 {alpha}]({RELEASES}/tag/v{r})"),
    );
    once(downloads, &format!("**Latest** 的 {a} "));
    for (label, v, name) in [
        (
            format!("Electron {electron} 安装包"),
            electron,
            setup(electron),
        ),
        (format!("{alpha} 安装包"), r, setup(r)),
        ("便携 ZIP".into(), r, zip(r)),
        (format!("{a} 升级助手"), a, setup(a)),
    ] {
        once(downloads, &format!("[{label}]({})", url(v, &name)));
    }
    let notes = source(&format!("docs/update/bridge-{a}.md"));
    once(&notes, &format!("{a} 升级助手"));
    once(&notes, &url(a, &setup(a)));
    once(&notes, &format!("{RELEASES}/tag/v{r})"));
    for m in [&rust, &assistant] {
        assert_eq!(
            asset(current, &m.version, &setup(&m.version)).0,
            m.files[0].size
        );
    }
    asset(current, r, &zip(r));
    (rust, assistant)
}

// Both upload jobs publish the entire directory. Only flat, regular files belong here.
fn checked_assets(dir: &Path, v: &str, rust: bool) -> [String; 3] {
    let names = [
        setup(v),
        if rust { zip(v) } else { BRIDGE.into() },
        PREVIEW.into(),
    ];
    let mut expected = std::collections::BTreeSet::from([std::ffi::OsString::from(SUMS)]);
    expected.extend(names.iter().map(std::ffi::OsString::from));
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        assert!(
            entry.file_type().unwrap().is_file(),
            "unexpected directory or link in release"
        );
        assert!(expected.remove(&entry.file_name()), "unlisted release file");
    }
    assert!(expected.is_empty(), "missing release files: {expected:?}");
    names
}

fn verify_files(dir: &Path, doc: &LatestYml, names: [String; 3], release: Option<&str>) {
    let v = &doc.version;
    let installer = setup(v);
    let sums = text(&dir.join(SUMS));
    assert_eq!(sums.lines().count(), names.len());
    for name in names {
        let bytes = fs::read(dir.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(!bytes.is_empty());
        let hash = hex::encode(Sha256::digest(&bytes));
        assert!(
            sums.lines().any(|line| line == format!("{hash}  {name}")),
            "{name} SHA-256"
        );
        if name == installer {
            assert_eq!(bytes.len() as u64, doc.files[0].size);
            assert_eq!(STANDARD.encode(Sha512::digest(&bytes)), doc.files[0].sha512);
        }
        if let Some(current) = release {
            if name.ends_with(".yml") {
                assert_eq!(
                    text(&dir.join(&name)),
                    source(&format!("docs/update/{name}"))
                );
            } else {
                assert_eq!(
                    asset(current, v, &name),
                    (bytes.len() as u64, hash.as_str())
                );
            }
        }
    }
}

fn bundle(dir: &str, rust: bool, version: &str, release: Option<&str>) {
    let dir = Path::new(dir);
    let names = checked_assets(dir, version, rust);
    let preview = manifest(&text(&dir.join(PREVIEW)), true);
    let doc = if rust {
        preview
    } else {
        once(
            &source("scripts/upgrade-assistant.nsi"),
            &format!("File /oname=preview.exe \"{}\"", setup(&preview.version)),
        );
        manifest(&text(&dir.join(BRIDGE)), false)
    };
    assert_eq!(doc.version, version);
    verify_files(dir, &doc, names, release);
}

fn main() {
    let (electron, assistant) = source_versions();
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [mode, stage] if mode == "stage" => check_frontend(&Path::new(stage).join("public"), RUST),
        [role, dir] if role == "rust" => bundle(dir, true, RUST, None),
        [role, dir] if role == "assistant" => bundle(dir, false, &assistant, None),
        [mode] | [mode, _, _] if mode == "published" => {
            let (r, a) = published(&electron);
            assert_eq!(r.version, RUST);
            assert_eq!(a.version, assistant);
            if let [_, preview, bridge] = args.as_slice() {
                let release = source("RELEASE.md");
                let current = Some(current_release(&release));
                bundle(preview, true, RUST, current);
                bundle(bridge, false, &assistant, current);
            }
        }
        _ => panic!(
            "expected stage DIR, rust DIR, assistant DIR or published [RUST_DIR ASSISTANT_DIR]"
        ),
    }
    println!("Verified {args:?}");
}

#[test]
fn source_and_published_snapshot_are_consistent() {
    let (electron, _) = source_versions();
    published(&electron);
}

#[test]
fn rejects_changed_version_link_and_size() {
    let data = source("docs/update/latest-rust.yml");
    let good = manifest(&data, true);
    let file = &good.files[0];
    for bad in [
        data.replacen(&good.version, "0.0.0-alpha.1", 1),
        data.replacen(&file.url, "https://example.invalid", 1),
        data.replace(&format!("size: {}", file.size), "size: 0"),
    ] {
        assert!(std::panic::catch_unwind(|| manifest(&bad, true)).is_err());
    }
    assert_eq!(current_release("current\n---\nold"), "current");
}

#[test]
fn package_requires_matching_bytes_even_when_the_checksum_list_is_regenerated() {
    let dir = env::temp_dir().join(format!("mineradio-bundle-{}", rand::random::<u64>()));
    fs::create_dir(&dir).unwrap();
    let version = "3.0.0-alpha.1";
    let file = setup(version);
    let link = url(version, &file);
    let hash = STANDARD.encode(Sha512::digest(b"synthetic"));
    let yaml = format!(
        "version: {version}\npath: {link}\nsha512: {hash}\nfiles:\n  - url: {link}\n    size: 9\n    sha512: {hash}\n"
    );
    fs::write(dir.join(PREVIEW), &yaml).unwrap();
    fs::write(dir.join(zip(version)), b"fixture zip").unwrap();
    let doc = manifest(&yaml, true);
    for bytes in ["synthetic", "truncated!", "different"] {
        fs::write(dir.join(&file), bytes).unwrap();
        let mut sums = String::new();
        for name in [&file, &zip(version), PREVIEW] {
            let data = fs::read(dir.join(name)).unwrap();
            sums.push_str(&format!("{:x}  {name}\n", Sha256::digest(data)));
        }
        fs::write(dir.join("SHA256SUMS.txt"), sums).unwrap();
        let result = std::panic::catch_unwind(|| {
            verify_files(&dir, &doc, checked_assets(&dir, version, true), None)
        });
        assert_eq!(result.is_ok(), bytes == "synthetic");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn both_release_roles_reject_unlisted_or_missing_entries() {
    for (rust, version) in [(true, "3.0.0-alpha.1"), (false, "2.2.7")] {
        let dir = env::temp_dir().join(format!("mineradio-inventory-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        let extra = dir.join("unlisted.txt");
        let second = if rust {
            zip(version)
        } else {
            BRIDGE.to_owned()
        };
        for name in [setup(version), second, PREVIEW.into(), SUMS.into()] {
            fs::write(dir.join(name), b"fixture").unwrap();
        }
        let check = || checked_assets(&dir, version, rust);
        check();
        fs::write(&extra, b"fixture").unwrap();
        assert!(std::panic::catch_unwind(check).is_err());
        fs::remove_file(&extra).unwrap();
        fs::create_dir(&extra).unwrap();
        assert!(std::panic::catch_unwind(check).is_err());
        fs::remove_dir(&extra).unwrap();
        fs::remove_file(dir.join(SUMS)).unwrap();
        assert!(std::panic::catch_unwind(check).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
