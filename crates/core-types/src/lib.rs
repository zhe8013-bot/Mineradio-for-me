pub mod easter_egg;
pub mod models;
pub mod paths;
pub mod playlists;
pub mod updater;

pub use easter_egg::{
    LOGIN_EASTER_EGG_GATE_VERSION, LOGIN_EASTER_EGG_PROTECTED_ROUTES, LOGIN_EASTER_EGG_STATE_FILE,
    LoginEasterEggGate, LoginEasterEggPublicStatus,
};
pub use models::*;
pub use paths::{AppPaths, atomic_write_json, atomic_write_text};
pub use playlists::{BuiltInPlaylist, BuiltInPlaylistLibrary, BuiltInPlaylistSummary};
pub use updater::{
    MirrorCandidate, UpdateCheckInfo, UpdateConfig, UpdateStatus, UpdateStatusSnapshot,
    build_download_candidates, parse_latest_yml, verify_sha512_base64,
};
