'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { checkPath, checkRepository, checkTree } = require('../scripts/check-private-paths');

test('Git ignores profile paths while the index retains the default FX archive', checkRepository);

test('packaged and tracked paths use the same policy, including nested Windows paths', t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mineradio-unpacked-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const app = path.join(dir, 'resources', 'app', 'public');
  fs.mkdirSync(app, { recursive: true });
  fs.writeFileSync(path.join(app, 'default-user-fx-archive.json'), '{}');
  checkTree(dir);
  checkPath('tests/fixtures/offline-contracts.json');
  checkPath('desktop/local-music-library.js');
  for (const name of ['.cookie', 'built-in-playlists.json', 'Local-Music-Library.JSON',
    'lyric-cache/entry', 'Network/Cookies', 'before-import-wallpaper-folders.json', '.env.dev']) {
    assert.throws(() => checkPath('tests\\fixtures\\' + name.replaceAll('/', '\\')), /Private state/);
    const target = path.join(app, name);
    fs.mkdirSync(path.dirname(target), { recursive: true });
    fs.writeFileSync(target, 'synthetic');
    assert.throws(() => checkTree(dir), /Private state/);
    fs.rmSync(path.join(app, name.split('/')[0]), { recursive: true });
  }
});

test('Windows afterPack checks ASAR names, including a rebuild at the same path', async t => {
  const asar = require('@electron/asar');
  const afterPack = require('../build/after-pack');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mineradio-asar-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const source = path.join(dir, 'input');
  const appOutDir = path.join(dir, 'output');
  const archive = path.join(appOutDir, 'resources', 'app.asar');
  fs.mkdirSync(path.dirname(archive), { recursive: true });
  fs.mkdirSync(path.join(source, 'public'), { recursive: true });
  fs.writeFileSync(path.join(source, 'public', 'default-user-fx-archive.json'), '{}');
  await asar.createPackage(source, archive);
  checkTree(appOutDir);

  fs.writeFileSync(path.join(source, 'public', 'built-in-playlists.json'), '{"playlists":[]}');
  await asar.createPackage(source, archive);
  assert.throws(() => checkTree(appOutDir), /Private state/);
  await assert.rejects(afterPack({ electronPlatformName: 'win32', appOutDir }), /Private state/);

  fs.writeFileSync(archive, 'invalid');
  assert.throws(() => checkTree(appOutDir), /Cannot verify ASAR/);
});

test('known profile roots are private in Git paths, unpacked trees and ASARs', async t => {
  const asar = require('@electron/asar');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mineradio-profile-paths-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const output = path.join(dir, 'output');
  fs.mkdirSync(output);
  const cases = [
    'wallpaper-runtime.json',
    'WebView2/EBWebView/Default/IndexedDB/sample.ldb',
    'cache/chromium/Mineradio/Local Storage/leveldb/sample.ldb',
    'cache-fallback/chromium/Mineradio_Beat/IndexedDB/sample.ldb'
  ];
  for (const name of ['docs/IndexedDB/sample.txt', 'chromium/examples/Local Storage/note.txt', ...cases]) {
    const src = fs.mkdtempSync(path.join(dir, 'source-'));
    const file = path.join(src, 'public', name);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, 'synthetic');
    await asar.createPackage(src, path.join(output, 'app.asar'));
    for (const check of [
      () => checkPath('public\\' + name.toUpperCase().replaceAll('/', '\\')),
      () => checkTree(src),
      () => checkTree(output)
    ]) {
      if (cases.includes(name)) assert.throws(check, /Private state/, name);
      else assert.doesNotThrow(check, name);
    }
  }
});
