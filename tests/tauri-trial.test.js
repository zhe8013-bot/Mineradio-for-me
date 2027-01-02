'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

const read = file => fs.readFileSync(path.join(__dirname, '..', 'src-tauri', file), 'utf8');
const script = read('src/bridge.js');
function bridge(invoke, events = {}, navigator = {}) {
  const window = { __TAURI_INTERNALS__: { invoke }, addEventListener() {}, ...events };
  window.top = window;
  vm.runInNewContext(script, { window, navigator, BroadcastChannel: class {} });
  return window.desktopWindow;
}

test('Tauri command permissions use generated slugs and isolate overlay', () => {
  const main = JSON.parse(read('capabilities/default.json'));
  const overlay = JSON.parse(read('capabilities/lyrics.json'));
  const commands = [...read('build.rs').matchAll(/"([a-z_]+)",/g)].map(match => match[1]);
  assert.ok(commands.length > 30);
  const handlers = read('src/lib.rs').match(/tauri::generate_handler!\[([^\]]+)\]/)[1]
    .split(',').map(s => s.trim().split('::').pop()).filter(Boolean);
  assert.deepEqual(handlers.sort(), [...commands].sort());
  const passport = JSON.parse(read('capabilities/passport.json'));
  assert.deepEqual(passport.permissions, ['allow-passport-reply']);
  assert.equal(passport.remote, undefined);
  assert.deepEqual(main.windows, ['main']);
  assert.deepEqual(overlay.windows, ['lyrics']);
  for (const scope of [main, overlay]) assert.deepEqual(scope.remote.urls, ['http://127.0.0.1:*']);
  const mainCommands = commands.filter(c => !['move_lyrics', 'lyrics_pointer_capture', 'passport_reply'].includes(c));
  assert.deepEqual([...main.permissions].sort(),
    ['core:default', ...mainCommands.map(c => 'allow-' + c.replaceAll('_', '-'))].sort());
  assert.deepEqual(overlay.permissions, ['allow-move-lyrics', 'allow-lyrics-pointer-capture']);
  for (const command of commands) {
    const permission = 'allow-' + command.replaceAll('_', '-');
    const scope = ['move_lyrics', 'lyrics_pointer_capture'].includes(command) ? overlay :
      command === 'passport_reply' ? JSON.parse(read('capabilities/passport.json')) : main;
    if (command === 'passport_reply') {
      assert.deepEqual(scope.windows, ['passport']);
      assert.equal(main.permissions.includes('allow-passport-reply'), false);
    }
    assert.ok(scope.permissions.includes(permission), permission);
    if (scope === overlay) assert.equal(main.permissions.includes(permission), false);
    assert.ok(read('src/lib.rs').includes(command + ','), command);
  }
});

test('Tauri imports restore usable local keys and refresh playlist summaries', async () => {
  const api = bridge(async command => {
    switch (command) {
      case 'local_library_list':
      case 'local_library_pick': return { ok: true, tracks: [{ localFileId: 'abc' }] };
      case 'built_in_playlist_create': return { ok: true, playlist: { id: '1' } };
      case 'built_in_playlists_list': return { ok: true, playlists: [{ id: '1' }] };
      default: throw new Error(command);
    }
  });
  for (const result of [await api.pickLocalMusic(true), await api.listLocalMusicLibrary()]) {
    assert.equal(result.tracks[0].localKey, 'abc');
    assert.equal(result.tracks[0].localUrl, '/api/local/audio/abc');
  }
  const created = await api.createBuiltInPlaylist('test');
  assert.equal(created.playlists[0].id, created.playlist.id);
  assert.equal(typeof api.openNeteaseMusicLogin, 'function');
  assert.equal(typeof api.importJsonFile, "function");
  assert.equal(typeof api.exportJsonFile, "function");
});

