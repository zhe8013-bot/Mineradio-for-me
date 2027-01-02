'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const source = file => fs.readFileSync(path.join(__dirname, '..', file), 'utf8');

function fixture(...modules) {
  const tasks = new Map();
  let serial = 0;
  const ctx = vm.createContext({
    window: {}, now: 0, tasks,
    performance: { now: () => ctx.now },
    setTimeout(fn, delay) {
      tasks.set(++serial, { fn, delay });
      return serial;
    },
    clearTimeout: id => tasks.delete(id),
    tick() {
      const [id, task] = tasks.entries().next().value;
      tasks.delete(id);
      ctx.now += task.delay;
      return task.fn();
    },
    clampRange: (x, lo, hi) => Math.min(hi, Math.max(lo, x))
  });
  for (const file of modules) {
    vm.runInContext(source('public/js/modules/' + file + '.js'), ctx, { filename: file });
  }
  return ctx;
}

function playlist() {
  const ctx = fixture();
  ctx.document = { getElementById: () => ({ addEventListener() {} }) };
  const state = source('public/js/modules/00-state/01-perf-render-state.js');
  vm.runInContext(state.match(/var PLAYLIST_LAZY_BATCH_SIZE = [^]*?var PLAYLIST_DETAIL_BATCH_SIZE = [^;]+;/)[0], ctx);
  vm.runInContext(source('public/js/modules/06-lyrics/02-playlist-detail.js'), ctx);
  return ctx;
}

test('queue bounds and spacer heights hold at head, middle, tail and forced jumps', () => {
  const ctx = playlist();
  assert.equal(ctx.PLAYLIST_DETAIL_INITIAL_RENDER, 48);
  const step = ctx.QUEUE_VIRTUAL_ROW_STEP;
  assert.equal(ctx.QUEUE_VIRTUAL_OVERSCAN, 8);
  for (const total of [0, 1, 48, 10000]) {
    for (const index of [0, Math.floor(total / 2), Math.max(total - 1, 0)]) {
      for (const forced of [true, false]) {
        const panel = { scrollTop: forced ? 0 : index * step, clientHeight: step * 9.5 };
        const { start, end, top, bottom } = ctx.queuePanelVirtualWindow(null, panel, total, true, forced ? index : null);
        assert.ok(start >= 0 && end <= total && end - start <= 26);
        if (total) assert.ok(start <= index && index < end);
        assert.equal(top, start * step);
        assert.equal(bottom, (total - end) * step);
      }
    }
  }
  let top;
  const panel = {
    querySelectorAll: () => [{ getAttribute: () => 'target', previousElementSibling: { offsetTop: 900 } }],
    querySelector: () => ({ offsetHeight: 60 }), scrollTo: opts => { top = opts.top; }
  };
  ctx.document = { getElementById: () => panel };
  ctx.getComputedStyle = () => ({ top: '100px' });
  ctx.requestAnimationFrame = fn => fn();
  ctx.scrollPlaylistPanelDetailIntoView('target');
  assert.equal(top, 900 - 100 - 60 - 12);
});

test('detail warms once, ignores concurrent requests and discards late pages', async () => {
  const ctx = playlist();
  const state = ctx.playlistPanelDetailState;
  state.key = 'qq:list';
  const calls = [];
  let resolve;
  Object.assign(ctx, {
    normalizePlaylistProvider: x => x, cloneSong: x => x,
    renderPlaylistPanelDetailRows() {}, renderPlaylistPanelDetailState() {}, scrollPlaylistPanelDetailIntoView() {},
    fetchPlaylistTracksPage(provider, id, { limit, offset }) {
      calls.push([provider, id, limit, offset]);
      return new Promise(done => { resolve = done; });
    }
  });
  const load = ctx.loadMorePlaylistPanelDetailTracks;
  let warm;
  ctx.loadMorePlaylistPanelDetailTracks = reason => {
    const pending = load(reason);
    if (reason === 'warm') warm = pending;
    return pending;
  };
  const first = ctx.loadMorePlaylistPanelDetailTracks('initial');
  resolve({ tracks: [{ id: 1 }], nextOffset: 2, hasMore: true, total: 10000 });
  assert.equal(await first, true);
  assert.equal(ctx.tasks.size, 1);
  ctx.tick();
  const concurrent = ctx.loadMorePlaylistPanelDetailTracks('scroll');
  assert.deepEqual(calls, [['qq', 'list', 48, 0], ['qq', 'list', 48, 2]]);
  assert.equal(await concurrent, false);
  resolve({ tracks: [{ id: 1 }, { id: 3 }], nextOffset: 4, hasMore: true });
  assert.equal(await warm, true);
  assert.equal(state.tracks.length, 2);
  assert.equal(state.total, 10000);
  assert.equal(ctx.tasks.size, 0);
  const late = ctx.loadMorePlaylistPanelDetailTracks('scroll');
  state.token++;
  resolve({ tracks: [{ id: 5 }], hasMore: false });
  assert.equal(await late, false);
  assert.equal(state.tracks.length, 2);
  assert.equal(state.nextOffset, 4);
});

