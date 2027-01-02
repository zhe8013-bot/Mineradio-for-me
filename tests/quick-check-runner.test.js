'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { checks, runChecks } = require('../scripts/quick-check');

test('fast checks have unique selectable names and exclude both desktop smoke steps', () => {
  const names = new Set(checks.map(check => check.name));
  assert.equal(names.size, checks.length);
  assert.ok(names.size >= 65);
  assert.ok(!names.has('runElectronRuntimeCheck') && !names.has('runMainStartupRecoveryCheck'));
  for (const { name, run } of checks) {
    assert.ok(name);
    assert.equal(typeof run, 'function', name);
  }
});

test('required quick checks still select their original entry points', async () => {
  const required = fs.readFileSync(path.join(__dirname, 'fixtures/required-quick-checks.txt'), 'utf8').trim().split(/\r?\n/);
  assert.equal(new Set(required).size, required.length);
  assert.ok(required.length >= 65);
  const file = require.resolve('../scripts/quick-check');
  // Inspect actual bindings, and record wrapper calls without starting child processes.
  const calls = [];
  const context = vm.createContext({
    __dirname: path.dirname(file), module: {}, process,
    require: id => id === 'child_process' ? {
      spawnSync(exe, args) { calls.push([exe, ...args]); return { status: 0 }; }
    } : require(id)
  });
  vm.runInContext(fs.readFileSync(file, 'utf8'), context);
  const entries = new Map(context.module.exports.checks.map(check => [check.name, check.run]));
  for (const name of required) {
    const run = entries.get(name);
    assert.ok(run, 'missing ' + name);
    if (name.endsWith('.test.js') || name === 'runNodeSyntaxCheck') {
      const expected = name.endsWith('.test.js')
        ? [[process.execPath, path.join(__dirname, name)]]
        : Array.from(context.jsCheckFiles(), file => [process.execPath, '--check', file]);
      assert.ok(expected.length);
      await run();
      assert.deepEqual(calls.splice(0), expected, name);
    } else {
      assert.equal(run, context[name], name);
      assert.doesNotMatch(run.toString(), /\{\s*\}$/, name);
    }
  }
});

test('a failing check still reports later failures, including asynchronous ones', async () => {
  const ran = [];
  await assert.rejects(runChecks([
    { name: 'one', run() { throw new Error('first'); } },
    { name: 'two', async run() { await Promise.resolve(); throw new Error('second'); } },
    { name: 'three', run() { ran.push(3); } }
  ]), /one: first\ntwo: second/);
  assert.deepEqual(ran, [3]);
});