test('desktop lyric frames preserve drag, font and beat map while the window loads', async () => {
  const calls = [];
  let channel;
  let release;
  const window = { addEventListener() {}, dispatchEvent() {}, __TAURI_INTERNALS__: { invoke: async (cmd, args) => {
    assert.equal(cmd, 'desktop_lyrics');
    calls.push(args);
    if (calls.length === 1) await new Promise(resolve => { release = resolve; });
  } } };
  window.top = window;
  vm.runInNewContext(script, { window, CustomEvent: class {}, BroadcastChannel: class { constructor() { channel = this; } } });
  const send = window.desktopWindow.updateDesktopLyrics;
  const frame = { enabled: true, y: 0.7, beatMapKey: 'song', customFont: { id: 'test' } };
  const first = send(frame);
  await send({ ...frame, customFont: { id: 'test', dataUrl: 'fixture' }, beatMap: [1, 2] });
  await send({ ...frame, text: 'latest' });
  release();
  await first;
  assert.equal(calls[0].reposition, true);
  assert.equal(calls[1].reposition, false);
  assert.equal(calls[1].payload.customFont.dataUrl, 'fixture');
  assert.deepEqual(calls[1].payload.beatMap, [1, 2]);
  await send({ ...frame, text: 'new line' });
  assert.equal(calls.at(-1).payload.customFont.dataUrl, undefined);
  channel.onmessage({ data: { event: 'ready' } });
  await new Promise(setImmediate);
  assert.equal(calls.at(-1).payload.text, 'new line');
  assert.equal(calls.at(-1).payload.customFont.dataUrl, 'fixture');
  await send({ ...frame, y: 0.2, customFont: null, beatMapKey: 'other' });
  assert.equal(calls.at(-1).reposition, true);
  channel.onmessage({ data: { event: 'ready' } });
  await new Promise(setImmediate);
  assert.equal(calls.at(-1).payload.beatMap, undefined);
  assert.equal(calls.at(-1).payload.customFont, null);
  channel.onmessage({ data: { event: 'desktop-lyrics-enabled-state', detail: { enabled: false } } });
  assert.equal(calls.at(-1).payload.enabled, false);
});

test('desktop lyrics use a transparent WebView2 host without a frame bitmap', () => {
  const source = read('src/trial.rs');
  const start = source.indexOf('WebviewWindowBuilder::new(win.app_handle(), "lyrics"');
  assert.ok(start >= 0);
  const builder = source.slice(start, source.indexOf('builder.build()', start));
  for (const option of ['.transparent(true)', '.no_redirection_bitmap(true)', '.shadow(false)',
    '.background_color(tauri::window::Color(0, 0, 0, 0))']) {
    assert.ok(builder.includes(option), option);
  }
});

test('click-through lyrics only toggle for a middle press over the lyrics', async () => {
  const window = { __TAURI_INTERNALS__: { invoke: async (cmd, args) => ({ cmd, active: args.active }) } };
  vm.runInNewContext(read('src/lyrics.js'), { window, BroadcastChannel: class {} });
  const overlay = window.desktopOverlay;
  await overlay.setLyricsHotBounds({ left: 20, right: 300, top: 80, bottom: 120 });
  const toggles = [];
  overlay.onLyricsPointer((point, toggle) => { if (toggle) toggles.push(point.clientX); });
  window.__mineradioLyricsPointer([70, 45], true);
  window.__mineradioLyricsPointer([90, 90], false);
  window.__mineradioLyricsPointer([100, 90], true);
  window.__mineradioLyricsPointer(null, true);
  assert.deepEqual(toggles, [100]);
  assert.deepEqual(await overlay.setLyricsPointerCapture(false), {cmd: 'lyrics_pointer_capture', active: false});
});

function playlistRenderer() {
  const context = vm.createContext({
    window: {}, document: { getElementById: () => ({ addEventListener() {} }) },
    PLAYLIST_DETAIL_INITIAL_RENDER: 2, PLAYLIST_DETAIL_BATCH_SIZE: 2,
    console, setTimeout, clearTimeout, playMode: 'list', cloneSong: song => ({ ...song }),
    safeRenderQueuePanel() {}, rebuildUserPlaylistsFromCatalog() {}
  });
  for (const file of ['00-built-in-playlists', '02-playlist-detail', '03-podcast-playlist-loaders']) {
    vm.runInContext(read('../public/js/modules/06-lyrics/' + file + '.js'), context);
  }
  context.renderPlaylistPanelDetailRows = () => {};
  return context;
}

