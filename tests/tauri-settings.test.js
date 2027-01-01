'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const read = file => fs.readFileSync(path.join(__dirname, '..', file), 'utf8');
const moduleText = name => read('public/js/modules/' + name + '.js');
const turn = () => new Promise(resolve => setImmediate(resolve));

function desktop(invoke) {
  const events = {};
  const window = {
    addEventListener(name, cb) { events[name] = cb; },
    __TAURI_INTERNALS__: { invoke }
  };
  window.top = window;
  vm.runInNewContext(read('src-tauri/src/bridge.js'), { window, BroadcastChannel: class {} });
  return { window, api: window.desktopWindow, events };
}

test('DWM receives the last pan/opacity and glass bounds even with capture in flight', async () => {
  const requests = [], release = {};
  const sessionId = 'b'.repeat(24);
  const { api } = desktop(async (command, {action, options}) => {
    assert.equal(command, 'scene_control');
    if (action === 'start') return { ok: true, sessionId };
    if (action === 'stop') return { ok: true };
    requests.push([action, options.left ?? options.opacity]);
    if (!release[action]) await new Promise(resolve => { release[action] = resolve; });
    return {ok: true};
  });
  await api.startWallpaperEngineScene({});
  for (let n = 1; n <= 9; n++) {
    api.updateWallpaperEngineVisualSettings({sessionId, opacity: n / 10, positionX: n / 20});
    api.updateWallpaperEngineGlassSurface({sessionId, left: n});
  }
  assert.deepEqual(requests, [['visual', 0.1], ['glass', 1]]);
  release.visual();
  release.glass();
  await turn();
  assert.deepEqual(requests.slice(2), [['visual', 0.9], ['glass', 9]]);
  await api.stopWallpaperEngineScene({sessionId});
  await api.updateWallpaperEngineVisualSettings({sessionId, opacity: 1});
  assert.equal(requests.length, 4);
});

test('the renderer sends 16-bit scene coordinates through the desktop bridge', () => {
  const calls = [];
  const {window} = desktop(async (_, params) => { calls.push(params); return {ok:true}; });
  const handlers = {};
  const ctx = { window, setTimeout() {}, document: {
    addEventListener(name, cb) { handlers[name] = cb; }, getElementById() { return null; },
    documentElement: {clientWidth:801, clientHeight:601}
  }};
  vm.runInNewContext(moduleText('07-fx/03-wallpaper-engine-library'), ctx);
  ctx.wallpaperEngineCaptureMode = 'dwm-thumbnail';
  ctx.wallpaperEngineNativeSessionId = 'c'.repeat(24);
  handlers.pointermove({clientX:200, clientY:450});
  ctx.flushWallpaperEnginePointerActivity();
  assert.equal(calls[0].action, 'pointer');
  assert.equal(calls[0].options.sessionId, ctx.wallpaperEngineNativeSessionId);
  assert.equal(calls[0].options.xUnit, 16384);
  assert.equal(calls[0].options.yUnit, 49151);
});

test('embedded wallpaper re-reads refresh rate when moving displays and respects the foreground limit', async () => {
  const {window} = desktop(async (_, {options}) => {
    assert.equal(options.action, 'display');
    return {ok: true, displayFps: 144};
  });
  let requested = 120;
  const sent = [];
  const ctx = { window, innerWidth: 800, innerHeight: 600, devicePixelRatio: 1,
    wallpaperEngineCaptureFpsPreference: () => requested,
    document: {addEventListener() {}} };
  vm.runInNewContext(moduleText('07-fx/03a-wallpaper-scene-runtime'), ctx);
  ctx.wallpaperSceneSession = {displayFps: 60, port: {postMessage: message => sent.push(message.fps)}};
  ctx.syncWallpaperSceneRendering(true);
  await turn();
  requested = 0;
  ctx.syncWallpaperSceneRendering(false);
  assert.deepEqual(sent, [120, 144]);
});

