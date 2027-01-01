(() => {
  const channel = new BroadcastChannel('mineradio-lyrics');
  const send = async (event, detail) => channel.postMessage({ event, detail });
  let hot;
  window.desktopOverlay = {
    setLyricsHotBounds: async bounds => { hot = bounds; },
    setLyricsPointerCapture: active => window.__TAURI_INTERNALS__.invoke('lyrics_pointer_capture', { active }),
    onLyricsPointer: callback => {
      window.__mineradioLyricsPointer = (point, pressed) => {
        const [clientX, clientY] = point || [-1, -1];
        const inside = !!point && !!hot && clientX >= hot.left && clientX <= hot.right &&
          clientY >= hot.top && clientY <= hot.bottom;
        callback(point && { clientX, clientY }, inside && pressed);
      };
    },
    setLyricsLockState: locked => send('desktop-lyrics-lock-state', { locked }),
    closeLyrics: () => send('desktop-lyrics-enabled-state', { enabled: false }),
    moveLyricsBy: (dx, dy) => window.__TAURI_INTERNALS__.invoke('move_lyrics', { dx, dy }),
    onLyricsState: () => send('ready', {})
  };
})();
