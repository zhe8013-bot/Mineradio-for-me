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
    copy(Path::new("docs/RUST_PARITY.md"), &out.join("PARITY.md"))?;
    copy(
        Path::new("docs/RUST_WINDOWS_TRIAL.md"),
        &out.join("README.txt"),
    )
}