function player() {
  class Media {
    constructor() { this.volume = 1; this.currentTime = 1; this.paused = false; this.sinkId = ''; }
    async setSinkId(id) { this.sinkId = id; }
    addEventListener() {}
    play() { this.paused = false; return Promise.resolve(); }
    pause() { this.paused = true; }
    removeAttribute() {}
    load() {}
  }
  const storage = new Map(), toasts = [], list = {}, body = {};
  const ctx = {
    console: {warn() {}}, window: {}, performance, audio: new Media(), audioCtx: new Media(), uiSfxCtx: null,
    gainNode: {gain: {value: 1, cancelScheduledValues(){}, setValueAtTime(v) { this.value = v; }}},
    targetVolume: 0.25, audioFadeEnvelope: 1, AUDIO_SILENCE_GAIN: 0.0001, audioReady: true,
    audioOutputDeviceId: '', audioOutputDevices: [{deviceId:'cable', label:'CABLE Input'}], audioInputDevices: [],
    audioOutputMirrorDeviceIds: [], audioOutputMirrorElements: {}, audioOutputMirrorRuntime: {},
    audioOutputMirrorSyncTimer: 0, audioInputBridgeState: {enabled:false, deviceId:''},
    AUDIO_INPUT_BRIDGE_STORE_KEY: 'bridge', AUDIO_OUTPUT_DEVICE_STORE_KEY: 'primary', AUDIO_OUTPUT_MIRROR_STORE_KEY: 'mirrors',
    Audio: Media, HTMLMediaElement: Media, setInterval: () => 1, clearInterval() {}, requestAnimationFrame() {},
    document: { getElementById: id => ({'audio-output-list':list, 'audio-output-workflow-body':body})[id] },
    localStorage: {getItem: k => storage.get(k), setItem: (k,v) => storage.set(k,v)}, storage, toasts, body,
    showToast: text => toasts.push(text), clampRange: (v,a,b) => Math.max(a, Math.min(b,v))
  };
  ctx.audio.src = 'fixture';
  ctx.audioSourceMedia = ctx.audio;
  vm.runInNewContext(moduleText('05-playback/00-api-quality-output'), ctx);
  vm.runInNewContext(moduleText('05-playback/08-audio-graph-controls'), ctx);
  ctx.escHtml = String;
  return ctx;
}

test('a failed Web Audio switch keeps the working route, bridge preference and mirrors', async () => {
  const p = player();
  assert.equal(await p.setAudioOutputDevice('speakers', false), true);
  p.audioOutputMirrorDeviceIds = ['cable'];
  p.audioCtx.setSinkId = async () => { throw new Error('NotAllowedError'); };
  assert.equal(await p.setAudioInputBridgeDevice('cable', true), false);
  assert.equal(p.audioCtx.sinkId, 'speakers');
  assert.equal(p.storage.get('primary'), 'speakers');
  assert.equal(JSON.parse(p.storage.get('bridge')).enabled, false);
  assert.deepEqual(p.audioOutputMirrorDeviceIds, ['cable']);
  assert.match(p.toasts.at(-1), /失败/);
  assert.doesNotMatch(p.body.innerHTML, /已接入/);
  assert.equal(await p.setAudioOutputDevice('', true), false);
  assert.match(p.toasts.at(-1), /失败/);
});

test('UI tones and a silent capture analyser cannot confirm the virtual microphone', async () => {
  const p = player(), media = p.audio;
  p.uiSfxCtx = new p.Audio();
  p.audio = null;
  p.gainNode = null;
  assert.equal(await p.setAudioInputBridgeDevice('cable', true), null);
  assert.match(p.body.innerHTML, /虚拟麦克风 待连接/);
  assert.match(p.toasts.at(-1), /播放时/);
  p.audio = media;
  media.setSinkId = async () => { throw new Error('NotFoundError'); };
  assert.equal(await p.applyAudioOutputDevice(media), false);
  assert.match(p.body.innerHTML, /虚拟麦克风 连接失败/);
  delete media.setSinkId;
  assert.equal(await p.applyAudioOutputDevice(media), true);
  assert.match(p.body.innerHTML, /虚拟麦克风 已接入/);
  assert.equal(media.sinkId, 'cable');
  assert.equal(await p.setAudioInputBridgeDevice('cable', true), true);
  assert.equal(media.sinkId, '');
  assert.equal(p.readAudioInputBridgePreference().enabled, false);
});

test('rapid changes are applied in order and a preload cannot overwrite the primary status', async () => {
  const p = player();
  let release;
  p.audioCtx.setSinkId = async function (id) {
    if (id === 'a') await new Promise(resolve => { release = resolve; });
    this.sinkId = id;
  };
  const a = p.setAudioOutputDevice('a', false);
  const b = p.setAudioOutputDevice('b', false);
  await turn();
  release();
  await Promise.all([a,b]);
  assert.equal(p.audioCtx.sinkId, 'b');
  assert.equal(p.storage.get('primary'), 'b');
  const preload = new p.Audio();
  preload.setSinkId = async () => { throw Error('unavailable'); };
  assert.equal(await p.applyAudioOutputDevice(preload), false);
  assert.ok(p.audioOutputRouteConfirmed());
});

test('volume changes and mute persist through later frames of an active fade', () => {
  const p = player();
  let tick;
  Object.assign(p, {audioElementFadeFrame:0, audioFadeTimer:null, audioFadeSerial:0,
    AUDIO_FADE_IN_MS: 1000, AUDIO_FADE_OUT_MS: 400,
    performance:{now: () => 0}, requestAnimationFrame:fn => { tick = fn; return 1; }});
  p.writeAudioOutputGain(0);
  p.rampAudioOutputGain(0.25, 1000);
  tick(300);
  p.setVolume(0.1, true);
  tick(500);
  assert.ok(p.audio.volume * p.gainNode.gain.value < 0.1);
  p.setVolume(0, true);
  tick(1000);
  assert.equal(p.audio.volume, 0);
  assert.equal(p.gainNode.gain.value, 0);
});

