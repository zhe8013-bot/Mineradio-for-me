'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

function source(name) {
  return fs.readFileSync(path.join(__dirname, '..', name), 'utf8');
}
function bridge(invoke) {
  const window = { __TAURI_INTERNALS__: { invoke }, addEventListener() {} };
  window.top = window;
  vm.runInNewContext(source('src-tauri/src/bridge.js'), { window, BroadcastChannel: class {}, console });
  return window.desktopWindow;
}

test('queued settings writes finish in order before cache restart', async () => {
  const calls = [];
  let resume;
  const api = bridge(async (cmd, args) => {
    calls.push(args.payload?.version || cmd);
    if (calls.length === 1) await new Promise(resolve => { resume = resolve; });
    return { ok: true };
  });
  assert.equal(api.saveCurrentFxAutosaveSync({version:1}).pending, true);
  const second = api.saveCurrentFxAutosave({version:2});
  const restart = api.restartApp();
  assert.deepEqual(calls, [1]);
  resume();
  await Promise.all([second, restart]);
  assert.deepEqual(calls, [1, 2, 'restart_trial']);
});

test('tray preferences, explicit trim reason and failure to open an update page reach the caller', async () => {
  const api = bridge(async (cmd, args) => {
    if (cmd === 'desktop_window_get_close_behavior') return 'tray';
    if (cmd === 'desktop_window_set_close_behavior') return args.behavior;
    if (cmd === 'memory_trim_app') return args.reason;
    if (cmd === 'open_update_page') throw 'unavailable';
    assert.fail(cmd);
  });
  assert.equal((await api.getCloseBehavior()).behavior, 'tray');
  assert.equal((await api.setCloseBehavior('exit')).behavior, 'exit');
  assert.equal(await api.trimAppMemory({reason:'manual-force'}), 'manual-force');
  assert.equal(await api.trimAppMemory(), 'renderer');
  await assert.rejects(api.openUpdatePage(''), /unavailable/);
});

test('a slow usage scan cannot replace a confirmed cache switch', async () => {
  const nodes = {};
  let finish;
  const api = {
    getCacheSettings: () => new Promise(resolve => { finish = resolve; }),
    chooseCacheDirectory: async () => ({ ok:true, rootPath:'new' }),
    setCacheSettings: async ({rootPath}) => ({ ok:true, settings:{
      trial:true, restartRequired:true, rootPath, activeChromiumPath:'old/browser',
      lyricsPath:'new/lyrics', activeWallpaperEnginePath:'new/scenes', beatmapsOverridden:true
    } })
  };
  const c = vm.createContext({
    window:{desktopWindow:api}, document:{getElementById:id=>nodes[id] ||= {}}, setTimeout() {}
  });
  vm.runInContext(source('public/js/modules/07-fx/08-cache-storage-settings.js'), c);
  const slow = c.refreshMineradioCacheSettings();
  await c.chooseMineradioCacheRoot();
  finish({ok:true,settings:{rootPath:'old'}});
  await slow;
  assert.equal(nodes['cache-storage-root'].textContent,'new');
  assert.equal(nodes['cache-storage-chromium-path'].textContent,'old/browser');
  assert.equal(nodes['cache-storage-wallpaper-path'].textContent,'new/scenes');
  assert.equal(nodes['cache-storage-restart'].hidden,false);
  assert.match(nodes['cache-storage-note'].textContent,/环境变量/);
  api.chooseCacheDirectory = async () => ({ok:false,canceled:true});
  await c.chooseMineradioCacheRoot();
  assert.equal(nodes['cache-storage-root'].textContent,'new');
});

test('keep, background trigger and system capability gate independent trim preferences', async () => {
  const fx = {memoryAutoSystemTrim:true,memoryAutoTrimApp:true,memorySystemMask:4,
    memorySystemThresholdPercent:80,memorySystemIntervalMin:15};
  let keep = true;
  const messages = [];
  const c = vm.createContext({
    fx, window:{desktopWindow:{configureMemoryReduct(){}},addEventListener(){}},
    document:{readyState:'loading'}, showToast:message=>messages.push(message),
    clampRange:(n,min,max)=>Math.min(max,Math.max(min,n)), isLiveBackgroundKeepMode:()=>keep
  });
  vm.runInContext(source('public/js/modules/00-state/11-system-memory-controls.js'), c);
  assert.equal(c.memoryAutoConfigPayload(true).enabled,false);
  assert.equal(c.memoryAutoConfigPayload(true).runNow,false);
  keep = false;
  assert.equal(c.memoryAutoConfigPayload(true).enabled,true);
  fx.memoryAutoTrimOnBackground = false;
  assert.equal(c.memoryAutoConfigPayload(true).enabled,false);
  assert.equal(fx.memoryAutoSystemTrim,true);
  c.toggleMemoryMaskPart('modifiedList');
  assert.equal(fx.memorySystemMask,4);
  assert.match(messages[0],/至少/);
  c.rememberMemoryStatusPayload({systemPurgeAvailable:true,systemPurgeEnabled:false});
  assert.equal(c.memoryAutomaticAvailable(),false);
});

