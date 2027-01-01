// Test the unmodified 2.2.3 / 2.2.4 discovery and electron-updater paths.
// The loopback origin supplies the exact release bytes, never launches them.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const http = require('node:http');
const os = require('node:os');
const { NsisUpdater } = require('electron-updater');
const { NodeHttpExecutor } = require('builder-util/out/nodeHttpExecutor');
const { ElectronHttpExecutor } = require('electron-updater/out/electronHttpExecutor');
const { AppUpdater } = require('../desktop/app-updater');

const root = process.argv[2] || 'release';
const repo = 'zhe8013-bot/Mineradio-for-me';
const manifest = fs.readFileSync(path.join(root, 'latest.yml'));
const name = 'Mineradio-2.2.8-Setup.exe';
const setup = fs.readFileSync(path.join(root, name));
const release = process.argv[3] ? JSON.parse(fs.readFileSync(process.argv[3])) : {
  tag_name: 'v2.2.8', html_url: 'https://github.com/' + repo + '/releases/tag/v2.2.8',
  body: fs.readFileSync('docs/update/bridge-2.2.8.md', 'utf8'),
};
assert.equal(release.tag_name, 'v2.2.8');
const source = fs.readFileSync('server.js', 'utf8');
const code = source.slice(source.indexOf('function buildMirrorUrl('),source.indexOf('function readRequestBody('));
const config = { ...require('../package.json').mineradio.update, configured: true, mirrors: [] };

async function check(version, port) {
  for (const fallback of [false, true]) {
    const state = await vm.runInNewContext(code + '\nfetchLatestUpdateInfo()', {
      APP_VERSION: version, UPDATE_CONFIG: config, URL, AbortController, setTimeout, clearTimeout,
      fetch: async url => {
        if (url === 'https://api.github.com/repos/' + repo + '/releases/latest') {
          return { ok: !fallback, status: fallback ? 403 : 200, json: async () => release };
        }
        assert.equal(url, 'https://github.com/' + repo + '/releases/latest/download/latest.yml');
        return { ok: true, text: async () => manifest.toString() };
      }
    });
    assert.equal(state.updateAvailable, true);
    assert.equal(state.latestVersion, '2.2.8');
    if (!fallback) assert.match(state.release.summary, /Alpha\.11 预发布版/);
    assert.equal(state.release.htmlUrl, release.html_url);
  }
  const dir = fs.mkdtempSync(path.join(os.tmpdir(),'mineradio-update-check-'));
  try {
    const configPath = path.join(dir,'app-update.yml');
    fs.writeFileSync(configPath, 'updaterCacheDirName: cache\n');
    const updater = new NsisUpdater(null, {
      version, name: 'Mineradio', isPackaged: true, whenReady: async () => {},
      userDataPath: dir, baseCachePath: dir, appUpdateConfigPath: configPath,
      onQuit: () => assert.fail('unexpected auto-install'),
    });
    updater._testOnlyOptions = { platform: 'win32' };
    updater.logger = null;
    updater.httpExecutor = new NodeHttpExecutor();
    updater.httpExecutor.createRequest = (options, cb) => {
      assert.equal(options.hostname, 'github.com');
      return http.request({...options, protocol:'http:', hostname:'127.0.0.1',host:'127.0.0.1',port},cb);
    };
    updater.httpExecutor.download = ElectronHttpExecutor.prototype.download;
    const controller = new AppUpdater({updater, config});
    const result = await controller.download();
    assert.equal(result.ok, true, result.error);
    assert.equal(result.version, '2.2.8');
    assert.equal(result.status, 'ready');
    assert.ok(fs.readFileSync(updater.installerPath).equals(setup));
    assert.equal(controller.prepareInstall().ok, true);
    console.log(version, '-> 2.2.8: API, YAML fallback and verified NSIS download ready');
  } finally {
    fs.rmSync(dir, {recursive:true,force:true});
  }
}
const server = http.createServer((req,res) => {
  const route = req.url.split('?')[0];
  const data = route === '/' + repo + '/releases/latest/download/latest.yml' ? manifest :
    route === '/' + repo + '/releases/download/v2.2.8/' + name ? setup : null;
  if (!data) { res.writeHead(404); res.end(); return; }
  res.setHeader('Content-Length', data.length);
  res.end(data);
});
server.listen(0,'127.0.0.1',async () => {
  try {
    for (const version of ['2.2.3','2.2.4']) await check(version,server.address().port);
  } finally {server.close();}
});
