'use strict';

const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const test = require('node:test');
const vm = require('node:vm');

const root = path.resolve(__dirname, '..');
const read = file => fs.readFileSync(path.join(root, file), 'utf8');
const tracked = new Set(execFileSync('git', ['ls-files', '-z'], {
  cwd: root, encoding: 'utf8',
}).split('\0').filter(Boolean));

test('the production loader includes every module and preset exactly once', t => {
  const expected = fs.readdirSync(path.join(root, 'public/js/modules'), { recursive: true })
    .filter(file => file.endsWith('.js'))
    .map(file => 'public/js/modules/' + file.split(path.sep).join('/'));
  expected.push('public/sonic-topography-preset.js', 'public/sonic-workshop-preset.js');

  // Run the actual loader, but compile the inserted classic script without starting the player.
  const requested = [];
  const sources = [];
  const inserted = [];
  class LocalRequest {
    open(method, url) {
      assert.equal(method, 'GET');
      this.file = 'public/' + url.split('?')[0];
      requested.push(this.file);
    }
    send() {
      this.responseText = read(this.file);
      sources.push(this.responseText);
      this.status = 200;
    }
  }
  const loader = 'public/js/index-loader.js';
  assert.match(read('public/index.html'), /<script\b[^>]*\bsrc=["']js\/index-loader\.js["']/);
  vm.runInNewContext(read(loader), {
    XMLHttpRequest: LocalRequest,
    document: {
      createElement: () => ({}),
      currentScript: { parentNode: { insertBefore: script => inserted.push(script.text) } },
    },
  }, { filename: loader });

  assert.deepEqual([...requested].sort(), expected.sort(), 'missing, duplicate or unexpected loader entry');
  assert.equal(inserted.length, 1);
  assert.ok(inserted[0].startsWith(sources.join('')), 'loader must concatenate the requested sources in order');
  new vm.Script(inserted[0], { filename: 'mineradio-index-modules.js' });

  // Rust staging copies git ls-files public. Both Electron builds use public file globs.
  const builds = [require('../package.json').build, require('../electron-builder.internal-beta.json')];
  for (const file of ['public/index.html', loader, ...requested]) {
    assert.ok(tracked.has(file), file + ' is missing from the Rust staging list (git ls-files)');
    for (const config of builds) {
      const matches = pattern => path.posix.matchesGlob(file, pattern);
      const excluded = config.files.some(pattern => pattern.startsWith('!') && matches(pattern.slice(1)));
      assert.ok(config.files.some(matches) && !excluded, file + ' is missing from ' + config.productName);
    }
  }
  t.diagnostic(requested.length + ' loader entries checked');
});

test('all tracked JavaScript outside public/vendor passes node --check', t => {
  const files = [...tracked].filter(file => /\.(?:js|cjs|mjs)$/.test(file) && !file.startsWith('public/vendor/'));
  for (const file of files) {
    execFileSync(process.execPath, ['--check', file], { cwd: root, stdio: 'inherit' });
  }
  t.diagnostic(files.length + ' JavaScript files parsed');
});
