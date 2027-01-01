fn main() {
    #[cfg(feature = "tauri-desktop")]
    {
        // Bundle only the existing browser SDK assets, never the Electron login host.
        let dir = std::path::Path::new("webview-placeholder/passport");
        std::fs::create_dir_all(dir).unwrap();
        println!("cargo:rerun-if-changed=../qishui-auth-v6");
        for name in ["react.js", "react-dom.js", "sdk-glue.js", "bdms.js"] {
            std::fs::copy(
                std::path::Path::new("../qishui-auth-v6").join(name),
                dir.join(name),
            )
            .unwrap();
        }
        let host=std::fs::read_to_string("../qishui-auth-v6/security_host.html").unwrap()
            .replace("xhr.timeout =", "xhr.withCredentials = true; xhr.timeout =")
            .replace("script.src = url;",r#"const origin = new URL(url);
              if (origin.protocol !== 'https:' || !/(^|\.)(qishui\.com|zijieapi\.com|byteimg\.com|bytedance\.com|bytednsdoc\.com|bytescm\.com|yhgfb-cn-static\.com|bytetos\.com)$/.test(origin.hostname)) throw Error('Invalid verification origin');
              script.src = url;"#);
        std::fs::write(dir.join("index.html"), host).unwrap();
        let attributes = tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "legacy_import_complete",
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
                "fx_archive",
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
                "local_library_pick",
                "provider_login",
                "wallpaper_library",
                "trial_update",
                "open_update_page",
                "scene_control",
                "memory_configure",
                "memory_purge",
                "passport_begin",
                "passport_reply",
                "scene_resources",
                "desktop_pointer",
                "passport_cancel",
                "lyric_cache",
                "cache_settings",
                "restart_trial",
                "global_hotkeys",
                "desktop_lyrics",
                "move_lyrics",
                "lyrics_pointer_capture",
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
