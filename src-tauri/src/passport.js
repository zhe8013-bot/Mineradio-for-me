// Isolated WebView2 adapter for the provider's existing browser SDK.
// Only the Passport window has the reply permission.
window.passportCall = async function (id, input) {
  let value;
  try {
    if (input.kind === 'init') {
      for (let i = 0; i < 150 && !window.bdms; ++i) await new Promise(resolve => setTimeout(resolve, 100));
      if (!window.bdms) throw Error('SDK');
      value = { browser: (await window.__qishuiBrowserInfo()).encrypted,
        token: localStorage.getItem('xmsty') || localStorage.getItem('xmst') || '' };
    } else if (input.kind === 'verify') {
      const result = await window.__qishuiSecondVerify(input.decision, {generalParams: input.general});
      value = { verified: result && result.status === true };
    } else {
      const response = await window.__qishuiRequest(input);
      if (response.status !== 200) throw Error('HTTP');
      value = JSON.parse(response.body);
    }
  } catch (_) { value = {failed: true}; }
  await window.__TAURI_INTERNALS__.invoke('passport_reply', {id, value});
};
