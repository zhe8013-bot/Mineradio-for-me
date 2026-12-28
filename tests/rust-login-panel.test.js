'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const source = fs.readFileSync('public/js/modules/08-account/03-login-modal-flows.js', 'utf8');

function panel() {
  const nodes = {};
  for (const id of ['login-auth-drawer', 'qr-img', 'qr-shell', 'qr-status', 'refresh-qr-btn', 'netease-official-login']) {
    const classes = new Set();
    nodes[id] = {
      style: {},
      classList: {
        toggle(name, show) { if (show) classes.add(name); else classes.delete(name); },
        contains(name) { return classes.has(name); }
      },
      removeAttribute(k) { delete this[k]; },
      getAttribute(k) { return this[k]; }
    };
  }
  const ctx = vm.createContext({
    document: { getElementById: id => nodes[id], querySelector: () => null },
    window: { desktopWindow: { __tauriBridge:true, isDesktop: true,
      openNeteaseMusicLogin: () => { throw new Error('unexpected web login'); } } },
    loginProvider:'netease', qishuiLoginStatus:{}, qishuiTokenBusy:false, qishuiOAuthBusy:false,
    neteaseManualCookieOpen:false, neteaseWebLoginBusy:false, spotifyConfigBusy:false, spotifyOAuthBusy:false,
    qrKey:null, qrPollTimer:null, qishuiQrPollGeneration:0, qishuiQrPollBusy:false,
    platformMeta: () => ({label:'网易云'}), setTimeout: () => 3, setInterval: () => 7,
    clearTimeout() {}, clearInterval() {}, closeGsapModal() {}
  });
  vm.runInContext(source,ctx);
  ctx.updateLoginNodeGraphUi = () => {};
  ctx.qishuiLoginStatusText = () => '汽水登录';
  return {ctx,nodes};
}
const flush = () => new Promise(resolve => setImmediate(resolve));

test('Tauri click opens the drawer, displays a QR and ignores an expired poll after refresh', async () => {
  const {ctx,nodes} = panel();
  let finish;
  let generation = 0;
  ctx.apiJson = async url => {
    if (url.endsWith('/key')) return {key:'test' + (++generation)};
    if (url.includes('/create?')) return {img:'image' + generation};
    return new Promise(resolve => { finish = resolve; });
  };
  ctx.selectLoginProviderNode('netease');
  await flush();
  assert.ok(nodes['login-auth-drawer'].classList.contains('show'));
  assert.equal(nodes['qr-shell'].classList.contains('web-login-preview'),false);
  assert.equal(nodes['qr-img'].src,'image1');
  assert.equal(nodes['netease-official-login'].style.display,'');
  const stale = ctx.checkQr();
  await nodes['refresh-qr-btn'].onclick();
  finish({code:800});
  await stale;
  assert.equal(nodes['qr-img'].src,'image2');
  assert.equal(ctx.qrPollTimer,7);
  ctx.apiJson = async () => ({code:800});
  await ctx.checkQr();
  assert.equal(ctx.qrPollTimer,null);
  assert.match(nodes['qr-status'].textContent,/过期/);
});

test('closing the drawer cancels an outstanding QR request', async () => {
  const {ctx,nodes} = panel();
  let finish;
  ctx.apiJson = () => new Promise(resolve => { finish = resolve; });
  const pending = ctx.refreshQr();
  ctx.closeLoginModal();
  finish({key:'late'});
  await pending;
  assert.equal(nodes['qr-img'].src,undefined);
  assert.equal(ctx.qrPollTimer,null);
});

test('Qishui preserves the official SDK error and offers refresh', async () => {
  const {ctx,nodes} = panel();
  ctx.window.desktopWindow.passportQr = async () => { throw new Error('安全页加载超时'); };
  ctx.selectLoginProviderNode('qishui');
  await flush();
  assert.match(nodes['qr-status'].textContent,/安全页加载超时/);
  assert.equal(nodes['refresh-qr-btn'].disabled,false);
  assert.equal(ctx.qrPollTimer,null);
});
