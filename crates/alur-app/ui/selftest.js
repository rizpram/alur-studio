// Run by the native self-test (ALUR_VIEWER_SELFTEST) on macOS and Windows,
// where WebDriver cannot drive the window: open every screen and report
// script errors and panels that do not fit.
'use strict';

const pageErrors = [];
window.addEventListener('error', (e) => pageErrors.push(e.message));
window.addEventListener('unhandledrejection', (e) => pageErrors.push(String(e.reason)));
async function selftestScreens() {
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  for (const name of SCREENS) {
    setWorkspace(name);
    seek(100);
    await wait(900);
    const tight = [...document.querySelectorAll('.topbar, .app > section, .app > aside, .status, .transport, .tl-toolbar, .panel-head')]
      .filter((e) => e.getClientRects().length && !e.matches('.mixer') && (e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().bottom > innerHeight + 1))
      .map((e) => e.className);
    await invoke('report_metrics', { m: { kind: 'screen', name, errors: pageErrors.splice(0), tight, window: [innerWidth, innerHeight] } });
  }
  setWorkspace('edit');
}
// A corrected clip with the before and after split, held for a screenshot.
async function selftestColor() {
  setWorkspace('color');
  await call('set_grade', { clipId: pictureClips()[0].c.id, grade: { ...NEUTRAL, exposure: 0.6, shadows: [-0.05, 0, 0.1] } });
  setCompare(0.5);
  seek(100);
}
