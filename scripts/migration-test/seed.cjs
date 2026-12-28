// CI only. Create genuine Electron 42 Chromium storage using invented data.
const { app, BrowserWindow } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
if (process.env.RUNNER_ENVIRONMENT !== 'github-hosted') throw Error('Use hosted CI');
const root = path.join(process.env.RUNNER_TEMP, 'upgrade-profile');
const old = path.join(root, 'Mineradio');
const cache = path.join(root, 'sample-cache');
const session = path.join(cache,'chromium','Mineradio');
fs.mkdirSync(old,{recursive:true});
fs.mkdirSync(session,{recursive:true});
app.setPath('userData',old);
app.setPath('sessionData',session);
const save = (file,v) => fs.writeFileSync(path.join(old,file),JSON.stringify(v));
save('cache-settings.json',{version:1,rootPath:cache});
save('startup-state.json',{port:3001});
save('current-fx-autosave.json',{sample:'星云'});
save('login-easter-egg.json',{gateVersion:'world-peace-v1',cookieResetVersion:'world-peace-v1',resetComplete:true,unlocked:true});
for (const f of ['.cookie','.qq-cookie','.kugou-cookie','.qishui-cookie']) fs.writeFileSync(path.join(old,f),'example=test-only');
save('built-in-playlists.json',{version:1,playlists:[{id:'fixture',name:'歌单',createdAt:1,updatedAt:1,tracks:[{id:3,name:'Track'}]}]});
const server = http.createServer((req,res)=>res.end('<html><head><title>Fixture</title></head></html>'));
app.whenReady().then(async()=>{
  await new Promise(resolve=>server.listen(3001,'127.0.0.1',resolve));
  const win = new BrowserWindow({show:false});
  await win.loadURL('http://127.0.0.1:3001/');
  await win.webContents.executeJavaScript(`(async()=>{
    localStorage.setItem('mineradio-last-playback-v1',JSON.stringify({version:1,current:{id:3,name:'夏天🎶'},currentTime:43.25}));
    localStorage.setItem('mineradio-listen-rollup-v2',JSON.stringify({version:2,totalListenMs:73451}));
    localStorage.setItem('apex-player-volume','0.37');
    localStorage.setItem('unrelated','do not copy');
    for (const dbName of ['mineradio-custom-background-v1','mineradio-home-dashboard-video-v1']){
      await new Promise((resolve,reject)=>{
        const open=indexedDB.open(dbName,1);
        open.onupgradeneeded=()=>open.result.createObjectStore('media',{keyPath:'id'});
        open.onsuccess=()=>{
          const db=open.result,tx=db.transaction('media','readwrite');
          tx.objectStore('media').put({id:'test',blob:new Blob(['fixture'.repeat(50000)])});
          tx.oncomplete=()=>{db.close();resolve()};
          tx.onabort=()=>reject(tx.error);
        };
        open.onerror=()=>reject(open.error);
      });
    }
  })()`);
  win.webContents.session.flushStorageData();
  win.destroy();
  server.close();
  app.quit();
}).catch(e=>{console.error(e);app.exit(1)});
