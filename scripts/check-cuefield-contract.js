// Run from check-rust-parity.py against its isolated Rust server. No audio or accounts.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

const port = Number(process.argv[2]);
assert(Number.isInteger(port) && port > 0 && port <= 65535);
async function post(route, body) {
  const res = await fetch('http://127.0.0.1:' + port + route, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body), signal: AbortSignal.timeout(5000),
  });
  assert.equal(res.status, 200);
  return res.json();
}

function beatMap(duration) {
  return {
    duration, gridStep: 0.5,
    cameraBeats: Array.from({ length: duration * 2 }, (_, i) => ({
      time: i / 2, confidence: 0.9, combo: i % 4 === 0 ? 'downbeat' : 'push',
    })),
  };
}

async function check(cached) {
  const [a, b] = ['a', 'b'].map(id => ({ key: 'test:' + cached + id }));
  const requests = [];
  const ui = vm.createContext({
    window: {}, document: { getElementById: () => null },
    localStorage: { getItem: () => '1' }, originalLyricsState: { lines: [] }, lyricsLines: [],
    targetVolume: 0.8, LOCAL_BEAT_COMBOS: ['', 'downbeat', 'push', 'drop', 'rebound', 'accent'],
    beatMapCache: { [a.key]: beatMap(180), [b.key]: beatMap(160) },
    beatMapSongKey: song => song.key, songProviderKey: () => 'test',
    fetchBeatPrefetchAudioUrl: () => 'synthetic-audio',
    apiJson: (route, options) => {
      assert.equal(route, '/api/cuefield/transition');
      const body = JSON.parse(options.body);
      requests.push(body);
      return post(route, body);
    },
  });
  ui.window = ui;
  for (const file of ['03-beat/03-local-beat-cache-modal', '05-playback/16-cuefield-automix-core',
    '05-playback/17-cuefield-timeline-executor', '05-playback/18-cuefield-automix-integration']) {
    const source = fs.readFileSync(path.join(__dirname, '../public/js/modules', file + '.js'), 'utf8');
    vm.runInContext(source, ui, { filename: file });
  }
  for (const { key } of [a, b].slice(0, cached)) {
    const result = await post('/api/beatmap/cache', { key, map: ui.packLocalBeatMap(ui.beatMapCache[key]) });
    assert.equal(result.ok, true);
  }
  const ctx = { token: 1, currentIndex: 0, nextIndex: 1, currentSong: a, nextSong: b };
  const result = await ui.cuefieldAutoMix.prepare(ctx);
  assert.equal(result.status, 'ready', 'Rust plan must be executable with ' + cached + ' cached maps');
  assert.equal(requests.length, cached === 2 ? 1 : 2);
  assert(!requests[0].fromMap && !requests[0].toMap);
  if (cached < 2) {
    assert.equal(!!requests[1].fromMap, cached === 0);
    assert.equal(requests[1].toMap.duration, 160);
  }
  const pending = result.pending;
  assert.equal(pending.executionMode, 'beat-matched-blend');
  assert(pending.triggerAt >= 180 * 0.58 && pending.handoffAt <= 180);
  const trigger = currentTime => ui.cuefieldAutoMix.shouldTrigger({ ...ctx, nextKey: b.key, currentTime });
  assert(!trigger(pending.triggerAt - 0.01));
  assert(trigger(pending.mixStart));
  const execution = ui.cuefieldTimelineExecution(pending);
  const span = Math.round((pending.handoffAt - pending.mixStart) * 1000);
  assert.equal(span, 4000);
  assert.equal(execution.handoffDelayMs, span);
  assert.equal(execution.bStart, pending.entryTime);
  const steps = Array.from(execution.actions, step => [step.deck, step.op, step.delayMs, step.durationMs, step.target]);
  assert.deepEqual(steps, [
    ['B', 'play', 0, 0, undefined], ['B', 'volume', 0, span, 0.8],
    ['A', 'volume', 0, span, 0], ['B', 'handoff', span, 0, undefined],
  ]);
  // Change the master volume after preload, mute during the blend and resume.
  let frames = [];
  const audio = { volume: 0.24 };
  const incoming = { paused: true, volume: 0, play() { this.paused = false; } };
  Object.assign(ui, {
    audio, playQueue: [a, b], currentIdx: 0, trackSwitchToken: 1, targetVolume: 0.24,
    performance: { now: () => 0 }, requestAnimationFrame: fn => frames.push(fn),
    currentAudioOutputGain: () => audio.volume, writeAudioOutputGain: gain => { audio.volume = gain; },
  });
  const context = { outgoingMedia: audio, generation: ui.cuefieldTransitionGeneration };
  for (const action of execution.actions.filter(step => !step.delayMs)) {
    assert(await ui.cuefieldApplyTimelineAction(action, pending, incoming, context));
  }
  assert(!incoming.paused);
  const tick = ms => frames.splice(0).forEach(fn => fn(ms));
  tick(span / 2);
  assert(Math.abs(incoming.volume - 0.24 * Math.SQRT1_2) < 0.0001);
  assert(Math.abs(incoming.volume - audio.volume) < 0.0001);
  ui.targetVolume = 0;
  tick(span * 0.75);
  assert.equal(incoming.volume + audio.volume, 0);
  ui.targetVolume = 0.18;
  tick(span);
  assert.equal(incoming.volume, 0.18);
  assert(audio.volume < 0.0001);
  assert.equal(frames.length, 0);
}

(async () => {
  for (const count of [2, 1, 0]) await check(count);
  console.log('Cuefield Rust → player preparation, trigger and timeline OK (disk, mixed, memory)');
})().catch(error => { console.error(error); process.exitCode = 1; });
