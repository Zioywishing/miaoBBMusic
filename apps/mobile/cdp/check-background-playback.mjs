import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { connectPage } from '#cdp-client'

// Run against a CDP-enabled Android build already playing a video. This checks
// survival of normal background reclamation, without force-stopping the app.
const serial = process.env.ANDROID_SERIAL
if (!serial) throw new Error('Set ANDROID_SERIAL to the Android device under test')
const packageName = 'com.miaobb.music.miaobbmusic_mobile'
const adb = (...args) => execFileSync('adb', ['-s', serial, ...args], { encoding: 'utf8' }).trim()
const delay = ms => new Promise(resolve => setTimeout(resolve, ms))
const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9225'
const page = await connectPage(endpoint, 30000)
const wait = (condition, label) => page.waitFor(condition, label, { forceRender: false })
const launch = () => adb('shell', 'am', 'start', '-a', 'android.intent.action.MAIN', '-c', 'android.intent.category.LAUNCHER', '-f', '0x10200000', '-n', `${packageName}/.MainActivity`)
const state = () => page.evaluate(`({ origin: performance.timeOrigin, marker: window.__backgroundPlaybackCheck,
  route: location.hash, time: document.querySelector('video')?.currentTime,
  paused: document.querySelector('video')?.paused })`)
function playbackService() {
  const dump = adb('shell', 'dumpsys', 'activity', 'services', packageName)
  return dump.split(/(?=\* ServiceRecord\{)/).find(block => block.split('\n')[0].includes('.PlaybackService')) ?? ''
}
function playbackWakeLockHeld() {
  const dump = adb('shell', 'dumpsys', 'power')
  return (dump.split('Wake Locks:')[1]?.split('Suspend Blockers:')[0] ?? '').includes('miaobb:playback')
}
async function waitNative(test, label) {
  for (let i = 0; i < 40; i++) { if (test()) return; await delay(250) }
  throw new Error(`${label} timed out`)
}
const checks = []
try {
  await wait(`location.hash === '#/player' && document.querySelector('video')?.currentTime > .5 && !document.querySelector('video').paused`, 'start real playback first')
  await waitNative(() => playbackService().includes('isForeground=true'), 'mediaPlayback foreground service')
  assert.ok(playbackWakeLockHeld())
  await page.evaluate(`window.__backgroundPlaybackCheck = crypto.randomUUID()`)
  const before = await state(), pid = adb('shell', 'pidof', packageName)
  adb('shell', 'input', 'keyevent', 'KEYCODE_HOME')
  await delay(2000)
  // am kill only targets processes considered safe to reclaim. A media FGS
  // must keep this process out of that category, with no player reconstruction.
  adb('shell', 'am', 'kill', packageName)
  await delay(18000)
  assert.equal(adb('shell', 'pidof', packageName), pid)
  const background = await state()
  assert.equal(background.origin, before.origin)
  assert.equal(background.marker, before.marker)
  assert.equal(background.route, '#/player')
  assert.ok(background.time - before.time > 12, 'media clock did not advance in background')
  assert.ok(playbackService().includes('isForeground=true'))
  checks.push('Home + normal background reclamation retain the process, WebView and advancing player')

  adb('shell', 'input', 'keyevent', 'KEYCODE_SLEEP')
  await delay(15000)
  const sleeping = await state()
  assert.equal(adb('shell', 'pidof', packageName), pid)
  assert.ok(sleeping.time - background.time > 9, 'media clock did not advance with screen off')
  checks.push('screen-off playback keeps advancing with the partial wake lock')
  adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP')

  adb('shell', 'input', 'keyevent', 'KEYCODE_MEDIA_PAUSE')
  await wait(`document.querySelector('video')?.paused && !document.querySelector('#app').__vue_app__.config.globalProperties.$pinia._s.get('player').playbackIntent`, 'media session pause')
  await waitNative(() => playbackService().includes('isForeground=true'), 'foreground priority retained after pause')
  await waitNative(() => !playbackWakeLockHeld(), 'wake lock released after pause')
  adb('shell', 'input', 'keyevent', 'KEYCODE_MEDIA_PLAY')
  await wait(`!document.querySelector('video').paused`, 'media session play')
  await waitNative(() => playbackService().includes('isForeground=true'), 'foreground priority resumed')
  checks.push('system media pause/play controls the same player without dropping foreground protection')

  launch()
  await delay(800)
  const resumed = await state()
  assert.equal(resumed.origin, before.origin)
  assert.equal(resumed.marker, before.marker)
  assert.equal(resumed.route, '#/player')
  checks.push('launcher returns to the same player without reloading or resetting the page')
  adb('shell', 'input', 'keyevent', 'KEYCODE_MEDIA_STOP')
  await wait(`document.querySelector('video')?.paused`, 'media stop')
  assert.ok(playbackService().includes('isForeground=true'))
  await page.evaluate(`document.querySelector('#app').__vue_app__.config.globalProperties.$router.push('/search')`)
  await wait(`location.hash === '#/search'`, 'search page')
  assert.ok(playbackService().includes('isForeground=true'))
  adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
  await delay(800)
  adb('shell', 'am', 'kill', packageName)
  await delay(2000)
  assert.equal(adb('shell', 'pidof', packageName), pid)
  assert.ok(playbackService().includes('isForeground=true'))
  launch()
  assert.equal((await state()).origin, before.origin)
  checks.push('media stop, leaving playback, and root Back all retain app-lifetime protection')
  console.log(JSON.stringify({ status: 'PASS', checks, secondsAdvanced: resumed.time - before.time }, null, 2))
} finally {
  adb('shell', 'input', 'keyevent', 'KEYCODE_WAKEUP')
  launch()
  page.close()
}