test('single repeat reuses media, retries only a current failure and invalidates old timers', async () => {
  const ctx = fixture('05-playback/13-playback-start-audio');
  let plays = 0;
  const retries = [];
  const media = { currentTime: 50, play() { plays++; return Promise.resolve(); } };
  Object.assign(ctx, { audio: media, trackSwitchToken: 1, currentIdx: 0, playMode: 'single',
    playQueueAt: (index, opts) => retries.push([index, opts.autoRepeat]) });
  assert.equal(ctx.syncActiveAudioRepeatMode(media), true);
  assert.equal(media.loop, true);
  const repeat = () => ctx.restartSingleRepeatMedia(media, 1, 0, 'ended');
  for (let i = 0; i < 5; i++) {
    assert.equal(repeat(), true);
    ctx.tick();
    await Promise.resolve();
    assert.equal(media.currentTime, 0);
  }
  assert.equal(plays, 5);
  assert.equal(retries.length, 0);
  repeat();
  ctx.trackSwitchToken++;
  ctx.tick();
  assert.equal(plays, 5);
  assert.equal(repeat(), false);
  ctx.trackSwitchToken = 1;
  media.play = () => Promise.reject(new Error('fixture'));
  repeat();
  ctx.tick();
  await Promise.resolve();
  assert.deepEqual(retries, [[0, true]]);
  repeat();
  ctx.tick();
  ctx.audio = {};
  await Promise.resolve();
  assert.equal(retries.length, 1);
  ctx.playMode = 'loop';
  assert.equal(ctx.syncActiveAudioRepeatMode(media), false);
  assert.equal(media.loop, false);
});

test('ready DWM surface survives minimize, late notifications stop on hide and cleanup runs once', async () => {
  const ctx = fixture();
  const main = source('desktop/main.js');
  for (const name of ['suspendWallpaperEngineForHiddenHost', 'resumeWallpaperEngineForVisibleHost']) {
    vm.runInContext(main.match(new RegExp('function ' + name + '\\([^]*?\\n}'))[0], ctx);
  }
  const stops = [], phases = [];
  let visible = true;
  const win = { isDestroyed: () => false, isVisible: () => visible, isMinimized: () => !visible,
    webContents: { send: (_, data) => phases.push(data.phase) } };
  const status = { active: true, captureMode: 'dwm-thumbnail', dwmSurfaceReady: true, sessionId: 'test' };
  Object.assign(ctx, {
    wallpaperEngineRuntime: { getStatus: () => status }, fullDesktopModeRuntime: { getStatus: () => ({}) },
    appQuitting: false, wallpaperEngineHostVisibilitySuspended: false, wallpaperEngineHostVisibilityOperation: 0,
    finishWallpaperEngineVisibleHostResume() {}, cancelWallpaperEngineHostBoundsRestart() {},
    setMainWindowBackgroundThrottling() {}, async syncWallpaperEngineDesktopIconLayering() {},
    async stopWallpaperEngineRuntimeForRenderer(reason) { stops.push(reason); }
  });
  visible = false;
  assert.equal((await ctx.suspendWallpaperEngineForHiddenHost(win, 'minimize')).preserved, true);
  visible = true;
  ctx.resumeWallpaperEngineForVisibleHost(win, 'restore');
  ctx.resumeWallpaperEngineForVisibleHost(win, 'restore');
  assert.deepEqual(stops, []);
  ctx.tick();
  assert.deepEqual(phases, ['resident']);
  visible = false;
  await ctx.suspendWallpaperEngineForHiddenHost(win, 'hide');
  await ctx.suspendWallpaperEngineForHiddenHost(win, 'tray');
  ctx.tick();
  ctx.tick();
  assert.deepEqual(stops, ['host-hide']);
  assert.deepEqual(phases, ['resident', 'prepare']);
  assert.equal(ctx.tasks.size, 0);
});

function lyrics() {
  const ctx = fixture('02-visual/03-lyrics-star-river', '02-visual/10-lyrics-mask-textures',
    '02-visual/12-lyrics-row-layers');
  ctx.fx = { lyricTextureClarity: 2 };
  ctx.runtimeHardwareProfile = { lowSpec: true };
  return ctx;
}