test('removing a track from a partial built-in playlist leaves later rows reachable', async () => {
  const ctx = playlistRenderer();
  const tracks = [1, 2, 3, 4].map(id => ({ id }));
  ctx.window.desktopWindow = bridge(async (command, args) => {
    if (command === 'built_in_playlist_remove_track') {
      tracks.splice(args.index, 1);
      return { ok: true };
    }
    if (command === 'built_in_playlists_list') return { playlists: [{id:'p',trackCount:tracks.length}] };
    assert.equal(command, 'built_in_playlist_page');
    assert.equal(args.options.offset, 1);
    return { ok: true, tracks: tracks.slice(1), total:3, hasMore:false, nextOffset:3 };
  });
  const st = Object.assign(ctx.playlistPanelDetailState, {
    key:'mineradio:p', tracks:tracks.slice(0,2), total:4, hasMore:true, nextOffset:2
  });
  await ctx.removeTrackFromBuiltInPlaylist('p', 0);
  assert.equal(st.hasMore, true);
  assert.equal(st.total, 3);
  assert.equal(await ctx.loadMorePlaylistPanelDetailTracks('scroll'), true);
  assert.deepEqual(st.tracks.map(row => row.id), [2, 3, 4]);
  assert.equal(st.hasMore, false);
});

test('opaque Qishui cursors survive scrolling and queue hydration', async () => {
  const ctx = playlistRenderer();
  const cursor = '9007199254740993+/=';
  ctx.apiJson = async path => {
    assert.equal(new URL(path, 'http://localhost').searchParams.get('cursor'), cursor);
    return { tracks:[{id:'b'}], nextOffset:2, nextCursor:'next', hasMore:true };
  };
  const st = Object.assign(ctx.playlistPanelDetailState, {
    key:'qishui:p', tracks:[{id:'a'}], total:3, hasMore:true, nextOffset:1, nextCursor:cursor
  });
  assert.equal(await ctx.loadMorePlaylistPanelDetailTracks('scroll'), true);
  assert.equal(st.nextCursor, 'next');
  ctx.playQueue = [{id:'a'}];
  ctx.queueHydrationState = {token:1,active:true,queueRef:ctx.playQueue,provider:'qishui',
    sourceId:'p',playlistId:'qishui:p',nextOffset:1,nextCursor:cursor};
  assert.equal(await ctx.hydratePlaylistQueueNextPage('test'), true);
  assert.equal(ctx.playQueue[1].id,'b');
  assert.equal(ctx.queueHydrationState.nextCursor, 'next');
});

test('playlist catalog follows hasMore without a total and stops on a repeated page', async () => {
  const source = read('../public/js/modules/06-lyrics/01-playlist-panel-shell.js');
  for (const provider of ['netease', 'qq', 'qishui']) {
    const state = { hasMore: true, nextOffset: 0, loaded: 0 };
    const requests = [];
    const ctx = vm.createContext({
      PLAYLIST_CATALOG_FIRST_PAGE_SIZE: 1, PLAYLIST_CATALOG_BACKGROUND_PAGE_SIZE: 2,
      playlistCatalogSyncState: { token: 1, providers: { [provider]: state } },
      loginStatus: {loggedIn:true}, qqLoginStatus: {loggedIn:true}, qishuiLoginStatus: {loggedIn:true},
      isPlaylistPanelVisibleForRender: () => false, console,
      apiJson: async path => {
        requests.push(new URL(path, 'http://localhost').searchParams);
        return {playlists:[{id:Math.min(2,requests.length)}],hasMore:true,nextCursor:'a+b'};
      }
    });
    vm.runInContext(source.slice(source.indexOf('function playlistCatalogProviderArray('),
      source.indexOf('function playlistCatalogHasPendingPages(')), ctx);
    ctx.rebuildUserPlaylistsFromCatalog = () => {};
    await ctx.loadPlaylistCatalogProviderPage(provider);
    assert.equal(state.hasMore, true);
    await ctx.loadPlaylistCatalogProviderPage(provider);
    assert.equal(requests[1].get('offset'), '1');
    if (provider === 'qishui') assert.equal(requests[1].get('cursor'), 'a+b');
    assert.equal(state.loaded, 2);
    await ctx.loadPlaylistCatalogProviderPage(provider);
    assert.equal(state.hasMore, false);
  }
});

