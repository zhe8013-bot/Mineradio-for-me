pub mod dwm_surface;
pub mod icon_layer;
#[cfg(windows)]
pub mod lyrics;
pub mod memory;
mod wallpaper_audio;
pub mod wallpaper_library;
pub mod workerw;

pub use dwm_surface::{DwmBounds, DwmSurfaceState, WallpaperEngineDwmManager};
pub use icon_layer::{DesktopIconShield, IconLayerController};
pub use memory::{
    MemorySnapshot, TrimResult, is_process_elevated, snapshot_memory, trim_app_working_set,
};
pub use wallpaper_library::{
    WallpaperEngineLibrary, WallpaperProjectEntry, validate_scene_package,
};
pub use workerw::{DesktopModeState, WorkerWController};
pub mod corners;
pub mod engine_trust;
#[cfg(windows)]
pub mod frame;
pub mod glass;
pub mod resources;
pub mod scene_window;
pub mod silent_scene;
pub mod steam;