test('lyric sampling honors the renderer and profile, including WebGL1 non-POT', () => {
  const ctx = lyrics();
  ctx.THREE = { LinearFilter: 1, LinearMipmapLinearFilter: 2 };
  for (const [profile, cap, rows, mib] of [[{ lowSpec: true }, 4, 4, 32], [{ balancedSpec: true }, 8, 6, 48], [{}, 16, 8, 64]]) {
    ctx.runtimeHardwareProfile = profile;
    assert.equal(ctx.lyricQualityMaxResidentRows(), rows);
    assert.equal(ctx.lyricQualityPoolBudgetBytes(2), mib * 1024 ** 2);
    for (const [webgl2, width, mip, max] of [[false, 255, false, 32], [false, 256, true, 2], [true, 255, true, 32]]) {
      ctx.renderer = { capabilities: { isWebGL2: webgl2, getMaxAnisotropy: () => max } };
      const t = ctx.configureLyricTextureSampling({ image: { width, height: 128 } });
      assert.equal(t.generateMipmaps, mip);
      assert.equal(t.minFilter, mip ? 2 : 1);
      assert.equal(t.anisotropy, Math.min(cap, max));
    }
  }
});

test('lyric pool evicts cold rows, blocks a second pending upload and releases stale jobs', () => {
  const ctx = lyrics();
  const state = ctx.lyricQualityState;
  const freed = [];
  const texture = id => ({ userData: { __mineradioLyricOwned: true }, dispose: () => freed.push(id) });
  for (const id of [3, 1, 2, 4]) {
    state.residents.push({ qualityTexture: texture(id), qualityBytes: 1024, qualityLastUsedAt: id,
      qualityWanted: id === 1, qualityFallbackUntil: 0 });
  }
  assert.equal(ctx.lyricQualityEnsureCapacity(33 * 1024 ** 2, {}, 2), false);
  assert.equal(ctx.lyricQualityEnsureCapacity(1024, {}, 2), true);
  assert.deepEqual(freed, [2]);
  const row = state.residents[0];
  row.qualityPendingTexture = texture(5);
  assert.equal(ctx.lyricQualityEnsureCapacity(1024, {}, 2), false);
  state.queue.push({ row });
  state.timer = ctx.setTimeout(() => assert.fail('stale task'), 8);
  state.idle = 55;
  let cancelled;
  ctx.cancelIdleCallback = id => { cancelled = id; };
  ctx.invalidateLyricQualityTextures('clear-stage-lyrics');
  assert.equal(cancelled, 55);
  assert.equal(ctx.tasks.size + state.queue.length + state.residents.length + state.bytes, 0);
  assert.deepEqual(freed.sort(), [1, 2, 3, 4, 5]);
});

test('lyric disposal is deferred, deduplicated and bounded by time and object count', () => {
  for (const [cost, chunk] of [[0, 12], [2, 3]]) {
    const ctx = lyrics();
    let textures = 0, materials = 0;
    const texture = { userData: { __mineradioLyricOwned: true }, dispose() { textures++; } };
    const mesh = { traverse(visit) {
      for (let i = 0; i < 25; i++) visit({ material: {
        map: texture, uniforms: { uMap: { value: texture } },
        dispose() { materials++; ctx.now += cost; }
      } });
    } };
    ctx.disposeLyricMesh(mesh);
    ctx.disposeLyricMesh(mesh);
    assert.equal(materials, 0);
    assert.equal(ctx.tasks.size, 1);
    ctx.tick();
    assert.equal(materials, chunk);
    for (let i = 0; ctx.tasks.size && i < 25; i++) ctx.tick();
    assert.equal(materials, 25);
    assert.equal(textures, 1);
    assert.equal(ctx.tasks.size + ctx.lyricDisposeQueue.length, 0);
  }
});

test('cover backdrop off bypasses adaptation and clears the previous shader strength', () => {
  const ctx = fixture('07-fx/04-preset-grid-uniforms');
  let reads = 0;
  ctx.fx = { get lyricBackgroundAdapt() { reads++; return 0.7; } };
  ctx.uniforms = Object.fromEntries('Preset Intensity Depth PointScale Speed Twist ColorBoost Scatter CoverRes BgFade BloomStrength BackdropAdapt EdgeEnabled'.split(' ').map(k => ['u' + k, {}]));
  ctx.normalizeCoverResolution = x => x;
  ctx.syncSkullParticleColors = () => {};
  ctx.bloomParticles = null;
  ctx.syncFxUniforms();
  assert.equal(ctx.uniforms.uBackdropAdapt.value, 0.7);
  ctx.fx.coverBackdropAdapt = false;
  ctx.syncFxUniforms();
  assert.equal(ctx.uniforms.uBackdropAdapt.value, 0);
  assert.equal(reads, 1);
});