test('desktop services route through scoped native commands', async () => {
  const api = bridge(async (command, params) => ({ command, params }));
  for (const [provider, login] of [['netease', api.openNeteaseMusicLogin], ['qq', api.openQQMusicLogin], ['kugou', api.openKugouMusicLogin]]) {
    const reply = await login();
    assert.equal(reply.command, 'provider_login');
    assert.equal(reply.params.provider, provider);
  }
  assert.equal((await api.passportQr()).params.token, null);
  assert.equal((await api.passportQr('fixture')).params.token, 'fixture');
  const request = await api.purgeSystemMemory({ mask: 8, manual: true });
  assert.equal(request.command, 'memory_purge');
  assert.equal(request.params.options.mask, 8);
  assert.equal((await api.wallpaperSceneResources({action:'index'})).command, 'scene_resources');
  assert.equal((await api.activateWallpaperEngineDwmSurface({sessionId:'test'})).params.action, 'activate');
});

test('Wallpaper Engine distinguishes a missing application from an empty library', async () => {
  const status = { classList: { toggle() {} } };
  const ctx = { setTimeout() {}, document: { addEventListener() {}, getElementById: id => id === 'wallpaper-engine-library-status' ? status : null } };
  const api = bridge(async (command, params) => {
    assert.equal(command, 'wallpaper_library');
    assert.equal(params.action, 'list');
    return {ok:true, runtime:{available:true, libraryCount:2}, count:0};
  });
  ctx.window = { desktopWindow:api, addEventListener() {} };
  const source = fs.readFileSync(path.join(__dirname,'../public/js/modules/07-fx/03-wallpaper-engine-library.js'),'utf8');
  vm.runInNewContext(source,ctx);
  const snapshot = await api.listWallpaperEngineProjects({force:true});
  ctx.updateWallpaperEngineLibraryStatus(snapshot);
  assert.match(status.textContent,/Steam 库 2 个/);
  assert.match(status.textContent,/已找到 Wallpaper Engine 主程序/);
  assert.match(status.textContent,/431960/);
  snapshot.runtime.available = false;
  snapshot.count = 1;
  ctx.updateWallpaperEngineLibraryStatus(snapshot);
  assert.match(status.textContent,/未找到主程序/);
  assert.doesNotMatch(status.textContent,/431960/);
  assert.equal(ctx.wallpaperEngineMediaUrl({id:'1234'},'preview'),'/api/local/wallpaper/preview/1234');
});

test('Tauri Scene uses verified native engine first and never retries an unavailable launcher', async () => {
  const source = fs.readFileSync(path.join(__dirname, '../public/js/modules/07-fx/03-wallpaper-engine-library.js'), 'utf8');
  const api = bridge(async (command, args) => ({command, args}));
  const ctx = {
    console: {warn() {}}, setTimeout() {},
    document: {addEventListener() {}, getElementById() { return null; }},
    window: {desktopWindow:api, addEventListener() {}}
  };
  vm.runInNewContext(source, ctx);
  const item = {id:'example'};
  ctx.wallpaperEngineSelection = {active:true, id:item.id};
  ctx.wallpaperEngineLayerToken = 5;
  const runtime = {embeddedScenes:true, nativeVerified:true};
  ctx.wallpaperEngineLibrarySnapshot = {runtime};
  const calls = [];
  ctx.startWallpaperEngineExternalBackground = async () => { calls.push('native'); };
  ctx.startWallpaperScene = async () => { calls.push('embedded'); };
  await ctx.startWallpaperEngineNativeBackground(item,5);
  assert.deepEqual(calls.splice(0),['native']);
  ctx.startWallpaperEngineExternalBackground = async () => { calls.push('native'); throw Error('no DWM'); };
  await ctx.startWallpaperEngineNativeBackground(item,5);
  assert.deepEqual(calls.splice(0),['native','embedded']);
  runtime.nativeVerified = false;
  await ctx.startWallpaperEngineNativeBackground(item,5);
  assert.deepEqual(calls.splice(0),['embedded']);
  ctx.stopWallpaperScene = () => {};
  ctx.startWallpaperScene = async () => { calls.push('embedded'); throw Error('unsupported'); };
  await assert.rejects(ctx.startWallpaperEngineNativeBackground(item,5),/unsupported/);
  assert.deepEqual(calls,['embedded']);
  assert.equal((await api.chooseWallpaperEngineRuntime()).args.action,'choose-engine');
  assert.equal((await api.listWallpaperEngineProjects({force:true})).args.id,'refresh');
  assert.equal((await api.listWallpaperEngineProjects()).args.id,null);
  assert.doesNotMatch(read('src/wallpapers.rs'),/MessageDialog|确认路径可信/);
});

