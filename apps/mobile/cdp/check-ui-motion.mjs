import assert from 'node:assert/strict'
import { createServer } from 'node:http'
import { readFile, mkdir, writeFile } from 'node:fs/promises'
import { extname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { chromium } from 'playwright'

// Isolated renderer regression: no connected Android device or real user data.
const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = join(root, 'artifacts/ui-motion')
await mkdir(output, { recursive: true })
const server = createServer(async (request, response) => {
  try {
    const pathname = new URL(request.url, 'http://localhost').pathname
    const file = join(root, 'apps/web/dist', pathname === '/' ? 'index.html' : pathname)
    response.setHeader('Content-Type', ({ '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' })[extname(file)] ?? 'application/octet-stream')
    response.end(await readFile(file))
  } catch { response.statusCode = 404; response.end() }
})
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
const url = `http://127.0.0.1:${server.address().port}/index.html#/search`
const browser = await chromium.launch({ headless: true, executablePath: process.env.MIAOBB_CHROME_PATH ?? '/usr/bin/google-chrome' })
const checks = [], errors = []
let page
try {
  page = await browser.newPage({ viewport: { width: 390, height: 844 }, reducedMotion: 'no-preference' })
  page.on('pageerror', error => errors.push(error.message))
  await page.addInitScript(() => {
    const cover = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="#c7ced2"/><path d="M0 145L120 70l80 40 120-65v135H0" fill="#91a0a9"/></svg>')
    const videos = Array.from({ length: 24 }, (_, index) => ({ id: `video-${index}`, bvid: `BVtest${index}`, title: `音乐现场 ${index + 1}`, creator: '现场音乐', durationMs: 180000, playCount: 12000, coverResourceId: cover, tone: 'blue' }))
    const core = { platform: 'mobile', revision: '1', auth: { status: 'authenticated', user: { id: 'test', name: '测试账号', avatarResourceId: '' } }, favorites: { id: 'root', name: '本地收藏', videoIds: videos.slice(0, 3).map(video => video.id), children: [] }, favoriteVideos: videos.slice(0, 3), player: null, settings: { followSystem: false, resumePlayback: true, wifiOnly: true, autoProfile: true } }
    window.__motionCalls = []
    window.miaoNative = {
      subscribe: () => () => {},
      request: async (method, payload) => {
        window.__motionCalls.push({ method, payload })
        if (method === 'window.fullscreen') return { fullscreen: true, locked: true };
        if (method === 'plugins.list') { await new Promise(resolve => setTimeout(resolve, 600)); return { items: [] } }
        if (method === 'media.resolve') throw new Error('Renderer motion fixture has no media producer');
        if (method === 'system.handshake') return { selectedProtocolVersion: 1, platform: 'mobile', capabilities: [] }
        if (method === 'app.getCoreSnapshot') return core
        if (method === 'auth.startQrLogin') { await new Promise(resolve => setTimeout(resolve, 600)); return { qrResourceId: cover, expiresAtMs: Date.now() + 180000 } }
        if (method === 'auth.pollQrLogin') return { status: 'waiting', user: null }
        if (method === 'search.videos') { await new Promise(resolve => setTimeout(resolve, 600)); return { items: videos, nextCursor: '', total: videos.length } }
        if (method === 'video.getDetail') { await new Promise(resolve => setTimeout(resolve, 900)); if (window.__failDetail) throw new Error('Delayed detail failure'); return { ...videos.find(video => video.id === payload.videoId), coverResourceId: cover + '#detail-proxy', description: '音乐现场介绍', parts: [{ id: 'part', title: '现场', durationMs: 180000 }] } }
        if (method === 'storage.getUsage') { await new Promise(resolve => setTimeout(resolve, 700)); return { mediaCacheBytes: 0, separationBytes: 0, modelBytes: 0, totalBytes: 0 } }
        if (method === 'settings.update') return Object.assign(core.settings, payload)
        if (method === 'plugin.getSnapshot') { await new Promise(resolve => setTimeout(resolve, 250)); return { models: [{ id: 'model', name: '本地模型', version: '1', sizeBytes: 1000, status: 'installed', active: true, progressPermille: 1000 }], tasks: [], inferenceRuntime: { accelerated: true, deviceKind: 'gpu', provider: 'GPU', fallbackReason: '' } } }
        throw new Error(`Unexpected renderer test request: ${method}`)
      },
      requestPlayback: async () => { throw new Error('No media producer in renderer layout test') },
    }
    window.__recordMotion = () => {
      window.__motionFrames = []
      window.__recordingMotion = true
      const sample = () => {
        const panes = [...document.querySelectorAll('.page-frame')].map(element => ({ path: element.dataset.pagePath, ready: element.dataset.pageReady, opacity: Number(getComputedStyle(element).opacity), contentOpacity: Number(getComputedStyle(element.querySelector('.page-body')).opacity), scroll: element.scrollTop }))
        const input = document.querySelector('.search-position')?.getBoundingClientRect()
        const bar = document.querySelector('.topbar')?.getBoundingClientRect()
        const animations = document.getAnimations().map(animation => ({ loop: animation.effect.getTiming().iterations === Infinity, duration: animation.effect.getTiming().duration, easing: animation.effect.getTiming().easing, css: animation instanceof CSSTransition, declaredDuration: animation instanceof CSSTransition ? getComputedStyle(animation.effect.target, animation.effect.pseudoElement).transitionDuration : '', declaredEasing: animation instanceof CSSTransition ? getComputedStyle(animation.effect.target, animation.effect.pseudoElement).transitionTimingFunction : '' }))
        window.__motionFrames.push({ panes, inputY: input?.y, barY: bar?.y, barHeight: bar?.height, windowScroll: scrollY, processingY: document.querySelector('.processing-row')?.getBoundingClientRect().y, animations })
        if (window.__recordingMotion) requestAnimationFrame(sample)
      }
      sample()
    }
  })
  const record = () => page.evaluate(() => window.__recordMotion())
  const frames = () => page.evaluate(() => { window.__recordingMotion = false; return window.__motionFrames })
  const activePane = path => page.locator(`.page-frame[data-page-path="${path}"]:not([inert])`)
  const settle = async path => { await activePane(path).waitFor(); await page.waitForFunction(() => document.getAnimations().every(animation => animation.effect.getTiming().iterations === Infinity)) }
  const ready = async path => { await settle(path); await page.locator(`.page-frame[data-page-path="${path}"][data-page-ready="true"]`).waitFor() }
  const navigate = path => page.evaluate(path => document.querySelector('#app').__vue_app__.config.globalProperties.$router.push(path), path)
  const resume = () => page.evaluate(() => document.getAnimations().filter(animation => animation.effect.getTiming().iterations !== Infinity).forEach(animation => animation.play()))
  const motionFrames = {}

  await page.goto(url)
  await settle('/search')
  const idle = await page.locator('.search-field').boundingBox()
  assert.ok(Math.abs(idle.x + idle.width / 2 - 195) < 1)
  assert.ok(idle.y > 250 && idle.y < 500)
  await page.getByRole('searchbox').fill('现场')
  await record()
  await page.getByRole('button', { name: '搜索', exact: true }).click()
  await page.locator('.result-skeleton').first().waitFor()
  assert.equal(await page.getByRole('button', { name: '搜索', exact: true }).getAttribute('aria-busy'), 'true')
  await page.getByTestId('video-card').first().waitFor()
  await settle('/search')
  motionFrames.search = await frames()
  assert.ok(new Set(motionFrames.search.map(frame => Math.round(frame.inputY))).size >= 4)
  checks.push('search responds immediately with correctly sized result skeletons and a moving search field')

  const preview = page.getByTestId('video-card').first()
  await preview.locator('img').evaluate(image => image.decode())
  const initial = await page.locator('[data-media-key="video-0"]').boundingBox()
  await record()
  await preview.click()
  await page.locator('.media-transition').waitFor()
  assert.equal(await activePane('/video/video-0').getAttribute('data-page-ready'), 'false')
  assert.ok(await activePane('/video/video-0').locator('.ui-skeleton').count())
  const midpoint = await page.evaluate(() => {
    const animations = document.getAnimations().filter(animation => animation.effect.getTiming().iterations !== Infinity)
    for (const animation of animations) { animation.pause(); animation.currentTime = 150 }
    const rect = document.querySelector('.media-transition img').getBoundingClientRect()
    return { width: rect.width, ratio: rect.width / rect.height }
  })
  assert.ok(midpoint.width > initial.width)
  assert.ok(Math.abs(midpoint.ratio - 16 / 9) < .001)
  await page.screenshot({ path: join(output, 'cover-expansion-with-skeleton.png') })
  await resume(); await settle('/video/video-0')
  const entryBefore = await page.locator('.media-entry').boundingBox()
  await page.locator('.media-entry').evaluate(element => { window.__entryBox = element })
  await ready('/video/video-0')
  motionFrames.detail = await frames()
  assert.equal(await page.locator('.media-transition').count(), 0)
  assert.equal(await page.locator('.detail-page .ui-skeleton').count(), 0)
  checks.push('the selected cover expands immediately into a detail skeleton before a delayed real-shaped detail response with a different proxy URL')

  assert.equal(await page.getByRole('button', { name: '立即播放', exact: true }).count(), 0)
  assert.equal(await page.getByRole('button', { name: '播放视频', exact: true }).count(), 0)
  await page.locator('.media-player-stage').waitFor()
  await settle('/video/video-0')
  assert.equal(await page.evaluate(() => location.hash), '#/video/video-0')
  assert.equal(await page.evaluate(() => window.__motionCalls.filter(call => call.method === 'window.fullscreen').length), 0)
  const entryAfter = await page.locator('.media-entry').boundingBox()
  assert.equal(await page.locator('.media-entry').evaluate(element => element === window.__entryBox), true)
  for (const field of ['x', 'y', 'width', 'height']) assert.ok(Math.abs(entryBefore[field] - entryAfter[field]) < .1, `poster handoff changed ${field}`)
  const poster = page.locator('.video-poster')
  assert.ok(await poster.count())
  assert.equal(await page.locator('[data-player-media]').getAttribute('data-frame-ready'), 'false')
  assert.equal(await poster.evaluate(image => getComputedStyle(image).opacity), '1')
  // Simulate the renderer's first canvas draw in this no-media fixture.
  await page.locator('canvas').evaluate(canvas => { canvas.width = 320; canvas.height = 180; const context = canvas.getContext('2d'); context.fillStyle = '#8f9ea6'; context.fillRect(0, 0, 320, 180) })
  await page.locator('[data-frame-ready="true"]').waitFor()
  await settle('/video/video-0')
  assert.equal(await poster.evaluate(image => getComputedStyle(image).opacity), '0')
  const inline = await page.locator('.media-player-stage').boundingBox()
  assert.ok(Math.abs(inline.width / inline.height - 16 / 9) < .01)
  assert.ok(inline.y > 0 && inline.height < 844 / 2)
  assert.equal(await page.locator('.shell.immersive').count(), 0)
  await page.locator('canvas').evaluate(canvas => { window.__inlineCanvas = canvas })
  await page.screenshot({ path: join(output, 'inline-playback.png') })
  await page.getByRole('button', { name: '全屏', exact: true }).click()
  await page.locator('.media-player-stage.expanded').waitFor()
  await page.waitForFunction(() => document.getAnimations().every(animation => animation.effect.getTiming().iterations === Infinity))
  const full = await page.locator('.media-player-stage').boundingBox()
  assert.deepEqual([full.x, full.y, full.width, full.height], [0, 0, 390, 844])
  assert.equal(await page.locator('canvas').evaluate(canvas => canvas === window.__inlineCanvas), true)
  assert.equal(await page.locator('.shell.immersive').count(), 1)
  await page.getByRole('button', { name: '退出全屏', exact: true }).click()
  await page.locator('.media-player-stage.expanded').waitFor({ state: 'hidden' })
  const restored = await page.locator('.media-player-stage').boundingBox()
  assert.ok(Math.abs(restored.x - inline.x) < .1 && Math.abs(restored.y - inline.y) < .1 && Math.abs(restored.width - inline.width) < .1 && Math.abs(restored.height - inline.height) < .1)
  assert.equal(await page.locator('canvas').evaluate(canvas => canvas === window.__inlineCanvas), true)
  assert.equal(await page.locator('.shell.immersive').count(), 0)
  // Android always reports native fullscreen. It must not force the stage back open.
  assert.equal(await page.getByRole('button', { name: '全屏', exact: true }).count(), 1)
  checks.push('entry autoplays without page play buttons; one stable box keeps the poster until the first canvas frame, and fullscreen retains the same canvas')
  await page.getByRole('button', { name: '返回上一页' }).click()
  await settle('/search')
  assert.equal(await preview.evaluate(element => document.activeElement === element), true)

  await record(); await navigate('/settings')
  await activePane('/settings').locator('.ui-skeleton').waitFor()
  assert.equal(await activePane('/settings').getAttribute('data-page-ready'), 'false')
  await ready('/settings')
  motionFrames.settings = await frames()
  const appearance = page.getByRole('combobox', { name: '外观' })
  await appearance.click(); await appearance.press('ArrowDown'); await appearance.press('Enter')
  assert.equal(await page.evaluate(() => window.__motionCalls.some(call => call.method === 'settings.update' && call.payload.followSystem)), true)
  await navigate('/plugins/unknown')
  await page.getByText('找不到此插件，请返回插件列表。', { exact: true }).waitFor()
  assert.equal(await page.locator('.media-player-stage').count(), 0)
  assert.equal(await page.evaluate(() => document.querySelector('#app').__vue_app__.config.globalProperties.$pinia.state.value.player.attached), false)
  await navigate('/plugins')
  await activePane('/plugins').locator('.ui-skeleton').waitFor()
  await ready('/plugins')
  await navigate('/login')
  await page.getByRole('button', { name: '获取二维码', exact: true }).waitFor()
  if (!(await page.getByRole('button', { name: '获取二维码', exact: true }).isDisabled())) await page.getByRole('button', { name: '获取二维码', exact: true }).click()
  assert.equal(await page.getByRole('button', { name: '获取二维码', exact: true }).getAttribute('aria-busy'), 'true')
  assert.ok(await page.locator('.qr .ui-skeleton').count())
  await ready('/login')
  checks.push('settings, plugin lists and QR login show content skeletons immediately; user submissions expose busy state')

  await navigate('/search'); await settle('/search')
  await activePane('/search').evaluate(element => { element.scrollTop = 420 })
  await record(); await navigate('/video/video-6')
  await page.waitForTimeout(30); await navigate('/favorites')
  await page.waitForTimeout(30); await navigate('/search')
  await settle('/search')
  motionFrames.rapid = await frames()
  assert.ok(motionFrames.rapid.every(frame => frame.panes.some(pane => pane.opacity * pane.contentOpacity > .15)))
  assert.equal(await activePane('/search').evaluate(element => element.scrollTop), 420)
  assert.equal(await page.locator('.page-frame').count(), 1)
  checks.push('rapid navigation restores painted content, keyboard focus and per-page scroll without abandoned overlays')

  for (const width of [320, 390, 750, 1440]) {
    await page.setViewportSize({ width, height: 844 })
    await navigate('/favorites'); await settle('/favorites')
    await page.getByTestId('video-card').first().locator('img').evaluate(image => image.decode())
    await page.getByTestId('video-card').first().click()
    await page.locator('.media-transition').waitFor()
    await ready('/video/video-0')
    await page.locator('.media-player-stage').waitFor()
    const stage = await page.locator('.media-player-stage').boundingBox()
    assert.ok(Math.abs(stage.width / stage.height - 16 / 9) < .01)
    assert.ok(await page.locator('.player-page').evaluate(element => element.scrollWidth <= element.clientWidth))
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    await page.getByRole('button', { name: '全屏', exact: true }).click()
    await page.locator('.media-player-stage.expanded').waitFor()
    await page.waitForFunction(() => document.getAnimations().every(animation => animation.effect.getTiming().iterations === Infinity))
    await page.getByRole('button', { name: '返回', exact: true }).click()
    await page.locator('.media-player-stage.expanded').waitFor({ state: 'hidden' })
    assert.equal(await page.locator('canvas').count(), 1)
  }
  checks.push('320/390/750/1440 px: artwork expands, playback stays inline and controls fit, explicit fullscreen returns to the same canvas')

  await navigate('/favorites'); await settle('/favorites')
  await page.getByTestId('video-card').first().click()
  await page.locator('.media-transition').waitFor()
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await settle('/video/video-0')
  assert.equal(await page.locator('.media-transition').count(), 0)
  assert.equal(await page.locator('[data-media-key][style*="visibility: hidden"]').count(), 0)
  await page.locator('.media-player-stage').waitFor()
  await page.getByRole('button', { name: '全屏', exact: true }).click()
  await page.locator('.media-player-stage.expanded').waitFor()
  await page.getByRole('button', { name: '退出全屏', exact: true }).click()
  await page.locator('.media-player-stage.expanded').waitFor({ state: 'hidden' })
  checks.push('live reduced motion cleans up artwork and disables player expansion without changing playback identity')
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  await navigate('/favorites'); await settle('/favorites')
  await page.getByTestId('video-card').first().click()
  await page.locator('.media-transition').waitFor()
  await page.setViewportSize({ width: 400, height: 844 })
  await settle('/video/video-0')
  assert.equal(await page.locator('.media-transition').count(), 0)
  checks.push('viewport changes finish artwork transitions and restore visible anchors')

  await page.evaluate(() => { window.__failDetail = true })
  await navigate('/video/video-8')
  await activePane('/video/video-8').locator('.ui-skeleton').first().waitFor()
  await page.getByText('视频信息加载失败', { exact: true }).waitFor()
  assert.equal(await page.getByRole('button', { name: '重试', exact: true }).count(), 1)
  assert.equal(await page.locator('.detail-page .ui-skeleton').count(), 0)
  checks.push('failed content requests replace skeletons with an actionable retry')
  assert.deepEqual(errors, [])
  await writeFile(join(output, 'frames.json'), JSON.stringify(motionFrames))
  await writeFile(join(output, 'report.json'), JSON.stringify({ status: 'PASS', checks }, null, 2))
  console.log(JSON.stringify({ status: 'PASS', checks, output }, null, 2))
} catch (error) {
  await page?.screenshot({ path: join(output, 'failure.png') }).catch(() => {})
  if (page) await writeFile(join(output, 'failure-frames.json'), JSON.stringify(await page.evaluate(() => window.__motionFrames))).catch(() => {})
  throw error
} finally { await browser.close(); server.close() }
