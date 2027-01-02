'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { isDeepStrictEqual } = require('node:util');
const { providers, playlist, pages, http } = require('./fixtures/offline-contracts.json');
const required = require('./fixtures/required-offline-cases.json');

test('offline cases preserve required inputs without duplicates', () => {
  function check(group, keys) {
    assert.ok(required[group].length, group);
    const index = key => keys.findIndex(actual => isDeepStrictEqual(actual, key));
    keys.forEach((key, i) => assert.equal(index(key), i, 'duplicate ' + group));
    for (const key of required[group]) {
      assert.ok(index(key) >= 0, 'missing ' + group + ' ' + JSON.stringify(key));
    }
  }
  check('providers', providers.map(row => row.input));
  check('pages', pages.map(({ query }) => [query.offset, query.limit]));
  check('http', http.map(row => [row.case, row.input ?? {}]));
});

function load(file, name, context = {}) {
  const source = fs.readFileSync(path.join(__dirname, '..', file), 'utf8');
  const fn = source.match(new RegExp('(?:async )?function ' + name + '\\([^]*?\\n}'));
  assert.ok(fn, name);
  return vm.runInNewContext('(' + fn[0] + ')', context);
}

test('report and playback keep their distinct provider fallbacks', () => {
  const dir = 'public/js/modules/05-playback/';
  const normalizePlaybackProvider = load(dir + '00-api-quality-output.js', 'normalizePlaybackProvider');
  const report = load(dir + '02-listen-stats.js', 'listenReportProvider', { normalizePlaybackProvider });
  for (const row of providers) {
    assert.equal(normalizePlaybackProvider(row.input), row.playback, row.input);
    assert.equal(report({ provider: row.input }), row.report, row.input);
  }
});

test('Node pages consume requested IDs even if details are missing', async () => {
  const fetchPage = load('server.js', 'fetchNeteasePlaylistTracksPage', {
    NETEASE_TRACK_STREAM_PAGE_SIZE: 200, userCookie: '',
    fetchNeteasePlaylistTrackIndex: async () => playlist,
    song_detail: async ({ ids }) => ({
      songs: playlist.tracks.filter(t => ids.split(',').includes(String(t.id))).reverse()
    })
  });
  for (const { query, node } of pages) {
    const { rawTracks, playlistMeta, ...page } = await fetchPage('fixture', query.limit, query.offset);
    assert.equal(playlistMeta.trackCount, node.total);
    assert.deepEqual({ ids: Array.from(rawTracks, t => t.id), ...page }, node);
  }
});

test('Node coalesces playlist indexes, evicts the least recently used and expires after ten minutes', async () => {
  const source = fs.readFileSync(path.join(__dirname, '../server.js'), 'utf8');
  const calls = [];
  let now = 0;
  const ctx = vm.createContext({
    Date: { now: () => now }, userCookie: '',
    async playlist_detail({ id }) {
      calls.push(id);
      return { body: { playlist: { trackIds: playlist.trackIds.map(id => ({ id })) } } };
    }
  });
  vm.runInContext(source.match(/const NETEASE_PLAYLIST_TRACK_INDEX_TTL_MS[^]*?const neteasePlaylistTrackIndexInflight = new Map\(\);/)[0], ctx);
  for (const name of ['mapNeteasePlaylistMeta', 'pruneNeteasePlaylistTrackIndexCache', 'fetchNeteasePlaylistTrackIndex']) {
    ctx[name] = load('server.js', name, ctx);
  }
  const get = ctx.fetchNeteasePlaylistTrackIndex;
  const [left, right] = await Promise.all([get('1'), get('1')]);
  assert.equal(left, right);
  assert.deepEqual(Array.from(left.trackIds), playlist.trackIds);
  assert.deepEqual(calls, ['1']);
  for (let id = 2; id <= 8; id++) await get(String(id));
  await get('1');
  await get('9');
  assert.equal(await get('1'), left);
  await get('2');
  assert.deepEqual(calls.slice(8), ['9', '2']);
  now = 600000;
  assert.equal(await get('1'), left);
  now++;
  assert.notEqual(await get('1'), left);
});