test('Tauri DWM reuses the verified scene for controls without a picker or browser capture', async () => {
  const calls = [];
  const sessionId = 'a'.repeat(24);
  let mode = 'dwm-thumbnail';
  let mediaRequests = 0;
  const api = bridge(async (cmd, params) => {
    assert.equal(cmd, 'scene_control');
    calls.push(params);
    if (params.action === 'start') return {ok:true, sessionId, captureMode:mode};
    if (params.action === 'capture') return {ok:true, accepted:true, captureReady:true};
    return {ok:true};
  });
  const modules = name => fs.readFileSync(path.join(__dirname, '../public/js/modules', name), 'utf8');
  const script = modules('07-fx/03-wallpaper-engine-library.js');
  assert.doesNotMatch(script + read('src/bridge.js'), /chooseNativeSceneWindow|选择场景窗口|请只选择刚启动/);
  assert.doesNotMatch(read('src/wallpapers.rs'), /window-picker/);
  assert.equal(api.prepareWallpaperEngineGlassCapture, undefined);
  const classes = new Set();
  const body = {classList:{
    add: key => classes.add(key), contains:key=>classes.has(key), remove:key=>classes.delete(key),
    toggle(key,state) {if (state) classes.add(key); else classes.delete(key);}
  }};
  const bar = {classList:{contains:k=>k==='visible'},getBoundingClientRect:()=>({
    left:100,top:600,right:1180,bottom:700,width:1080,height:100
  })};
  const elements = {'bottom-bar':bar};
  const ctx = {
    console:{warn(){}}, setTimeout() {}, clearTimeout(){}, performance:{now:()=>100},
    requestAnimationFrame(){}, getComputedStyle:()=>({opacity:1,borderRadius:'50px'}),
    document: {body,addEventListener(){},getElementById:id=>elements[id] || null,
      createElement(){ throw Error('unexpected dialog'); }},
    navigator: {mediaDevices:{getDisplayMedia(){mediaRequests++;throw Error('no picker');}}},
    window:{desktopWindow:api,addEventListener(){},innerWidth:1280,innerHeight:720}
  };
  vm.runInNewContext(script,ctx);
  vm.runInNewContext(modules('05-playback/15-control-glass-animations.js'),ctx);
  elements['wallpaper-engine-layer']={dataset:{},classList:{remove(){}}};
  ctx.applyWallpaperEngineVisualSettings = () => {};
  ctx.clearWallpaperEngineFreezeFrame = () => {};
  ctx.updateWallpaperEngineEntryUi = () => {};
  ctx.wallpaperEngineSelection = {active:true,id:'example',kind:'engine'};
  ctx.wallpaperEngineLibrarySnapshot={runtime:{nativeVerified:true,embeddedScenes:true}};
  ctx.wallpaperEngineLayerToken=7;
  const item={id:'example'};
  await ctx.startWallpaperEngineExternalBackground(item,7);
  assert.ok(classes.has('wallpaper-engine-dwm-active'));
  ctx.syncWallpaperEngineControlGlassSurface(true);
  ctx.syncWallpaperEngineControlGlassSurface(true);
  assert.equal(ctx.scheduleWallpaperEngineGlassSamplerCapture(sessionId,7,0),false);
  assert.equal(await ctx.ensureWallpaperEngineGlassSamplerCapture(sessionId,7,1),false);
  assert.deepEqual(calls.map(c=>c.action),['start','capture','glass']);
  assert.equal(calls[2].options.sessionId,sessionId);
  assert.equal(calls[2].options.active,true);
  bar.classList.contains=()=>false;
  ctx.syncWallpaperEngineControlGlassSurface(true);
  assert.equal(calls.at(-1).options.active,false);
  await assert.rejects(ctx.openWallpaperEngineCaptureStream(sessionId,60,''), /UNSUPPORTED/);
  let fallback = 0;
  ctx.startWallpaperScene = async () => { fallback++; };
  mode='window-picker';
  await ctx.startWallpaperEngineNativeBackground(item,7);
  assert.equal(fallback,1);
  assert.equal(mediaRequests,0);
  mode = 'dwm-thumbnail';
  api.reportWallpaperEngineCaptureResult = async () => ({
    ok: false, accepted: false, captureReady: false, error: 'WALLPAPER_ENGINE_AUDIO_SUPPRESSION_FAILED'
  });
  await ctx.startWallpaperEngineNativeBackground(item,7);
  assert.equal(fallback,2, 'an unconfirmed mute must fall back to the silent embedded renderer');
  assert.equal(calls.at(-1).action, 'stop');
  assert.equal(calls.at(-1).options.sessionId, sessionId);
});

