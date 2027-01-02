'use strict';
// Names only. Never read profile contents or print paths containing user data.
const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const files = [
  '.cookie', '.qq-cookie', '.kugou-cookie', '.kugou-vip-evidence.json', '.qishui-cookie',
  '.qishui-token', '.qishui-oauth.json', '.qishui-qr-identity.json', '.qishui-qr-login.json',
  '.spotify-credentials.json', 'spotify-credentials.json', '.spotify-token.json', 'spotify-token.json',
  'listen-sync-journal.json', 'login-easter-egg.json', 'login-easter-egg-state.json',
  'current-fx-autosave.json', 'cache-settings.json', 'desktop-behavior.json', 'cuefield-feedback.jsonl',
  'startup-state.json', 'built-in-playlists.json', 'local-music-library.json',
  'wallpaper-engine-library.json', 'wallpaper-folders.json', 'wallpaper-runtime.json', 'electron-import-v1.json',
  'electron-import-native-v1.json', 'before-import-built-in-playlists.json', 'Local State', '.env', '.env.local'
];
const dirs = ['Partitions', 'Network', 'updates', 'backups', 'lyric-cache', 'beatmaps',
  'WebView2/EBWebView', 'chromium/Mineradio', 'chromium/Mineradio_Beat'];
const blocked = new Set([...files, ...dirs].map(s => s.toLowerCase()));

function checkPath(relative) {
  let parent = '';
  for (const part of relative.split(/[\\/]/)) {
    const name = part.toLowerCase().replace(/[. ]+$/, '');
    if (blocked.has(parent + '/' + name)) throw new Error('Private state detected (browser profile)');
    if (blocked.has(name) || /^before-import-.*\.json$|^\.env\./.test(name)) {
      throw new Error('Private state detected (' + (blocked.has(name) ? name : 'profile backup or environment') + ')');
    }
    parent = name;
  }
}

function checkArchive(file) {
  // electron-builder can rebuild at the same path. Inspect the current header only.
  const asar = require('@electron/asar');
  asar.uncache(file);
  let entries;
  try {
    entries = asar.listPackage(file);
  } catch {
    throw new Error('Cannot verify ASAR directory');
  } finally {
    asar.uncache(file);
  }
  entries.forEach(checkPath);
}

function checkTree(dir, parent = '') {
  for (const item of fs.readdirSync(dir, { withFileTypes: true })) {
    checkPath(parent + '/' + item.name);
    if (item.isSymbolicLink()) throw new Error('Cannot verify linked package entry');
    if (item.isDirectory()) checkTree(path.join(dir, item.name), item.name);
    else if (/\.asar$/i.test(item.name)) checkArchive(path.join(dir, item.name));
  }
}

function checkRepository() {
  function git(args, input) {
    return execFileSync('git', args, { cwd: root, encoding: 'utf8', input })
      .split('\0').filter(Boolean);
  }
  // The index includes new staged entries and force-added ignored files.
  const tracked = git(['ls-files', '-z']);
  tracked.forEach(checkPath);
  const defaults = 'public/default-user-fx-archive.json';
  if (!tracked.includes(defaults)) throw new Error('Missing tracked default FX archive');
  const samples = [...files, ...dirs.map(dir => dir + '/sample')];
  const probes = samples.flatMap(p => [p, 'public/' + p]);
  const ignored = new Set(git(['check-ignore', '--no-index', '--stdin', '-z'], [...probes, defaults, ''].join('\0')));
  if (ignored.has(defaults)) throw new Error('Default FX archive is ignored');
  for (const probe of probes) {
    if (!ignored.has(probe)) throw new Error('Missing ignore rule for ' + probe);
  }
}

module.exports = { checkPath, checkTree, checkRepository };
if (require.main === module) {
  const args = process.argv.slice(2);
  if (!args.length) checkRepository();
  else if (args.length === 2 && args[0] === '--unpacked') checkTree(args[1]);
  else throw new Error('Expected no arguments or --unpacked DIR');
}
