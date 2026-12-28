// Drop-in compatibility bridge exposing `window.desktopWindow` (matching desktop/preload.js)
// on top of Tauri v2 invoke/event IPC so existing frontend modules run unchanged.
(function installMineradioTauriBridge() {
  if (window.desktopWindow && window.desktopWindow.__tauriBridge) return;

  if (window.top !== window) return;

  const invoke = (cmd, args) => {
    const tauri = window.__TAURI_INTERNALS__;
    if (!tauri || typeof tauri.invoke !== 'function') {
      return Promise.resolve({ ok: false, error: 'TAURI_IPC_UNAVAILABLE' });
    }
    return tauri.invoke(cmd, args || {}).catch(error => {
      if (typeof error === 'string') throw new Error(error);
      throw error;
    });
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

  let sceneId = '';
  let hostTimer;
  function notifyResident() {
    if (!sceneId || document.hidden) return;
    window.clearTimeout(hostTimer);
    const id = sceneId;
    hostTimer = window.setTimeout(() => {
      if (sceneId === id && !document.hidden) {
        emitState('wallpaper-engine-host-bounds', { phase: 'resident', sessionId: id });
      }
    }, 90);
  }
  let cachedFxAutosave = window.__MINERADIO_INITIAL_FX_AUTOSAVE__ || null;
  const normalizeLocal = result => ({
    ...result,
    tracks: (result.tracks || []).map(track => ({
      ...track, localKey: track.localFileId,
      localUrl: '/api/local/audio/' + encodeURIComponent(track.localFileId)
    }))
  });
  const mutatePlaylist = async (command, args) => {
    const result = await invoke(command, args);
    if (!result.ok) return result;
    const { playlists } = await invoke('built_in_playlists_list');
    return { ...result, playlists };
  };
  const channel = new BroadcastChannel('mineradio-lyrics');
  let latestLyrics;
  let pendingLyrics;
  let updating = false;
  async function updateLyrics(payload) {
    if (!payload.enabled && !latestLyrics?.enabled) return;
    latestLyrics = pendingLyrics = payload;
    if (updating) return;
    updating = true;
    try {
      while (pendingLyrics) {
        const next = pendingLyrics;
        pendingLyrics = null;
        await invoke('desktop_lyrics', { payload: next });
      }
    } finally { updating = false; }
  }
  channel.onmessage = ({ data }) => {
    if (data.event === 'ready' && latestLyrics) updateLyrics(latestLyrics);
    if (['desktop-lyrics-lock-state', 'desktop-lyrics-enabled-state'].includes(data.event)) {
      emitState(data.event, data.detail);
    }
  };

  // Resize callbacks and fullscreen replies can arrive out of order.
  let stateRevision = 0;
  const withWindowState = async (promise) => {
    const revision = ++stateRevision;
    const state = await promise;
    if (revision === stateRevision && state && typeof state === 'object') {
      emitState('window-state', state);
    }
    return state;
  };

  window.desktopWindow = {
    __tauriBridge: true,
    isDesktop: true,
    wallpaperSceneResources: async options => {
      const data = await invoke('scene_resources', { options });
      return options.action === 'read' ? { ok: true, bytes: data.byteLength ? data : null } : data;
    },
    minimize: () => withWindowState(invoke('desktop_window_minimize')),
    restore: () => withWindowState(invoke('desktop_window_restore')),
    toggleMaximize: () => withWindowState(invoke('desktop_window_toggle_maximize')),
    toggleFullscreen: () => withWindowState(invoke('desktop_window_toggle_fullscreen')),
    exitFullscreenWindowed: () => withWindowState(invoke('desktop_window_exit_fullscreen_windowed')),
    getState: () => invoke('desktop_window_get_state'),
    getGpuDiagnostics: async () => {
      const canvas = document.createElement('canvas');
      const gl = canvas.getContext('webgl2') || canvas.getContext('webgl');
      if (!gl) return { runtime: 'tauri-webview2', status: { webgl: 'unavailable' }, basicInfo: null };
      try {
        const debug = gl.getExtension('WEBGL_debug_renderer_info');
        return {
          runtime: 'tauri-webview2', status: { webgl: 'enabled', version: gl.getParameter(gl.VERSION) },
          basicInfo: {
            vendor: gl.getParameter(debug ? debug.UNMASKED_VENDOR_WEBGL : gl.VENDOR),
            renderer: gl.getParameter(debug ? debug.UNMASKED_RENDERER_WEBGL : gl.RENDERER)
          }
        };
      } finally { gl.getExtension('WEBGL_lose_context')?.loseContext(); }
    },
    getMemorySnapshot: () => invoke('memory_get_snapshot'),
    configureMemoryReduct: config => invoke('memory_configure', { config }),
    trimAppMemory: () => invoke('memory_trim_app'),
    purgeSystemMemory: options => invoke('memory_purge', { options: options || {} }),
    getCacheSettings: () => invoke('cache_settings', { choose: false }),
    chooseCacheDirectory: () => invoke('cache_settings', { choose: true }),
    setCacheSettings: options => invoke('cache_settings', { choose: false, rootPath: options.rootPath }),
    listWallpaperEngineProjects: opts => invoke('wallpaper_library', { action: 'list', id: opts && opts.force ? 'refresh' : null }),
    chooseWallpaperEngineRuntime: () => invoke('wallpaper_library', {action:'choose-engine', id:null}),
    getWallpaperEngineProjectDetails: id => invoke('wallpaper_library', { action: 'details', id: typeof id === 'string' ? id : null }),
    openWallpaperEngineProjectDetails: (id, target) => invoke('wallpaper_library', { action: target === 'workshop' ? 'workshop' : 'reveal', id }),
    chooseWallpaperEngineDirectory: id => invoke('wallpaper_library', { action: 'directory', id: typeof id === 'string' ? id : null }),
    chooseWallpaperEngineProjectFile: id => invoke('wallpaper_library', { action: 'project', id: typeof id === 'string' ? id : null }),
    removeWallpaperEngineDirectory: id => invoke('wallpaper_library', { action: 'remove', id: typeof id === 'string' ? id : null }),
    getWallpaperEngineRuntimeStatus: () => invoke('scene_control', { action: 'status' }),
    startWallpaperEngineScene: async options => {
      const result = await invoke('scene_control', { action: 'start', options });
      if (result.ok) sceneId = result.sessionId;
      return result;
    },
    reportWallpaperEngineCaptureResult: options => invoke('scene_control', { action: 'capture', options }),
    // Rust composites both the wallpaper and its control-bar crop from the
    // same verified DWM source. There is no browser capture handshake.
    nativeWallpaperGlass: true,
    activateWallpaperEngineDwmSurface: options => invoke('scene_control', { action: 'activate', options }),
    updateWallpaperEngineGlassSurface: options => { invoke('scene_control', { action: 'glass', options }).catch(() => {}); },
    updateWallpaperEngineVisualSettings: options => { invoke('scene_control', { action: 'visual', options }).catch(() => {}); },
    reportWallpaperEnginePointerActivity: options => { invoke('scene_control', { action: 'pointer', options }).catch(() => {}); },
    stopWallpaperEngineScene: options => {
      if (options?.all || options?.sessionId === sceneId) sceneId = '';
      return invoke('scene_control', { action: 'stop', options });
    },
    onWallpaperEngineHostBoundsChanged: (cb) => listen('wallpaper-engine-host-bounds', cb),
    listLocalMusicLibrary: () => invoke('local_library_list').then(normalizeLocal),
    readLocalMusicLyric: (localFileId) => invoke('local_library_lyric', { localFileId: String(localFileId || '') }),
    pickLocalMusic: folder => invoke('local_library_pick', { folder }).then(normalizeLocal),
    listBuiltInPlaylists: () => invoke('built_in_playlists_list'),
    readBuiltInPlaylist: (id, options) => invoke('built_in_playlist_page', { id: String(id || ''), options: options || {} }),
    createBuiltInPlaylist: (name) => mutatePlaylist('built_in_playlist_create', { name: String(name || '') }),
    renameBuiltInPlaylist: (id, name) => mutatePlaylist('built_in_playlist_rename', { id: String(id || ''), name: String(name || '') }),
    deleteBuiltInPlaylist: (id) => mutatePlaylist('built_in_playlist_delete', { id: String(id || '') }),
    addBuiltInPlaylistTrack: (id, track) => mutatePlaylist('built_in_playlist_add_track', { id: String(id || ''), track: track || {} }),
    removeBuiltInPlaylistTrack: (id, index) => mutatePlaylist('built_in_playlist_remove_track', { id: String(id || ''), index: Number(index) }),
    reorderBuiltInPlaylistTrack: (id, fromIndex, toIndex) => mutatePlaylist('built_in_playlist_reorder_track', { id: String(id || ''), fromIndex: Number(fromIndex), toIndex: Number(toIndex) }),
    readLyricCache: key => invoke('lyric_cache', { key }),
    writeLyricCache: (key, payload) => invoke('lyric_cache', { key, payload }),
    close: (behavior) => invoke('desktop_window_close', { behavior: String(behavior || '') }),
    getCloseBehavior: () => invoke('desktop_window_get_close_behavior'),
    setCloseBehavior: (behavior) => invoke('desktop_window_set_close_behavior', { behavior: String(behavior || 'exit') }),
    getLoginEasterEggStatus: () => invoke('login_easter_egg_status'),
    unlockLoginEasterEgg: (value) => invoke('login_easter_egg_unlock', { value: String(value || '') }),
    resetLoginEasterEgg: () => invoke('login_easter_egg_reset'),
    cancelPassport: () => invoke('passport_cancel'),
    passportQr: token => invoke('passport_begin', {token: token || null}),
    openNeteaseMusicLogin: () => invoke('provider_login', { provider: 'netease' }),
    openQQMusicLogin: () => invoke('provider_login', { provider: 'qq' }),
    openKugouMusicLogin: () => invoke('provider_login', { provider: 'kugou' }),
    clearNeteaseMusicLogin: () => fetch('/api/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: false })),
    clearQQMusicLogin: () => fetch('/api/qq/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: false })),
    clearKugouMusicLogin: () => fetch('/api/kugou/logout', { method: 'POST' }).then((r) => r.json()).catch(() => ({ ok: false })),
    clearQishuiMusicLogin: () => invoke('passport_cancel').then(() => fetch('/api/qishui/logout', { method: 'POST' })).then((r) => r.json()).catch(() => ({ ok: false })),
    openUpdatePage: (url) => {
      if (url) window.open(String(url), '_blank', 'noopener');
      return Promise.resolve({ ok: true });
    },
    getUpdateState: () => invoke('update_get_state'),
    downloadUpdate: () => invoke('trial_update', { install: false }),
    installUpdate: () => invoke('trial_update', { install: true }),
    onUpdateState: (cb) => listen('update-state', cb),
    restartApp: () => invoke('restart_trial'),
    configureGlobalHotkeys: bindings => invoke('global_hotkeys', { bindings }),
    copyText: async text => {
      try { await navigator.clipboard.writeText(String(text)); return { ok: true }; }
      catch { return { ok: false }; }
    },
    readText: async () => {
      try { return { ok: true, text: await navigator.clipboard.readText() }; }
      catch { return { ok: false }; }
    },
    importJsonFile: () => invoke('fx_archive', { payload: null }),
    exportJsonFile: payload => invoke('fx_archive', { payload: payload || {} }),
    readCurrentFxAutosaveSync: () => ({ ok: true, payload: cachedFxAutosave }),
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
    setDesktopLyricsEnabled: (enabled, payload) => updateLyrics({ ...payload, enabled }),
    updateDesktopLyrics: updateLyrics,
    onDesktopLyricsLockState: (cb) => listen('desktop-lyrics-lock-state', cb),
    onDesktopLyricsEnabledState: (cb) => listen('desktop-lyrics-enabled-state', cb),
    setWallpaperMode: enabled => invoke('wallpaper_mode_set', { enabled: !!enabled }),
    updateWallpaperMode: async () => ({ ok: true, status: await invoke('wallpaper_mode_status') }),
    getWallpaperModeStatus: () => invoke('wallpaper_mode_status'),
    requestGestureCameraPermission: async () => {
      try {
        const stream = await navigator.mediaDevices.getUserMedia({ video: true });
        stream.getTracks().forEach(track => track.stop());
        return { ok: true, granted: true };
      } catch { return { ok: false, granted: false }; }
    },
    updateDesktopIconShields: (payload) => { invoke('full_desktop_icon_shields', { payload: payload || {} }).catch(() => {}); },
    setDesktopSoftwareLocked: (locked) => invoke('full_desktop_set_software_lock', { locked: locked === true }),
    setDesktopIconsVisible: (visible) => invoke('full_desktop_set_icons_visible', { visible: visible !== false }),
    requestDesktopKeyboardFocus: () => invoke('desktop_pointer', {payload: {focus: true}}),
    updateDesktopPointerRoute: payload => { invoke('desktop_pointer', {payload}).catch(() => {}); },
    onWallpaperModeState: (cb) => listen('wallpaper-mode-state', cb),
    onStateChange: (cb) => listen('window-state', cb),
  };

  // Tauri receives Explorer drops directly. Audio paths never need to be
  // extracted by the page, and the audio bytes are not copied through IPC.
  window.addEventListener('mineradio:files-dropped', ({ detail }) => {
    const dropped = normalizeLocal(detail);
    if (dropped.error) return window.showToast?.('本地文件导入失败');
    let image;
    if (dropped.cover) {
      const { base64, name, type } = dropped.cover;
      const bytes = Uint8Array.from(atob(base64), c => c.charCodeAt(0));
      image = new File([bytes], name, { type });
    }
    if (dropped.tracks.length) {
      dropped.tracks.sort((a,b) => a.localPath.localeCompare(b.localPath, 'zh-CN', { numeric: true, sensitivity: 'base' }));
      window.importLocalAudioSongs(dropped.tracks, { coverFile: dropped.tracks.length === 1 ? image : null });
      window.desktopWindow.listLocalMusicLibrary().then(library => {
        window.persistentLocalLibraryTracks = library.tracks.map(track => ({ ...track }));
      }).catch(() => window.showToast?.('本地曲库刷新失败'));
    } else if (image) {
      window.handleCoverFiles([image]);
    } else if (dropped.archives?.length) {
      for (const archive of dropped.archives) window.importUserFxArchiveText(archive.text, archive.name);
    } else {
      window.showToast?.('没有找到可导入的音乐、封面或存档');
    }
  });

  window.addEventListener('DOMContentLoaded', () => {
    document.documentElement.classList.add('desktop-shell-root');
    document.body.classList.add('desktop-shell');
    const refresh = () => withWindowState(invoke('desktop_window_get_state')).catch(() => {});
    window.addEventListener('resize', () => { refresh(); notifyResident(); });
    window.addEventListener('focus', refresh);
    window.addEventListener('blur', refresh);
    document.addEventListener('visibilitychange', () => { refresh(); notifyResident(); });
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