test('lyric frames upload text first and skip disabled work without losing the translation', () => {
  const ctx = lyrics();
  let projections = 0, adaptations = 0;
  Object.assign(ctx, {
    normalizeLyricTranslationMode: () => 'dual', normalizeLyricDisplayMode: () => 'multi',
    lyricTranslationOpacityValue: () => 1, lyricPrimaryVirtualIndex: i => i,
    lyricDisplayOffsetsForMode: () => [-1, 0, 1], lyricLineAllowedForDisplayMode: (i, n) => Math.abs(i - n) <= 1,
    lyricTranslationAnchoredY: () => 0.5, lyricTranslationVisualGapValue: () => 0.5,
    lyricBackgroundAdaptStrengthValue() { adaptations++; return 0.8; },
    lyricReadabilityColorForBrightBackdrop: () => null,
    lyricRowLiveViewportScale() { projections++; return 1; }
  });
  function mesh() {
    return { position: { x: 0, y: 0, z: 0 }, scale: { x: 1, setScalar(n) { this.x = n; } } };
  }
  function row(i, translated = false) {
    return { isPrimary: !translated, isTranslation: translated, parentIndex: i, lineIndex: i,
      virtualIndex: i + (translated ? 0.5 : 0), targetAlpha: 1, mesh: mesh(), mat: { opacity: 0 },
      readability: mesh(), readabilityMat: { opacity: 0 } };
  }
  const rows = [row(0), row(0, true), row(1), row(2)];
  const data = { rowLayers: rows, usesTrack: true };
  function frame() {
    ctx.now += 50;
    ctx.resetLyricRenderUploadFrameBudget(true);
    ctx.updateLyricRowLayers(data, { opacity: 1, targetLineIndex: 0 });
    assert.ok(ctx.lyricRenderUploadFrameBudget.consumed <= 1);
  }
  for (let i = 0; i < 3; i++) {
    frame();
    assert.equal(rows.filter(r => r.renderLineUploaded).length, i + 1);
    assert.ok(!rows.some(r => r.renderReadabilityUploaded));
    if (i < 2) assert.ok(rows.every(r => r.mat.opacity === 0));
  }
  assert.equal(data.renderInitialTextReady, true);
  for (let i = 0; i < 6; i++) frame();
  assert.equal(rows[3].renderLineUploaded, true);
  assert.equal(rows[3].mat.opacity, 0);
  assert.ok(rows[0].renderReadabilityUploaded);
  assert.ok(projections > 0 && adaptations > 0);
  assert.ok(ctx.lyricQualityState.frameCandidates.some(c => c.row === rows[2]));
  let freed = 0;
  rows[2].qualityTexture = { userData: { __mineradioLyricOwned: true }, dispose() { freed++; } };
  ctx.fx.lyricContextHighQuality = false;
  frame();
  assert.equal(freed, 1);
  assert.deepEqual(Array.from(ctx.lyricQualityState.frameCandidates, c => rows.indexOf(c.row)), [0, 1]);
  ctx.fx.lyricLiveViewportFit = false;
  projections = 0;
  frame();
  assert.equal(projections, 0);
  ctx.fx.lyricBackdropAdapt = false;
  adaptations = 0;
  frame();
  assert.equal(adaptations, 0);
  for (const row of rows.slice(0, 2)) assert.ok(row.mesh.visible && row.mat.opacity > 0);
});

test('cancelled lyric work releases unfinished rows and ignores a queued frame after track switch', () => {
  const ctx = fixture('02-visual/14-stage-lyrics-rendering');
  const mesh = { userData: { lyric: { trackPersistent: true, trackKey: 'first' } } };
  const job = { token: 0, mesh, trackKey: 'first', state: {}, maxChunkMs: 0 };
  ctx.stageLyricResidentBuild.job = job;
  let frame, cancelled, released = 0, builds = 0;
  Object.assign(ctx, {
    stageLyrics: { current: mesh }, document: { visibilityState: 'visible' },
    requestAnimationFrame(fn) { frame = fn; return 13; },
    cancelAnimationFrame(id) { cancelled = id; },
    stageLyricShouldYieldToPendingInput: () => false, stageLyricNowMs: () => ctx.now,
    stepLyricRowLayerGroupBuild() { builds++; return false; },
    cancelLyricRowLayerGroupBuild(state) { assert.equal(state, job.state); released++; }
  });
  ctx.scheduleStageLyricResidentBuildWork(job, 8);
  ctx.tick();
  frame();
  assert.equal(builds, 1);
  ctx.cancelStageLyricResidentBuild();
  assert.equal(cancelled, 13);
  frame();
  ctx.cancelStageLyricResidentBuild();
  assert.equal(released, 1);
  assert.equal(builds, 1);
  assert.equal(ctx.tasks.size, 0);
  assert.equal(ctx.stageLyricResidentBuild.job, null);
});
