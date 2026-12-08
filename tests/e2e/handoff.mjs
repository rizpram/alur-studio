// Shell spike: time to move a frame-sized body from Rust into the webview and
// draw it, for several preview sizes. Run like clickthrough.mjs.
import { remote } from 'webdriverio';
const APP = process.env.APP;
const b = await remote({ hostname: '127.0.0.1', port: 4444, logLevel: 'error', capabilities: { 'wdio:enforceWebDriverClassic': true, 'tauri:options': { application: APP } } });
await new Promise((r) => setTimeout(r, 1500));
const res = await b.executeAsync((done) => {
  const base = navigator.userAgent.includes('Windows') ? 'http://alur.localhost' : 'alur://localhost';
  const sizes = [[640, 360], [960, 540], [1280, 720], [1920, 1080]];
  const out = [];
  const cv = document.createElement('canvas');
  const ctx = cv.getContext('2d');
  (async () => {
    for (const [w, h] of sizes) {
      cv.width = w; cv.height = h;
      const ms = [];
      for (let i = 0; i < 60; i++) {
        const t0 = performance.now();
        const buf = await (await fetch(`${base}/bench/${w * h * 4}`)).arrayBuffer();
        ctx.putImageData(new ImageData(new Uint8ClampedArray(buf), w, h), 0, 0);
        ms.push(performance.now() - t0);
      }
      ms.sort((a, b) => a - b);
      out.push({ size: `${w}x${h}`, mb: +(w * h * 4 / 1e6).toFixed(2), p50: +ms[30].toFixed(1), p95: +ms[56].toFixed(1) });
    }
    done(out);
  })();
});
console.log(JSON.stringify({ ua: await b.execute(() => navigator.userAgent), results: res }, null, 1));
await b.deleteSession();
