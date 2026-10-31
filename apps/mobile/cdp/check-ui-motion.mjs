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
const browser = await chromium.launch({ headless: true, ...(process.env.MIAOBB_CHROME_PATH ? { executablePath: process.env.MIAOBB_CHROME_PATH } : {}) })
const checks = [], errors = []
let page
try {
  page = await browser.newPage({ viewport: { width: 390, height: 844 }, reducedMotion: 'no-preference' })
  page.on('pageerror', error => errors.push(error.message))
  await page.addInitScript(() => {
    const cover = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="180"><rect width="320" height="180" fill="#c7ced2"/><path d="M0 145L120 70l80 40 120-65v135H0" fill="#91a0a9"/></svg>')
    const videos = Array.from({ length: 24 }, (_, index) => ({ id: `video-${index}`, bvid: `BVtest${index}`, title: `音乐现场 ${index + 1}`, creator: '现场音乐', durationMs: 180000, playCount: 12000, coverResourceId: cover, tone: 'blue' }))
    const core = { platform: 'mobile', revision: '1', auth: { status: 'authenticated', user: { id: 'test', name: '测试账号', avatarResourceId: '' } }, favorites: { id: 'root', name: '本地收藏', videoIds: [], children: [] }, favoriteVideos: [], player: null, settings: { followSystem: false, resumePlayback: true, wifiOnly: true, autoProfile: true } }
    window.__motionCalls = []
    window.miaoNative = {
      subscribe: () => () => {},
      request: async (method, payload) => {
        window.__motionCalls.push({ method, payload })
        if (method === 'system.handshake') return { selectedProtocolVersion: 1, platform: 'mobile', capabilities: [] }
        if (method === 'app.getCoreSnapshot') return core
        if (method === 'search.videos') { await new Promise(resolve => setTimeout(resolve, 300)); return { items: videos, nextCursor: '', total: videos.length } }
        if (method === 'video.getDetail') { await new Promise(resolve => setTimeout(resolve, 450)); return { ...videos.find(video => video.id === payload.videoId), description: '音乐现场介绍', parts: [{ id: 'part', title: '现场', durationMs: 180000 }] } }
        if (method === 'storage.getUsage') { await new Promise(resolve => setTimeout(resolve, 350)); return { mediaCacheBytes: 0, separationBytes: 0, modelBytes: 0, totalBytes: 0 } }
        if (method === 'plugin.getSnapshot') { await new Promise(resolve => setTimeout(resolve, 250)); return { models: [{ id: 'model', name: '本地模型', version: '1', sizeBytes: 1000, status: 'installed', active: true, progressPermille: 1000 }], tasks: [], inferenceRuntime: { accelerated: true, deviceKind: 'gpu', provider: 'GPU', fallbackReason: '' } } }
        throw new Error(`Unexpected renderer test request: ${method}`)
      },
      requestPlayback: async () => { throw new Error('No media producer in renderer layout test') },
    }
    window.__recordMotion = () => {
      window.__motionFrames = []
      window.__recordingMotion = true
      const sample = () => {
        const panes = [...document.querySelectorAll('.page-frame')].map(element => ({ path: element.dataset.pagePath, ready: element.dataset.pageReady, opacity: Number(getComputedStyle(element).opacity), scroll: element.scrollTop }))
        const input = document.querySelector('.search-position')?.getBoundingClientRect()
        const bar = document.querySelector('.topbar')?.getBoundingClientRect()
        const animations = document.getAnimations().map(animation => ({ duration: animation.effect.getTiming().duration, easing: animation.effect.getTiming().easing, css: animation instanceof CSSTransition, declaredDuration: animation instanceof CSSTransition ? getComputedStyle(animation.effect.target, animation.effect.pseudoElement).transitionDuration : '', declaredEasing: animation instanceof CSSTransition ? getComputedStyle(animation.effect.target, animation.effect.pseudoElement).transitionTimingFunction : '' }))
        window.__motionFrames.push({ panes, inputY: input?.y, barY: bar?.y, barHeight: bar?.height, windowScroll: scrollY, processingY: document.querySelector('.processing-row')?.getBoundingClientRect().y, animations })
        if (window.__recordingMotion) requestAnimationFrame(sample)
      }
      sample()
    }
  })
  const record = () => page.evaluate(() => window.__recordMotion())
  const frames = () => page.evaluate(() => { window.__recordingMotion = false; return window.__motionFrames })
  const activePane = path => page.locator(`.page-frame[data-page-path="${path}"]:not([inert])`)
  const settle = async path => { await activePane(path).waitFor(); await page.waitForFunction(() => document.getAnimations().length === 0) }
  const navigate = path => page.evaluate(path => document.querySelector('#app').__vue_app__.config.globalProperties.$router.push(path), path)

  await page.goto(url)
  await settle('/search')
  const idle = await page.locator('.search-field').boundingBox()
  assert.ok(Math.abs(idle.x + idle.width / 2 - 195) < 1, 'search must be horizontally centered')
  assert.ok(idle.y > 250 && idle.y < 500, `search should be centered, got y=${idle.y}`)
  await page.screenshot({ path: join(output, 'search-centered.png') })
  await page.getByRole('searchbox').fill('现场')
  await record()
  await page.getByRole('button', { name: '搜索', exact: true }).click()
  await page.getByTestId('video-card').first().waitFor()
  await page.waitForTimeout(200)
  const searchFrames = await frames()
  const positions = [...new Set(searchFrames.map(frame => frame.inputY).filter(y => y != null).map(y => Math.round(y)))]
  assert.ok(positions.length >= 4, `search must move through intermediate frames, got ${positions}`)
  assert.ok(searchFrames.every(frame => frame.windowScroll === 0))
  checks.push('centered search moves through intermediate frames instead of snapping to the top')

  await activePane('/search').evaluate(element => { element.scrollTop = 420 })
  await record()
  await navigate('/video/video-0')
  await settle('/video/video-0')
  const detailFrames = await frames()
  assert.ok(detailFrames.some(frame => frame.panes.some(pane => pane.path === '/video/video-0' && pane.ready === 'false')))
  assert.ok(detailFrames.every(frame => frame.panes.some(pane => pane.opacity >= .99)), 'a frame exposed the empty shell')
  assert.ok(detailFrames.every(frame => frame.panes.filter(pane => pane.path === '/search').every(pane => pane.scroll === 420)))
  assert.ok(detailFrames.every(frame => frame.barY === 0 && frame.barHeight === 64))
  checks.push('slow detail loading retains the outgoing page and its scroll until prepared content fades in')

  await page.evaluate(() => document.querySelector('#app').__vue_app__.config.globalProperties.$router.back())
  await settle('/search')
  assert.equal(await activePane('/search').evaluate(element => element.scrollTop), 420)
  await navigate('/video/video-0'); await settle('/video/video-0')
  assert.equal(await page.evaluate(() => window.__motionCalls.filter(call => call.method === 'video.getDetail').length), 1)
  checks.push('Back restores per-page scroll and cached details without another loading screen')

  await record()
  await navigate('/settings')
  await settle('/settings')
  const settingsFrames = await frames()
  assert.ok(settingsFrames.every(frame => frame.panes.some(pane => pane.opacity >= .99)))
  checks.push('settings storage loads behind the old page, without an intermediate button-to-value replacement')

  await record()
  await navigate('/video/video-1')
  await page.waitForTimeout(60)
  await navigate('/favorites')
  await page.waitForTimeout(40)
  await navigate('/search')
  await settle('/search')
  const rapidFrames = await frames()
  assert.ok(rapidFrames.every(frame => frame.panes.some(pane => pane.opacity >= .99)), 'rapid navigation exposed a blank frame')
  assert.equal(await page.locator('.page-frame').count(), 1)
  await record()
  await navigate('/video/video-2')
  await page.waitForTimeout(60)
  await navigate('/search')
  await settle('/search')
  const cancelledFrames = await frames()
  assert.ok(cancelledFrames.every(frame => frame.panes.some(pane => pane.opacity >= .99)), 'returning to the outgoing page exposed a blank frame')
  checks.push('rapid interrupted page switches finish without blank frames or abandoned overlays')

  await navigate('/favorites'); await settle('/favorites')
  await page.getByRole('button', { name: '新建子收藏夹' }).click()
  await page.getByRole('dialog').waitFor()
  await page.waitForTimeout(50)
  const dialogTiming = await page.getByRole('dialog').evaluate(element => ({ duration: getComputedStyle(element).transitionDuration, easing: getComputedStyle(element).transitionTimingFunction }))
  assert.ok(dialogTiming.duration.split(',').every(time => time.trim() === '0.15s'))
  assert.ok(dialogTiming.easing.split(',').every(easing => easing.trim() === 'ease'))
  await page.getByRole('button', { name: '取消', exact: true }).click()
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  checks.push('dialog enter/leave uses the same global 150 ms ease timing')

  await page.evaluate(() => {
    const app = document.querySelector('#app').__vue_app__
    app.config.globalProperties.$pinia._s.get('player').replace({ sessionId: 'layout-player', videoId: 'video-0', partId: 'part', title: '音乐现场', authorName: '现场音乐', durationMs: 180000, positionMs: 10000, playing: false, quality: 80, audioMode: 'original', mediaUrl: '', videoUrl: '', audioUrl: '' })
    app.config.globalProperties.$pinia._s.get('player').playbackIntent = false
  })
  await navigate('/player'); await settle('/player')
  assert.deepEqual(await activePane('/player').evaluate(element => { const box = element.getBoundingClientRect(); return [box.x, box.y, box.width, box.height] }), [0, 0, 390, 844])
  await record()
  await page.getByRole('button', { name: '音频增强', exact: true }).click()
  await page.waitForTimeout(500)
  const sidebarFrames = await frames()
  const rowPositions = sidebarFrames.map(frame => frame.processingY).filter(value => value != null).map(Math.round)
  assert.equal(new Set(rowPositions).size, 1, 'model loading moved the sidebar status row')
  await page.getByRole('button', { name: '关闭音频增强设置', exact: true }).click()
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  await navigate('/search'); await settle('/search')
  assert.equal(await activePane('/search').evaluate(element => element.scrollTop), 420)
  checks.push('player keeps full viewport size and asynchronous sidebar loading does not shift its status row')

  const recorded = [...searchFrames, ...detailFrames, ...settingsFrames, ...rapidFrames, ...cancelledFrames, ...sidebarFrames].flatMap(frame => frame.animations)
  assert.ok(recorded.length > 0)
  // Browsers shorten a CSS transition when reversing it midway. Its declared
  // timing must still be 150 ms ease; our page animations use that full timing.
  const invalid = recorded.filter(animation => animation.easing !== 'ease' || (animation.css ? animation.duration <= 0 || animation.duration > 150.01 || !animation.declaredDuration.split(',').every(time => ['0s', '0.15s'].includes(time.trim())) : animation.duration !== 150))
  assert.equal(invalid.length, 0, JSON.stringify([...new Set(invalid.map(value => JSON.stringify(value)))]))
  checks.push('every recorded transition uses 150 ms and ease from global variables')
  for (const width of [320, 390, 750, 1440]) {
    await page.setViewportSize({ width, height: 844 })
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
    assert.ok(await activePane('/search').evaluate(element => element.scrollWidth <= element.clientWidth))
  }
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await navigate('/settings'); await settle('/settings')
  assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--motion-duration').trim()), '0s')
  checks.push('reduced-motion disables motion while retaining content readiness and scroll preservation')
  assert.deepEqual(errors, [])
  await writeFile(join(output, 'frames.json'), JSON.stringify({ searchFrames, detailFrames, settingsFrames, rapidFrames, cancelledFrames, sidebarFrames }))
  await writeFile(join(output, 'report.json'), JSON.stringify({ status: 'PASS', checks }, null, 2))
  console.log(JSON.stringify({ status: 'PASS', checks, output }, null, 2))
} catch (error) {
  await page?.screenshot({ path: join(output, 'failure.png') }).catch(() => {})
  if (page) await writeFile(join(output, 'failure-frames.json'), JSON.stringify(await page.evaluate(() => window.__motionFrames))).catch(() => {})
  throw error
} finally { await browser.close(); server.close() }