test('a late fullscreen reply cannot overwrite a newer windowed restore', async () => {
  const events = [];
  let finishEnter;
  const window = {
    __TAURI_INTERNALS__: {
      invoke(command) {
        if (command === 'desktop_window_toggle_fullscreen') {
          return new Promise(resolve => { finishEnter = resolve; });
        }
        assert.equal(command, 'desktop_window_exit_fullscreen_windowed');
        return Promise.resolve({ isFullScreen: false });
      }
    },
    addEventListener() {},
    dispatchEvent(event) { events.push([event.type, event.detail.isFullScreen]); }
  };
  window.top = window;
  vm.runInNewContext(script, {
    window, BroadcastChannel: class {},
    CustomEvent: class {
      constructor(type, { detail }) { this.type = type; this.detail = detail; }
    }
  });
  const entering = window.desktopWindow.toggleFullscreen();
  await window.desktopWindow.exitFullscreenWindowed();
  finishEnter({ isFullScreen: true });
  await entering;
  assert.deepEqual(events, [['mineradio:window-state', false]]);
});

test('renderer can read visual settings written on disk and the latest in-memory save', async () => {
  const writes = [];
  const window = {
    __MINERADIO_INITIAL_FX_AUTOSAVE__: { autosavedAt: 9, quality: 'high' },
    __TAURI_INTERNALS__: { async invoke(cmd,args) { writes.push([cmd,args]); return {ok:true}; } },
    addEventListener() {}
  };
  window.top = window;
  const ctx = vm.createContext({ window, BroadcastChannel: class {} });
  vm.runInContext(script,ctx);
  const visual = read('../public/js/modules/02-visual/04-visual-settings-persistence.js');
  for (const fn of ['plainCurrentFxAutosavePayload','readDesktopCurrentFxAutosaveRaw']) {
    const i = visual.indexOf('function '+fn+'(');
    vm.runInContext(visual.slice(i,visual.indexOf('\n}',i)+2),ctx);
  }
  assert.equal(ctx.readDesktopCurrentFxAutosaveRaw().quality,'high');
  window.desktopWindow.saveCurrentFxAutosaveSync({quality:'eco'});
  assert.equal(ctx.readDesktopCurrentFxAutosaveRaw().quality,'eco');
  await window.desktopWindow.saveCurrentFxAutosave({quality:'ultra'});
  assert.equal(ctx.readDesktopCurrentFxAutosaveRaw().quality,'ultra');
  assert.equal(writes[1][1].payload.quality,'ultra');
});