test('manual system release waits for minimize and surfaces a native foreground skip', async () => {
  const actions = [];
  const chip = {};
  const api = {
    __tauriBridge:true,
    async minimize() { actions.push('minimize'); },
    async purgeSystemMemory(request) {
      actions.push(request.mask,request.autoElevate);
      return {result:{skipped:true,reason:'foreground-visible'}};
    }
  };
  const c = vm.createContext({
    window:{desktopWindow:api,addEventListener(){}},
    fx:{memorySystemMask:8,memorySystemIntervalMin:15,memorySystemThresholdPercent:75},
    document:{readyState:'loading',getElementById:()=>chip},showToast(){},
    clampRange:(n,min,max)=>Math.min(max,Math.max(min,n))
  });
  vm.runInContext(source('public/js/modules/00-state/11-system-memory-controls.js'),c);
  await c.runSystemMemoryPurge(false);
  assert.deepEqual(actions,['minimize',8,false]);
  assert.match(chip.textContent,/前台可见/);
  api.minimize = async () => { throw Error('minimize failed'); };
  await c.runSystemMemoryPurge(true);
  assert.equal(actions.length,3);
  assert.match(chip.textContent,/minimize failed/);
});

test('hidden renderer never waits on suspended rAF, never queues both clocks, and returns to vsync', () => {
  const main = source('public/js/modules/11-main-loop.js');
  const timers = new Map(), raf = new Map();
  let next = 0, mode = 'auto', frames = 0, overlay = 0;
  const c = vm.createContext({
    window:{addEventListener(){}}, document:{hidden:false,addEventListener(){}},
    fx:{}, desktopRuntimeState:{visible:true},
    isDeepBackgroundMode:()=>mode!=='keep' && !c.desktopRuntimeState.visible,
    isLiveBackgroundKeepMode:()=>mode==='keep',isBackgroundReleaseMode:()=>mode==='release',
    requestAnimationFrame:fn=>{raf.set(++next,fn);return next;}, cancelAnimationFrame:id=>raf.delete(id),
    setTimeout:(fn,ms)=>{timers.set(++next,{fn,ms});return next;},clearTimeout:id=>timers.delete(id),
    capMainLoopFpsToDisplay:()=>60,performance:{now:()=>1000},prevTime:900,
    syncDesktopOverlayState:()=>overlay++,sampleRenderPerf(){},shouldSkipAdaptiveRenderFrame:()=>++frames
  });
  vm.runInContext(main.slice(main.indexOf('var mainLoopBackgroundTimer'),main.indexOf('function mainLoopInteractionActive')) +
    main.slice(main.indexOf('function animate()'), main.indexOf('\n}',main.indexOf('function animate()'))+2),c);
  const tick = expected => {
    assert.equal(raf.size,0);
    assert.equal(timers.size,1);
    const [id,{fn,ms}] = timers.entries().next().value;
    assert.equal(ms,expected);
    timers.delete(id);
    fn();
  };
  c.scheduleNextMainLoopFrame();
  assert.equal(raf.size,1);
  c.desktopRuntimeState.visible=false;
  c.wakeMainLoopFromBackground();
  tick(1000);
  mode='release';
  c.wakeMainLoopFromBackground();
  tick(1500);
  c.fx.desktopLyrics=true;
  c.wakeMainLoopFromBackground();
  tick(250);
  assert.equal(overlay,1);
  assert.equal(frames,0);
  mode='keep';
  c.wakeMainLoopFromBackground();
  tick(1000/60);
  tick(1000/60);
  assert.equal(frames,2);
  c.desktopRuntimeState.visible=true;
  c.wakeMainLoopFromBackground();
  c.wakeMainLoopFromBackground();
  assert.equal(timers.size,0);
  assert.equal(raf.size,1);
});
