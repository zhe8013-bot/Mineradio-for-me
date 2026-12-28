(() => {
  const channel = new BroadcastChannel('mineradio-lyrics');
  const send = async (event, detail) => channel.postMessage({ event, detail });
  window.desktopOverlay = {
    setLyricsLockState: locked => send('desktop-lyrics-lock-state', { locked }),
    closeLyrics: () => send('desktop-lyrics-enabled-state', { enabled: false }),
    moveLyricsBy: (dx, dy) => window.__TAURI_INTERNALS__.invoke('move_lyrics', { dx, dy }),
    onLyricsState: () => send('ready', {})
  };
})();
