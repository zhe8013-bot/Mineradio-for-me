// Synchronous seed before the shared frontend reads any preferences.
(settings => {
  if (window.top !== window || location.origin !== 'http://127.0.0.1:38761') return;
  try {
    if (localStorage.getItem('mineradio-electron-import-v1') === 'done') {
      window.__TAURI_INTERNALS__.invoke('legacy_import_complete', {count: 0}).catch(() => {});
      return;
    }
    let count = 0;
    for (const [key, value] of Object.entries(settings)) {
      const current = localStorage.getItem(key);
      if (current === null) {
        localStorage.setItem(key, value);
        count++;
      } else if (key === 'mineradio-listen-stats-v1') {
        const before = JSON.parse(value), after = JSON.parse(current);
        const rows = [...(after.history || []), ...(before.history || [])];
        rows.sort((a,b) => (b.playedAt || 0) - (a.playedAt || 0));
        after.history = Array.from(new Map(rows.reverse().map(row => [row.key, row])).values())
          .sort((a,b) => (b.playedAt || 0) - (a.playedAt || 0)).slice(0,180);
        for (const group of ['artists','songs']) after[group] = {...before[group], ...after[group]};
        localStorage.setItem(key, JSON.stringify(after));
      } else if (key === 'mineradio-listen-rollup-v2') {
        const before = JSON.parse(value), after = JSON.parse(current);
        const daily = after.daily || {};
        for (const [day, stats] of Object.entries(before.daily || {})) {
          if (!/^\d{4}-\d{2}-\d{2}$/.test(day) || daily[day]) continue;
          daily[day] = stats;
          after.sessions = Number(after.sessions || 0) + Number(stats.sessions || 0);
          after.totalListenMs = Number(after.totalListenMs || 0) + Number(stats.listenMs || 0);
        }
        localStorage.setItem(key, JSON.stringify({...after,daily}));
      } else if (['mineradio-wallpaper-engine-favorites-v1','mineradio-wallpaper-engine-hidden-v1',
                  'mineradio-search-history'].includes(key)) {
        const before = JSON.parse(value), after = JSON.parse(current);
        if (Array.isArray(before) && Array.isArray(after)) {
          localStorage.setItem(key, JSON.stringify([...new Set([...after,...before])]));
        }
      }
    }
    localStorage.setItem('mineradio-electron-import-v1', 'done');
    window.__TAURI_INTERNALS__.invoke('legacy_import_complete', {count}).catch(() => {});
  } catch (_) {
    window.addEventListener('DOMContentLoaded', () => {
      window.alert('部分设置导入失败。旧版数据已保留，请检查存储空间后重新启动。');
    }, {once:true});
  }
})
