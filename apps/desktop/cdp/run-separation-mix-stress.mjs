import { _electron as electron } from 'playwright'
import { mkdir, readdir, copyFile, writeFile, rm, chmod } from 'node:fs/promises'
import { resolve, join } from 'node:path'
import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'

const root = resolve(import.meta.dirname, '../../..')
const output = resolve(process.env.MIAOBB_STRESS_OUTPUT ?? join(root, 'artifacts/separation-mix-stress'))
const data = join(output, 'native')
await mkdir(join(data, 'models'), { recursive: true })
const modelDirectory = process.env.MIAOBB_STRESS_MODELS
if (!modelDirectory) throw Error('Set MIAOBB_STRESS_MODELS to a directory containing verified installed models')
for (const name of await readdir(modelDirectory)) if (/\.(onnx|LICENSE)$/.test(name) || name === 'active-model') await copyFile(join(modelDirectory, name), join(data, 'models', name))
// Optional reuse of the local signed-in session. Never print credentials and
// remove this isolated auth database after the run; source user data is read-only.
if (process.env.MIAOBB_STRESS_SESSION_DB) {
  const source = new DatabaseSync(process.env.MIAOBB_STRESS_SESSION_DB, { readOnly: true })
  const row = source.prepare("SELECT state_json FROM app_state WHERE state_key = 'bilibili_session'").get()
  const target = new DatabaseSync(join(data, 'user-data.sqlite3'))
  target.exec('CREATE TABLE IF NOT EXISTS app_state (state_key TEXT PRIMARY KEY NOT NULL, state_json TEXT NOT NULL, updated_at INTEGER NOT NULL DEFAULT (unixepoch()))')
  if (row) target.prepare("INSERT OR REPLACE INTO app_state(state_key, state_json) VALUES ('bilibili_session', ?)").run(row.state_json)
  source.close(); target.close(); await chmod(join(data, 'user-data.sqlite3'), 0o600)
}
if (process.env.MIAOBB_STRESS_MODEL_ID) await writeFile(join(data, 'models', 'active-model'), process.env.MIAOBB_STRESS_MODEL_ID)
const cases = [
  { id: 'BV1q44y1T79h', artist: '苏打绿 / 鱼丁糸', title: '小情歌', kind: '官方 MV', quality: 80 },
  { id: 'BV1aF41177Zk', artist: '苏打绿', title: '无与伦比的美丽', kind: '合唱现场', quality: 64 },
  { id: 'BV1Ph41147d7', artist: '周杰伦', title: '晴天', kind: 'MV', quality: 80 },
  { id: 'BV1Fu41117eJ', artist: '周杰伦', title: '七里香', kind: '现场', quality: 64 },
].filter((item, index) => !process.env.MIAOBB_STRESS_CASE_IDS || process.env.MIAOBB_STRESS_CASE_IDS.split(',').includes(String(index))).slice(0, Number(process.env.MIAOBB_STRESS_CASES ?? 4))
const report = { cases: [], errors: [], rendererGone: [], source: 'real Bilibili, isolated data; requested video quality may differ from actual audio quality' }
const save = () => writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2))
let app
try {
  app = await electron.launch({ args: [join(root, 'apps/desktop'), `--user-data-dir=${join(output, 'electron')}`], env: {
    ...process.env, MIAOBB_DATA_DIR: data, MIAOBB_SOURCE_MODE: 'bilibili', MIAOBB_WINDOW_VISIBLE: process.env.MIAOBB_WINDOW_VISIBLE ?? 'true',
    MIAOBB_NATIVE_SIDECAR: process.env.MIAOBB_NATIVE_SIDECAR ?? join(root, 'target/release/miaobb-native-host'),
    MIAOBB_MEDIA_EXECUTABLE: join(root, 'target/media-toolchain/linux/bin/ffmpeg'), MIAOBB_WEB_URL: 'http://127.0.0.1:4173/#/search',
  }, timeout: 60000 })
  app.process().stderr.on('data', chunk => process.stderr.write(chunk))
  const page = await app.firstWindow()
  await page.addInitScript(() => {
    window.__mixTest = { sources: [], gains: [], samples: [], events: [], frames: [] }
    const Base = window.AudioContext
    window.AudioContext = class extends Base {
      createMediaElementSource(element) { window.__mixTest.sources.push(element); return super.createMediaElementSource(element) }
      createGain() { const node = super.createGain(); window.__mixTest.gains.push(node); return node }
    }
    const observed = new WeakSet()
    setInterval(() => {
      const video = document.querySelector('video')
      const audio = window.__mixTest.sources.filter(element => element.tagName === 'AUDIO').at(-1)
      if (video && !observed.has(video)) { observed.add(video); const frame = (at, m) => { window.__mixTest.frames.push({ at, time: m.mediaTime }); video.requestVideoFrameCallback(frame) }; video.requestVideoFrameCallback(frame) }
      const quality = video?.getVideoPlaybackQuality()
      if (video) window.__mixTest.samples.push({ at: performance.now(), droppedFrames: quality.droppedVideoFrames, totalFrames: quality.totalVideoFrames, time: video.currentTime, paused: video.paused, state: video.readyState, src: video.src, audioTime: audio?.currentTime, audioPaused: audio?.paused, gains: window.__mixTest.gains.slice(-3).map(node => node.gain.value) })
    }, 100)
    for (const event of ['pause', 'waiting', 'emptied', 'error']) document.addEventListener(event, e => {
      if (e.target?.tagName === 'VIDEO') window.__mixTest.events.push({ event, at: performance.now(), time: e.target.currentTime })
    }, true)
  })
  page.on('pageerror', error => report.errors.push(error.message))
  page.on('crash', () => report.rendererGone.push('crash'))
  await page.reload(); await page.getByTestId('app-ready').waitFor()
  for (const item of cases) {
    const entry = { ...item, status: 'RUNNING', samples: [], toggles: 0 }
    report.cases.push(entry); await save(); console.log('START', item.artist, item.title)
    try {
      await page.evaluate(query => window.miaoNative.request('search.videos', { query, cursor: '' }), `${item.artist} ${item.title}`)
      await page.evaluate(videoId => window.miaoNative.request('video.getDetail', { videoId }), item.id)
      await page.evaluate(id => { location.hash = `/video/${id}` }, item.id)
      await page.getByRole('button', { name: '立即播放' }).click()
      await page.getByRole('combobox', { name: '分辨率', exact: true }).waitFor()
      const available = await page.getByRole('combobox', { name: '分辨率', exact: true }).locator('option').evaluateAll(options => options.map(o => o.value))
      if (available.includes(String(item.quality))) {
        await page.getByRole('combobox', { name: '分辨率', exact: true }).selectOption(String(item.quality))
        await page.waitForFunction(() => !document.querySelector('.quality-pending'))
      }
      entry.actualVideoQuality = await page.getByRole('combobox', { name: '分辨率', exact: true }).inputValue()
      // Muting the output still exercises the exact mixer graph and both decoders.
      if (process.env.MIAOBB_STRESS_AUDIBLE !== '1') await page.getByRole('button', { name: '静音', exact: true }).click()
      await page.waitForFunction(() => document.querySelector('video')?.currentTime > 1, undefined, { timeout: 60000 })
      // Finish the separately requested quality switch and buffer original media
      // before measuring toggles, so CDN underflow is not attributed to mixing.
      await page.getByRole('button', { name: '暂停', exact: true }).click()
      await page.waitForFunction(() => { const video = document.querySelector('video'); return video && Array.from({length:video.buffered.length},(_,i)=>video.buffered.end(i)-video.currentTime).some(ahead=>ahead>=25) }, undefined, { timeout: 60000 })
      await page.getByRole('button', { name: '播放', exact: true }).last().click()
      await page.getByRole('button', { name: '音频增强', exact: true }).click()
      await page.getByRole('combobox', { name: '人声分离模型' }).waitFor()
      await page.evaluate(() => { window.__mixTest.samples = []; window.__mixTest.events = []; window.__mixTest.frames = [] })
      const started = Date.now()
      await page.getByRole('switch', { name: '启用人声分离' }).check()
      // Include off/on during model/producer warmup, before any output is available.
      for (let i = 0; i < 4; i++) {
        await page.getByRole('switch', { name: '启用人声分离' }).uncheck()
        await page.getByRole('switch', { name: '启用人声分离' }).check()
        entry.toggles++
      }
      let task, lease
      const deadline = Date.now() + Number(process.env.MIAOBB_STRESS_TIMEOUT ?? 180000)
      while (Date.now() < deadline) {
        const list = await page.evaluate(() => window.miaoNative.requestPlayback('separation.list', { afterId: '', limit: 100 }))
        task = list.tasks.find(task => task.source?.videoId === item.id)
        if (task?.artifactKey && task.generation > 0) {
          try {
            const track = await page.evaluate(async ({ key, lease }) => lease ? window.miaoNative.requestPlayback('artifact.get', { leaseId: lease }) : window.miaoNative.requestPlayback('artifact.acquire', { artifactKey: key }), { key: task.artifactKey, lease })
            lease = track.leaseId
            const end = Math.max(0, ...track.coverage.map(range => range.endTicks / track.timescale))
            entry.samples.push({ ms: Date.now() - started, seconds: end, state: task.state })
            if (end && !entry.firstOutputMs) entry.firstOutputMs = Date.now() - started
          } catch {}
        }
        await save()
        const mixed = await page.evaluate(() => window.__mixTest.gains.at(-2)?.gain.value > .95)
        if (mixed) { entry.firstMixMs = Date.now() - started; break }
        if (['failed', 'cancelled', 'paused'].includes(task?.state)) throw Error(`Task ${task.state}: ${task.error}`)
        await new Promise(done => setTimeout(done, 500))
      }
      if (!entry.firstMixMs) throw Error('No audible stem reached the live video position within deadline')
      for (let i = 0; i < 16; i++) {
        await page.getByRole('switch', { name: '启用人声分离' }).uncheck()
        await page.waitForTimeout(120)
        await page.getByRole('switch', { name: '启用人声分离' }).check()
        const ratio = [.25, .5, .75, 1][i % 4]
        await page.getByRole('slider', { name: '人声消除比例' }).fill(String(ratio))
        await page.waitForTimeout(450)
        entry.toggles++
      }
      await page.getByRole('slider', { name: '人声消除比例' }).fill('1')
      await page.waitForTimeout(Number(process.env.MIAOBB_STRESS_STEADY_MS ?? 10000))
      const observed = await page.evaluate(() => ({ samples: window.__mixTest.samples, events: window.__mixTest.events, frames: window.__mixTest.frames }))
      entry.video = { srcCount: new Set(observed.samples.map(sample => sample.src)).size, pauses: observed.events.filter(event => event.event === 'pause'), emptied: observed.events.filter(event => event.event === 'emptied'), waitings: observed.events.filter(event => event.event === 'waiting'), advancedSeconds: observed.samples.at(-1).time - observed.samples[0].time }
      const gaps = observed.frames.slice(1).map((frame, index) => frame.at - observed.frames[index].at)
      entry.video.droppedFrames = observed.samples.at(-1).droppedFrames - observed.samples[0].droppedFrames
      entry.video.totalFrames = observed.samples.at(-1).totalFrames - observed.samples[0].totalFrames
      entry.video.maximumPresentedFrameGapMs = Math.max(0, ...gaps)
      entry.mixedSamples = observed.samples.filter(sample => sample.gains[1] > .1 && !sample.audioPaused).length
      entry.maximumMixedDriftMs = Math.max(0, ...observed.samples.filter(sample => sample.gains[1] > .1 && !sample.audioPaused).map(sample => Math.abs(sample.time - sample.audioTime) * 1000))
      await writeFile(join(output, `${item.id}-samples.json`), JSON.stringify(observed))
      assert.equal(entry.video.srcCount, 1, 'mix must not replace video source')
      assert.equal(entry.video.emptied.length, 0, 'mix must not unload video')
      assert.equal(entry.video.pauses.length, 0, 'mix must not pause video')
      assert.ok(entry.video.advancedSeconds > 5)
      assert.ok(entry.mixedSamples > 0)
      entry.status = 'PASS'
      entry.runtime = (await page.evaluate(() => window.miaoNative.request('plugin.getSnapshot', {}))).inferenceRuntime
      await page.screenshot({ path: join(output, `${item.id}.png`) })
      if (task?.artifactKey) {
        const input = join(data, 'separation-v2', 'artifacts', task.artifactKey, 'input.audio')
        try { entry.audio = JSON.parse(execFileSync('ffprobe', ['-v', 'quiet', '-show_streams', '-show_format', '-of', 'json', input], { encoding: 'utf8' })) } catch {}
      }
      if (lease) await page.evaluate(leaseId => window.miaoNative.requestPlayback('artifact.release', { leaseId }), lease)
    } catch (error) { entry.status = 'FAIL'; entry.error = String(error); entry.alerts = await page.getByRole('alert').allTextContents(); await page.screenshot({ path: join(output, `${item.id}-failure.png`) }).catch(() => {}) }
    // Explicit cancellation belongs to this test's independent producer, not to the toggle.
    const list = await page.evaluate(() => window.miaoNative.requestPlayback('separation.list', { afterId: '', limit: 100 }))
    for (const task of list.tasks.filter(task => task.source?.videoId === item.id && !['completed', 'cancelled', 'failed'].includes(task.state))) {
      await page.evaluate(task => window.miaoNative.requestPlayback('separation.cancel', { taskId: task.taskId, expectedRevision: task.revision, requestId: crypto.randomUUID() }), task).catch(() => {})
    }
    await page.evaluate(() => { location.hash = '/search' })
    await page.getByRole('searchbox').waitFor(); await save(); console.log('DONE', JSON.stringify({ title: entry.title, status: entry.status, error: entry.error, toggles: entry.toggles, firstMixMs: entry.firstMixMs, video: entry.video }))
  }
  report.status = report.cases.every(item => item.status === 'PASS') && !report.errors.length && !report.rendererGone.length ? 'PASS' : 'FAIL'
  await save(); console.log(report.status, output)
  if (report.status !== 'PASS') process.exitCode = 1
} finally {
  await app?.close().catch(() => {})
  if (process.env.MIAOBB_STRESS_SESSION_DB) {
    for (const suffix of ['', '-wal', '-shm']) await rm(join(data, 'user-data.sqlite3' + suffix), { force: true })
  }
}
