// Drop-in compatibility bridge exposing `window.desktopWindow` (matching desktop/preload.js)
// on top of Tauri v2 invoke/event IPC so existing frontend modules run unchanged.
(function installMineradioTauriBridge() {
  if (window.desktopWindow && window.desktopWindow.__tauriBridge) return;

  const invoke = (cmd, args) => {
    const tauri = window.__TAURI_INTERNALS__;
    if (!tauri || typeof tauri.invoke !== 'function') {
      return Promise.resolve({ ok: false, error: 'TAURI_IPC_UNAVAILABLE' });
    }
    return tauri.invoke(cmd, args || {});
  };

  const emitState = (eventName, detail) => {
    window.dispatchEvent(new CustomEvent('mineradio:' + eventName, { detail: detail || {} }));
  };

  const listen = (eventName, cb) => {
    if (typeof cb !== 'function') return () => {};
    const handler = (ev) => cb((ev && ev.detail) || {});
    window.addEventListener('mineradio:' + eventName, handler);
    return () => window.removeEventListener('mineradio:' + eventName, handler);
  };

  let cachedFxAutosave = window.__MINERADIO_INITIAL_FX_AUTOSAVE__ || null;
  const lyricMemCache = new Map();

  const withWindowState = (promise) =>
    promise.then((state) => {
      if (state && typeof state === 'object') emitState('window-state', state);
      return state;
    });

  window.desktopWindow = {
    __tauriBridge: true,
    isDesktop: true,
    wallpaperSceneResources: () => Promise.resolve({ ok: true, resources: [] }),
    minimize: () => withWindowState(invoke('desktop_window_minimize')),
    restore: () => withWindowState(invoke('desktop_window_restore')),
    toggleMaximize: () => withWindowState(invoke('desktop_window_toggle_maximize')),
    toggleFullscreen: () => withWindowState(invoke('desktop_window_toggle_fullscreen')),
    exitFullscreenWindowed: () => withWindowState(invoke('desktop_window_exit_fullscreen_windowed')),
    getState: () => invoke('desktop_window_get_state'),
    getGpuDiagnostics: () => Promise.resolve({ ok: true, runtime: 'tauri-webview2' }),
    getMemorySnapshot: () => invoke('memory_get_snapshot'),
    configureMemoryReduct: () => Promise.resolve({ ok: true }),
    trimAppMemory: () => invoke('memory_trim_app'),
    purgeSystemMemory: () => invoke('memory_trim_app'),
    getCacheSettings: () => Promise.resolve({ ok: true, rootDir: '', beatmapEnabled: true, lyricCacheEnabled: true }),
    chooseCacheDirectory: () => Promise.resolve({ ok: false, canceled: true }),
    setCacheSettings: () => Promise.resolve({ ok: true }),
    listWallpaperEngineProjects: () => Promise.resolve({ ok: true, items: [], roots: [] }),
    getWallpaperEngineProjectDetails: () => Promise.resolve({ ok: false }),
    openWallpaperEngineProjectDetails: () => Promise.resolve({ ok: false }),
    chooseWallpaperEngineDirectory: () => Promise.resolve({ ok: false, canceled: true }),
    chooseWallpaperEngineProjectFile: () => Promise.resolve({ ok: false, canceled: true }),
    removeWallpaperEngineDirectory: () => Promise.resolve({ ok: true }),
    getWallpaperEngineRuntimeStatus: () => Promise.resolve({ active: false, supported: true }),
    startWallpaperEngineScene: () => Promise.resolve({ ok: false, error: 'WE_TRIAL_PENDING' }),
    reportWallpaperEngineCaptureResult: () => Promise.resolve({ ok: true }),
    prepareWallpaperEngineGlassCapture: () => Promise.resolve({ ok: false }),
    activateWallpaperEngineDwmSurface: () => Promise.resolve({ ok: false }),
    updateWallpaperEngineGlassSurface: () => {},
    updateWallpaperEngineVisualSettings: () => {},
    reportWallpaperEnginePointerActivity: () => {},
    stopWallpaperEngineScene: () => Promise.resolve({ ok: true }),
    onWallpaperEngineHostBoundsChanged: (cb) => listen('wallpaper-engine-host-bounds', cb),
    listLocalMusicLibrary: () => invoke('local_library_list'),
    readLocalMusicLyric: (localFileId) => invoke('local_library_lyric', { localFileId: String(localFileId || '') }),
    importLocalMusicFiles: () => Promise.resolve({ ok: false, count: 0, tracks: [] }),
    listBuiltInPlaylists: () => invoke('built_in_playlists_list'),
    readBuiltInPlaylist: (id, options) => invoke('built_in_playlist_page', { id: String(id || ''), options: options || {} }),
    createBuiltInPlaylist: (name) => invoke('built_in_playlist_create', { name: String(name || '') }),
    renameBuiltInPlaylist: (id, name) => invoke('built_in_playlist_rename', { id: String(id || ''), name: String(name || '') }),
    deleteBuiltInPlaylist: (id) => invoke('built_in_playlist_delete', { id: String(id || '') }),
    addBuiltInPlaylistTrack: (id, track) => invoke('built_in_playlist_add_track', { id: String(id || ''), track: track || {} }),
    removeBuiltInPlaylistTrack: (id, index) => invoke('built_in_playlist_remove_track', { id: String(id || ''), index: Number(index) }),
    reorderBuiltInPlaylistTrack: (id, fromIndex, toIndex) => invoke('built_in_playlist_reorder_track', { id: String(id || ''), fromIndex: Number(fromIndex), toIndex: Number(toIndex) }),
    readLyricCache: (key) => Promise.resolve(lyricMemCache.get(String(key || '')) || null),
    writeLyricCache: (key, payload) => {
      if (key) lyricMemCache.set(String(key), payload || null);
      return Promise.resolve({ ok: true });
    },
    close: (behavior) => invoke('desktop_window_close', { behavior: String(behavior || '') }),
    getCloseBehavior: () => invoke('desktop_window_get_close_behavior'),
    setCloseBehavior: (behavior) => invoke('desktop_window_set_close_behavior', { behavior: String(behavior || 'exit') }),
    getLoginEasterEggStatus: () => invoke('login_easter_egg_status'),
    unlockLoginEasterEgg: (value) => invoke('login_easter_egg_unlock', { value: String(value || '') }),
    resetLoginEasterEgg: () => invoke('login_easter_egg_reset'),
    openNeteaseMusicLogin: () => Promise.resolve({ ok: false }),
    clearNeteaseMusicLogin: () => fetch('/api/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: true })),
    openQQMusicLogin: () => Promise.resolve({ ok: false }),
    clearQQMusicLogin: () => fetch('/api/qq/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: true })),
    openKugouMusicLogin: () => Promise.resolve({ ok: false }),
    clearKugouMusicLogin: () => fetch('/api/kugou/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: true })),
    clearQishuiMusicLogin: () => fetch('/api/qishui/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: true })),
    openUpdatePage: (url) => {
      if (url) window.open(String(url), '_blank', 'noopener');
      return Promise.resolve({ ok: true });
    },
    getUpdateState: () => invoke('update_get_state'),
    downloadUpdate: () => Promise.resolve({ ok: false, error: '当前为 Rust 架构试用版' }),
    installUpdate: () => Promise.resolve({ ok: false }),
    onUpdateState: (cb) => listen('update-state', cb),
    restartApp: () => { window.location.reload(); return Promise.resolve({ ok: true }); },
    configureGlobalHotkeys: () => Promise.resolve({ ok: true, registered: [] }),
    copyText: (text) => {
      if (navigator.clipboard) navigator.clipboard.writeText(String(text || '')).catch(() => {});
      return { ok: true };
    },
    readText: () => ({ ok: true, text: '' }),
    exportJsonFile: () => Promise.resolve({ ok: false, canceled: true }),
    exportLoginCookie: () => Promise.resolve({ ok: false, canceled: true }),
    importJsonFile: () => Promise.resolve({ ok: false, canceled: true }),
    readCurrentFxAutosaveSync: () => cachedFxAutosave,
    saveCurrentFxAutosaveSync: (payload) => {
      cachedFxAutosave = payload || null;
      invoke('fx_autosave_save', { payload: payload || {} }).catch(() => {});
      return { ok: true };
    },
    saveCurrentFxAutosave: (payload) => {
      cachedFxAutosave = payload || null;
      return invoke('fx_autosave_save', { payload: payload || {} });
    },
    onGlobalHotkey: (cb) => listen('global-hotkey', cb),
    setDesktopLyricsEnabled: () => Promise.resolve({ ok: true, enabled: false }),
    updateDesktopLyrics: () => Promise.resolve({ ok: true }),
    onDesktopLyricsLockState: (cb) => listen('desktop-lyrics-lock-state', cb),
    onDesktopLyricsEnabledState: (cb) => listen('desktop-lyrics-enabled-state', cb),
    setWallpaperMode: (enabled, payload) => invoke('wallpaper_mode_set', { enabled: !!enabled, payload: payload || {} }),
    updateWallpaperMode: () => Promise.resolve({ ok: true }),
    getWallpaperModeStatus: () => invoke('wallpaper_mode_status'),
    requestGestureCameraPermission: () => Promise.resolve({ ok: true, granted: true }),
    updateDesktopIconShields: (payload) => { invoke('full_desktop_icon_shields', { payload: payload || {} }).catch(() => {}); },
    setDesktopSoftwareLocked: (locked) => invoke('full_desktop_set_software_lock', { locked: locked === true }),
    setDesktopIconsVisible: (visible) => invoke('full_desktop_set_icons_visible', { visible: visible !== false }),
    requestDesktopKeyboardFocus: () => Promise.resolve({ ok: true }),
    updateDesktopPointerRoute: () => {},
    onWallpaperModeState: (cb) => listen('wallpaper-mode-state', cb),
    onStateChange: (cb) => listen('window-state', cb),
  };

  window.addEventListener('DOMContentLoaded', () => {
    document.documentElement.classList.add('desktop-shell-root');
    document.body.classList.add('desktop-shell');
  });

  // Support Electron `-webkit-app-region: drag` on Mineradio's frameless top drag bar in WebView2
  window.addEventListener('mousedown', (e) => {
    if (e.button !== 0) return;
    const target = e.target;
    if (!target || typeof target.closest !== 'function') return;
    if (target.closest('.desktop-window-controls, button, input, textarea, select, a, [role="button"]')) return;
    if (target.closest('.desktop-drag-region, #desktop-titlebar')) {
      if (e.detail === 2) {
        withWindowState(invoke('desktop_window_toggle_fullscreen'));
      } else {
        invoke('desktop_window_start_drag');
      }
    }
  });
})();
