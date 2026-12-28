// Compile with rustc --edition 2024. Run from the repository root.
use std::{env, fs, io, path::Path, process::Command};
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to.parent().unwrap())?;
    fs::copy(from, to)?;
    Ok(())
}
fn main() -> io::Result<()> {
    let args: Vec<_> = env::args_os().collect();
    assert_eq!(
        args.len(),
        3,
        "expected output directory and cargo release directory"
    );
    let out = Path::new(&args[1]);
    let bin = Path::new(&args[2]);
    let tracked = Command::new("git")
        .args(["ls-files", "-z", "--", "public"])
        .output()?;
    assert!(tracked.status.success());
    let files = String::from_utf8(tracked.stdout).expect("UTF-8 asset paths");
    assert!(files.split('\0').any(|s| s == "public/index.html"));
    // Refuse to merge with an older trial (which may include an entire Node runtime).
    fs::create_dir(out)?;
    copy(
        &bin.join("mineradio-desktop.exe"),
        &out.join("Mineradio.exe"),
    )?;
    copy(
        &bin.join("mineradio-memory.exe"),
        &out.join("mineradio-memory.exe"),
    )?;
    let dll = bin.join("WebView2Loader.dll");
    if dll.exists() {
        copy(&dll, &out.join("WebView2Loader.dll"))?;
    }
    for file in [
        "LICENSE",
        "NOTICE.md",
        "PRIVACY.md",
        "build/icon.ico",
        "docs/THIRD_PARTY_PORTS.md",
    ]
    .into_iter()
    .chain(files.split('\0').filter(|s| !s.is_empty()))
    {
        assert!(!file.contains("node_modules") && !file.ends_with(".node"));
        copy(Path::new(file), &out.join(file))?;
    }
    // The source frontend is shared with the stable Electron release.
    let version = include_str!("../Cargo.toml")
        .split_once("[workspace.package]")
        .unwrap()
        .1
        .lines()
        .find_map(|line| line.strip_prefix("version = "))
        .unwrap()
        .trim_matches('"');
    for (file, marker) in [
        ("public/index.html", r#"class="update-version">v"#),
        (
            "public/js/modules/00-state/01-perf-render-state.js",
            "currentVersion: '",
        ),
        (
            "public/js/modules/00-state/01-perf-render-state.js",
            "version: '",
        ),
    ] {
        let path = out.join(file);
        let content = fs::read_to_string(&path)?;
        let (_, rest) = content.split_once(marker).expect("update version field");
        let old = rest.split(['<', '\'']).next().unwrap();
        assert!(!old.is_empty() && old.chars().all(|c| c.is_ascii_digit() || c == '.'));
        fs::write(
            path,
            content.replacen(&format!("{marker}{old}"), &format!("{marker}{version}"), 1),
        )?;
    }
    copy(Path::new("docs/RUST_PARITY.md"), &out.join("PARITY.md"))?;
    copy(
        Path::new("docs/RUST_WINDOWS_TRIAL.md"),
        &out.join("README.txt"),
    )
}
