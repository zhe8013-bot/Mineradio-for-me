fn main() {
    #[cfg(feature = "tauri-desktop")]
    {
        let attributes = tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "desktop_window_start_drag",
                "desktop_window_minimize",
                "desktop_window_restore",
                "desktop_window_toggle_maximize",
                "desktop_window_toggle_fullscreen",
                "desktop_window_exit_fullscreen_windowed",
                "desktop_window_get_state",
                "desktop_window_close",
                "desktop_window_get_close_behavior",
                "desktop_window_set_close_behavior",
                "fx_autosave_save",
                "memory_get_snapshot",
                "memory_trim_app",
                "login_easter_egg_status",
                "login_easter_egg_unlock",
                "login_easter_egg_reset",
                "built_in_playlists_list",
                "built_in_playlist_page",
                "built_in_playlist_create",
                "built_in_playlist_rename",
                "built_in_playlist_delete",
                "built_in_playlist_add_track",
                "built_in_playlist_remove_track",
                "built_in_playlist_reorder_track",
                "local_library_list",
                "local_library_lyric",
                "update_get_state",
                "wallpaper_mode_set",
                "wallpaper_mode_status",
                "full_desktop_set_software_lock",
                "full_desktop_set_icons_visible",
                "full_desktop_icon_shields",
            ]),
        );
        tauri_build::try_build(attributes).expect("failed to run tauri-build");
    }
}
