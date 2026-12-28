'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

const read = file => fs.readFileSync(path.join(__dirname, '..', 'src-tauri', file), 'utf8');
const script = read('src/bridge.js');
function bridge(invoke) {
  const window = { __TAURI_INTERNALS__: { invoke }, addEventListener() {} };
  window.top = window;
  vm.runInNewContext(script, { window, BroadcastChannel: class {} });
  return window.desktopWindow;
}

test('Tauri command permissions use generated slugs and isolate overlay', () => {
  const main = JSON.parse(read('capabilities/default.json'));
  const overlay = JSON.parse(read('capabilities/lyrics.json'));
  const commands = [...read('build.rs').matchAll(/"([a-z_]+)",/g)].map(match => match[1]);
  assert.ok(commands.length > 30);
  assert.deepEqual(overlay.permissions, ['allow-move-lyrics']);
  for (const command of commands) {
    const permission = 'allow-' + command.replaceAll('_', '-');
    const scope = command === 'move_lyrics' ? overlay :
      command === 'passport_reply' ? JSON.parse(read('capabilities/passport.json')) : main;
    if (command === 'passport_reply') {
      assert.deepEqual(scope.windows, ['passport']);
      assert.equal(main.permissions.includes('allow-passport-reply'), false);
    }
    assert.ok(scope.permissions.includes(permission), permission);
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
