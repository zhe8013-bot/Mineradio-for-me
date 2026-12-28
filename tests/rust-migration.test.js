'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const test = require('node:test');
const src = file => fs.readFileSync(path.resolve(__dirname,'..',file),'utf8');

function fixture(initial, port = 38761) {
  const records = new Map(Object.entries(initial));
  const calls = [];
  const window = { __TAURI_INTERNALS__: { invoke: async cmd => { calls.push(cmd); } } };
  window.top = window;
  const seed = vm.runInNewContext(src('src-tauri/src/legacy-settings.js'), {
    window, location: { origin: 'http://127.0.0.1:' + port },
    localStorage: {
      getItem: key => records.get(key) ?? null,
      setItem: (key,value) => records.set(key,value),
    }
  });
  return {seed, records, calls};
}

test('preference import preserves new values, merges history once and does not restore deletions', () => {
  const prefs = 'mineradio-playback-quality-v1';
  const stats = 'mineradio-listen-stats-v1';
  const rollup = 'mineradio-listen-rollup-v2';
  const pending = 'mineradio-last-playback-v1';
  const {seed,records,calls} = fixture({
    [prefs]:'new',
    [stats]:JSON.stringify({history:[{key:'now',playedAt:15}],songs:{now:{plays:1}}}),
    [rollup]:JSON.stringify({daily:{'2026-01-02':{listenMs:1}},totalListenMs:1,sessions:1}),
  });
  const old = {
    [prefs]:'old', [pending]:'saved',
    [stats]:JSON.stringify({history:[{key:'before',playedAt:10},{key:'now',playedAt:5}],songs:{before:{plays:2}}}),
    [rollup]:JSON.stringify({daily:{'2026-01-01':{listenMs:1000,sessions:2}}}),
  };
  seed(old);
  assert.equal(records.get(prefs),'new');
  assert.deepEqual(JSON.parse(records.get(stats)).history.map(i=>i.playedAt),[15,10]);
  assert.equal(JSON.parse(records.get(stats)).songs.before.plays,2);
  assert.equal(records.get(pending),'saved');
  records.delete(pending);
  seed(old);
  assert.equal(records.has(pending),false);
  assert.equal(JSON.parse(records.get(rollup)).totalListenMs,1001);
  assert.equal(calls[0],'legacy_import_complete');
});

test('only the main local application origin can seed storage', () => {
  const {seed,records,calls}=fixture({},3000);
  seed({'apex-player-volume':'0.5'});
  assert.equal(records.size,0);
  assert.equal(calls.length,0);
});

test('app preferences include replay, playlists, media selection and layout, excluding login material',()=>{
  const keys = new Set(src('src-tauri/src/legacy-settings.txt').trim().split(/\r?\n/));
  for(const key of ['last-playback-v1','playlist-reorder-v1','listen-rollup-v2','wallpaper-engine-selection-v1','lyric-layout-v1','hotkey-settings-v1']){
    assert.ok(keys.has('mineradio-'+key));
  }
  for(const key of keys)assert.doesNotMatch(key,/password|cookie|login|token|evidence/);
});

test('legacy project hashes reconnect selection and favorites when the library is scanned',()=>{
  const js=src('public/js/modules/07-fx/03-wallpaper-engine-library.js');
  const block=js.slice(js.indexOf('function consumeWallpaperEngineSnapshot('),js.indexOf('  wallpaperEngineLibrarySnapshot = snapshot || null;'));
  const from='a'.repeat(24),to='b'.repeat(24);
  const selection={id:from};
  const favorites=new Set([from]),hidden=new Set();
  const apply=vm.runInNewContext('('+block+'})',{
    wallpaperEngineSelection:selection, favoriteWallpaperEngineIds:favorites, hiddenWallpaperEngineIds:hidden,
    saveWallpaperEngineSelection(){},saveWallpaperEngineIdSet(){}, WALLPAPER_ENGINE_FAVORITE_STORE_KEY:'test'
  });
  apply({projects:[{legacyId:from,id:to}]});
  assert.equal(selection.id,to);
  assert.deepEqual([...favorites],[to]);
});