test('cache selection is applied explicitly and archive import never accepts renderer paths', async () => {
  const api = bridge(async (cmd,args)=>({cmd,args}));
  const cache = await api.setCacheSettings({rootPath:'picked'});
  assert.equal(cache.cmd,'cache_settings');
  assert.equal(cache.args.rootPath,'picked');
  const load = await api.importJsonFile('unused.json');
  assert.equal(load.cmd,'fx_archive');
  assert.equal(load.args.payload,null);
  const save = await api.exportJsonFile({text:'{}',defaultName:'profile.json'});
  assert.equal(save.cmd,'fx_archive');
  assert.equal(save.args.payload.text,'{}');
});

test('drop events keep track identities, sort naturally, refresh library and import archives', async () => {
  const events = {};
  const tracks = [{localPath:'10.mp3',localFileId:'a'},{localPath:'2.mp3',localFileId:'b'}];
  const window = {
    addEventListener(key,fn) {events[key]=fn;},
    importLocalAudioSongs(items){this.songs=items;},
    importUserFxArchiveText(text,name){this.archive=[text,name];},
    __TAURI_INTERNALS__:{async invoke(command){assert.equal(command,'local_library_list');return {tracks};}}
  };
  window.top=window;
  vm.runInNewContext(script,{window,BroadcastChannel:class {}});
  const drop = events['mineradio:files-dropped'];
  drop({detail:{tracks}});
  assert.equal(window.songs[0].localKey,'b');
  assert.equal(window.songs[0].localUrl,'/api/local/audio/b');
  await new Promise(resolve=>setImmediate(resolve));
  assert.equal(window.persistentLocalLibraryTracks.length,2);
  drop({detail:{archives:[{name:'preset.json',text:'{}'}]}});
  assert.deepEqual(window.archive,['{}','preset.json']);
});

test('a delayed host resize cannot reattach a stopped Wallpaper Engine scene',async()=>{
  const events={}, emitted=[];
  const document = {documentElement:{classList:{add(){}}}, body:{classList:{add(){}}}, addEventListener(){}};
  let timer;
  const window = {
    addEventListener(key,fn){events[key]=fn;},
    dispatchEvent(event){if(event.type.endsWith('host-bounds')) emitted.push(event.detail);},
    setTimeout(fn){timer=fn;},clearTimeout(){},
    __TAURI_INTERNALS__:{async invoke(command,args){return args.action==='start'?{ok:true,sessionId:'abc'}:{};}}
  };
  window.top=window;
  vm.runInNewContext(script,{window,document,BroadcastChannel:class {},CustomEvent:class{
    constructor(type,{detail}){this.type=type;this.detail=detail;}
  }});
  events.DOMContentLoaded();
  await window.desktopWindow.startWallpaperEngineScene({});
  events.resize();timer();
  assert.equal(emitted[0].phase,'resident');
  assert.equal(emitted[0].sessionId,'abc');
  events.resize();
  await window.desktopWindow.stopWallpaperEngineScene({sessionId:'abc'});
  timer();
  assert.equal(emitted.length,1);
});

test('inventory of original desktop functions and intentional native replacements', () => {
  const original = read('../desktop/preload.js');
  const api = bridge(async () => ({}));
  const entries = Array.from(original.matchAll(/^  (\w+):/gm), match=>match[1]);
  assert.equal(entries.length,89);
  assert.deepEqual(entries.filter(k=>!(k in api)).sort(),
    ['exportLoginCookie','importLocalMusicFiles','prepareWallpaperEngineGlassCapture']);
  assert.equal(typeof api.pickLocalMusic,'function');
  assert.equal(api.nativeWallpaperGlass,true);
  assert.match(read('src/lib.rs'),/WindowEvent::DragDrop/);
  assert.doesNotMatch(read('src/bridge.js'),/getDisplayMedia/);
});