test('mirror follows both gain stages during fades and shelf sounds respect mute', async () => {
  const p = player();
  p.audioOutputMirrorDeviceIds = ['mirror'];
  p.writeAudioOutputGain(0.25);
  p.syncAudioOutputMirrors();
  await turn();
  const mirror = p.audioOutputMirrorElements.mirror;
  assert.equal(p.audio.volume, 0.5);
  assert.equal(mirror.volume, 0.25);
  p.writeAudioOutputGain(0.0625);
  p.syncAudioOutputMirrors();
  assert.equal(mirror.volume, 0.0625);
  p.targetVolume = 0;
  p.writeAudioOutputGain(0);
  p.syncAudioOutputMirrors();
  assert.equal(mirror.volume, 0);
  p.ensureUiSfxContext = () => assert.fail('muted tick opened an audio context');
  p.playShelfSelectTick(1);
  p.gainNode = null;
  p.audio.volume = 0.4;
  p.syncAudioOutputMirrors();
  assert.equal(mirror.volume, 0.4);
});

function keyboard(invoke) {
  const { window, api, events } = desktop(invoke);
  const keys = [];
  const ctx = { window, getDesktopWindowApi: () => api, desktopWindowState: {}, desktopWallpaperRuntimeState: {},
    fx: {}, hotkeyCaptureState: null, hotkeyGlobalStatus: {}, freeCamera: null, escHtml: String,
    isTypingTarget: () => false, document: {
      addEventListener(name, cb) { if (name === 'keydown') keys.push(cb); },
      getElementById() { return null; }
    }
  };
  const stores = moduleText('00-state/00-core-stores');
  vm.runInNewContext(stores.slice(stores.indexOf('var HOTKEY_ACTIONS'), stores.indexOf('var hotkeyCaptureState')), ctx);
  vm.runInNewContext(moduleText('07-fx/06-hotkeys'), ctx);
  vm.runInNewContext(moduleText('10-shell/01-viewport-resize-shortcuts'), ctx);
  ctx.hotkeySettings = ctx.getHotkeyDefaults();
  ctx.renderHotkeySettings = ctx.ensureHotkeySettingsButton = ctx.ensureHotkeyModal = () => {};
  ctx.globalKey = action => events['mineradio:global-hotkey']({detail:{action}});
  ctx.press = (code, mods) => {
    let stopped = false;
    for (const cb of keys) {
      cb({code, ...mods, preventDefault() {}, stopPropagation() {stopped = true;}, stopImmediatePropagation() {stopped = true;}});
      if (stopped) break;
    }
  };
  return ctx;
}

test('global shortcuts are captured instead of executed and conflicting actions are identified', async () => {
  const k = keyboard(async (_, {bindings}) => ({results: bindings.map(b => ({...b, ok:true}))}));
  let plays = 0;
  k.togglePlay = () => plays++;
  k.bindHotkeySettings();
  await turn();
  k.hotkeyCaptureState = {action:'nextTrack', scope:'local'};
  k.globalKey('togglePlay');
  assert.equal(plays, 0);
  assert.equal(k.hotkeySettings.local.nextTrack, 'Ctrl+Alt+Space');
  assert.match(k.hotkeyStatusMarkup('local', 'nextTrack', 'Ctrl+Alt+Space'), /全局热键已占用/);
  k.globalKey('togglePlay');
  assert.equal(plays, 1);
  k.setHotkeyBinding('togglePlay','local','KeyT');
  k.press('Space');
  k.press('Space', {ctrlKey:true,altKey:true});
  assert.equal(plays, 1);
  k.press('KeyT');
  assert.equal(plays, 2);
});

test('only the latest global registration updates status, including errors', async () => {
  const pending = [];
  const k = keyboard(() => new Promise((resolve,reject) => pending.push({resolve,reject})));
  const a = k.registerGlobalHotkeys(), b = k.registerGlobalHotkeys();
  pending[1].resolve({results:[{action:'togglePlay',ok:false,conflict:{sourceName:'占用'}}]});
  await b;
  pending[0].resolve({results:[{action:'togglePlay',ok:true}]});
  await a;
  assert.match(k.hotkeyStatusMarkup('global','togglePlay','Ctrl+Alt+Space'), /占用/);
  const c = k.registerGlobalHotkeys();
  pending[2].reject('unavailable');
  await c;
  assert.match(k.hotkeyStatusMarkup('global','togglePlay','Ctrl+Alt+Space'), /注册失败/);
});

test('focused Escape leaves the desktop if the system shortcut is unavailable', () => {
  const k = keyboard(async () => ({}));
  k.fx.wallpaperMode = k.desktopWindowState.isDesktopEmbedded = true;
  let calls = 0;
  k.applyWallpaperModeState = () => { calls++; assert.equal(k.fx.wallpaperMode, false); };
  k.press('Escape');
  k.press('Escape', {repeat:true});
  assert.equal(calls, 1);
});
