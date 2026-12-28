#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(feature = "tauri-desktop")]
    mineradio_desktop::run_desktop_app();

    #[cfg(not(feature = "tauri-desktop"))]
    {
        eprintln!(
            "Built without `tauri-desktop` feature. Run `cargo run -p mineradio-server` or build with `--features tauri-desktop`."
        );
    }
}