test('Tauri sync FX reports a pending write, failed writes do not survive restart', async () => {
  const initial = { __MINERADIO_INITIAL_FX_AUTOSAVE__: { value: 1 } };
  const calls = [];
  const reject = async (cmd, { payload }) => {
    calls.push([cmd, payload.value]);
    throw new Error('write failed');
  };
  const api = bridge(reject, initial);
  const queued = api.saveCurrentFxAutosaveSync({ value: 2 });
  assert.deepEqual({ ...queued }, { pending: true });
  assert.equal(api.readCurrentFxAutosaveSync().payload.value, 2);
  await assert.rejects(api.saveCurrentFxAutosave({ value: 3 }), /write failed/);
  assert.deepEqual(calls, [['fx_autosave_save', 2], ['fx_autosave_save', 3]]);
  assert.equal(bridge(reject, initial).readCurrentFxAutosaveSync().payload.value, 1);
});

test('Tauri cancellation, camera release and status-only wallpaper update', async () => {
  const calls = [];
  let stopped = 0;
  const api = bridge(async cmd => {
    calls.push(cmd);
    return { ok: false, cancelled: true };
  }, {}, { mediaDevices: { async getUserMedia() {
    return { getTracks: () => [1, 2].map(() => ({ stop() { stopped++; } })) };
  } } });
  assert.equal((await api.createBuiltInPlaylist('fixture')).cancelled, true);
  assert.equal((await api.updateWallpaperMode({ enabled: true })).status.ok, false);
  assert.deepEqual(calls, ['built_in_playlist_create', 'wallpaper_mode_status']);
  assert.equal((await api.requestGestureCameraPermission()).granted, true);
  assert.equal(stopped, 2);
  const denied = bridge(async () => {}, {}, { mediaDevices: {
    async getUserMedia() { throw new Error('denied'); }
  } });
  assert.equal((await denied.requestGestureCameraPermission()).granted, false);
});

function electronBridge(ipcRenderer) {
  let api;
  const contextBridge = { exposeInMainWorld(name, value) {
    assert.equal(name, 'desktopWindow');
    api = value;
  } };
  vm.runInNewContext(read('../desktop/preload.js'), {
    require: () => ({ contextBridge, ipcRenderer }), window: { addEventListener() {} }
  });
  return api;
}

test('Electron forwards sync failures and delegates camera, playlist and wallpaper directly', async () => {
  const calls = [];
  const api = electronBridge({
    sendSync(cmd, payload) {
      return cmd === 'mineradio-current-fx-autosave-read-sync'
        ? { payload: 1 } : { ok: false, cmd, payload };
    },
    async invoke(cmd, payload) {
      calls.push([cmd, payload]);
      if (cmd.endsWith('autosave-save')) throw new Error('disk full');
      return { ok: false };
    }
  });
  assert.deepEqual(api.saveCurrentFxAutosaveSync(2),
    { ok: false, cmd: 'mineradio-current-fx-autosave-save-sync', payload: 2 });
  assert.equal(api.readCurrentFxAutosaveSync().payload, 1);
  await assert.rejects(api.saveCurrentFxAutosave(3), /disk full/);
  await api.createBuiltInPlaylist('fixture');
  await api.updateWallpaperMode({ enabled: true });
  await api.requestGestureCameraPermission();
  assert.deepEqual(calls, [
    ['mineradio-current-fx-autosave-save', 3], ['mineradio-built-in-playlist-create', 'fixture'],
    ['mineradio-wallpaper-update', { enabled: true }], ['mineradio-gesture-camera-request-permission', undefined]
  ]);
});

test('both bridges remove only the subscribed update listener', () => {
  const { EventEmitter } = require('node:events');
  for (const tauri of [true, false]) {
    const events = new EventEmitter();
    const api = tauri ? bridge(async () => {}, {
      addEventListener: events.on.bind(events), removeEventListener: events.off.bind(events)
    }) : electronBridge(events);
    const name = tauri ? 'mineradio:update-state' : 'mineradio-update-state';
    const values = [];
    const off = api.onUpdateState(v => values.push(v.id));
    const other = api.onUpdateState(() => {});
    events.emit(name, { detail: { id: 1 } }, { id: 1 });
    off();
    events.emit(name, { detail: { id: 2 } }, { id: 2 });
    assert.deepEqual(values, [1]);
    assert.equal(events.listenerCount(name), 1);
    other();
    assert.equal(events.listenerCount(name), 0);
  }
});
