import assert from 'node:assert/strict'
import { auditRenderedBoxModel } from './box-model.mjs'
import { createServer } from 'node:http'
import { createRequire } from 'node:module'
import { execFileSync } from 'node:child_process'
import { readFile, writeFile, mkdir, copyFile } from 'node:fs/promises'
import { extname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../', import.meta.url))
const require = createRequire(join(root, 'apps/desktop/package.json'))
const { _electron, chromium } = require('playwright')
const options = Object.fromEntries(process.argv.slice(2).map(argument => { const equal = argument.indexOf('='); return [argument.slice(2, equal), argument.slice(equal + 1)] }))
const android = options.platform === 'android'
const pluginVersion = JSON.parse(await readFile(join(root, 'plugins/separation/plugin.json'), 'utf8')).version
if (android && (!options.serial || !options.package?.endsWith('.uiacceptance') || !options.cdp)) throw Error('Android acceptance requires exact --serial, --package and --cdp')
const output = resolve(options.output ?? join(root, 'artifacts/ui-acceptance/2026-11-01', android ? 'android' : 'desktop'))
await mkdir(output, { recursive: true })
const report = { platform: android ? 'Android Pad / real WebView' : 'Linux / real Electron', sourceMode: 'fixture with real local H.264/AAC media and native host', startedAt: new Date().toISOString(), status: 'RUNNING', cases: [], errors: [] }
const adb = (...args) => execFileSync('adb', ['-s', options.serial, ...args], { encoding: 'utf8', maxBuffer: 8 * 1024 * 1024 })
let app, browser, page, server, mediaEntryPath
const save = () => writeFile(join(output, 'report.json'), JSON.stringify(report, null, 2) + '\n')
const delay = ms => new Promise(resolve => setTimeout(resolve, ms))
async function phase(name, action) { const start = Date.now(); await action(); const boxModel = await auditRenderedBoxModel(page); report.cases.push({ name, status: 'PASS', boxModel, durationMs: Date.now() - start }); await save(); console.log('PASS ' + name) }
async function request(method, payload = {}) { return page.evaluate(({ method, payload }) => window.miaoWeb.request(method, payload), { method, payload }) }
async function snapshot() { return request('player.snapshot') }
async function until(check, label, timeout = 120000) { const end = Date.now() + timeout; while (Date.now() < end) { const value = await snapshot(); if (value.state === 'error') throw Error(`${label}: ${value.error}`); if (check(value)) return value; await delay(100) } throw Error(label + ' timed out') }
async function navigate(path) { await page.evaluate(path => document.querySelector('#app').__vue_app__.config.globalProperties.$router.push(path), path); await page.waitForURL(url => url.hash === '#' + path) }
async function capture(name) {
  if (android) {
    // Playwright's page screenshot briefly rounds this device's fractional viewport.
    // Capture without overriding device metrics so the stability audit measures UI behavior.
    const session = await page.context().newCDPSession(page)
    try {
      const screenshot = await session.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false, fromSurface: true })
      await writeFile(join(output, name + '-web.png'), Buffer.from(screenshot.data, 'base64'))
    } finally { await session.detach() }
    await writeFile(join(output, name + '-device.png'), execFileSync('adb', ['-s', options.serial, 'exec-out', 'screencap', '-p'], { maxBuffer: 32 * 1024 * 1024 }))
  } else await page.screenshot({ path: join(output, name + '-web.png') })
}
async function nativeWindow(name) {
  if (!android) return app.evaluate(({ BrowserWindow }) => { const window = BrowserWindow.getAllWindows()[0]; return { fullscreen: window.isFullScreen(), bounds: window.getBounds(), title: window.getTitle(), visible: window.isVisible() } })
  const dump = adb('shell', 'dumpsys', 'window', 'windows')
  const own = dump.split(/\n(?=\s*Window #)/).find(block => block.split('\n')[0].includes(options.package + '/') && block.includes('mAttrs=')) ?? dump.split('\n').filter(line => line.includes(options.package)).join('\n')
  await writeFile(join(output, name + '-native-window.txt'), own)
  return { windowDump: name + '-native-window.txt', visible: own.includes('isOnScreen=true') || own.includes('mHasSurface=true'), statusBarHidden: /ITYPE_STATUS_BAR: invisible/.test(own), navigationBarHidden: /ITYPE_NAVIGATION_BAR: invisible/.test(own) }
}
async function dismissInputMethod() {
  if (!android || !/mInputShown=true/.test(adb('shell', 'dumpsys', 'input_method'))) return
  adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
  await page.waitForFunction(() => !visualViewport.offsetTop)
  await delay(400)
}
async function openSidebar() { const button = page.getByRole('button', { name: '插件列表', exact: true }); await page.mouse.move(20, 20); await button.focus(); await button.click(); await page.getByRole('dialog', { name: '播放器插件', exact: true }).waitFor() }
try {
  if (android) {
    browser = await chromium.connectOverCDP(options.cdp)
    page = browser.contexts().flatMap(context => context.pages()).find(candidate => /index\.html|39177/.test(candidate.url()))
    if (!page) throw Error('Acceptance WebView page missing')
    report.device = { serial: options.serial, package: options.package, model: adb('shell', 'getprop', 'ro.product.model').trim(), android: adb('shell', 'getprop', 'ro.build.version.release').trim() }
  } else {
    const data = join(output, 'native-data'); await mkdir(data, { recursive: true }); await mkdir(join(output, 'electron-user-data'), { recursive: true })
    await copyFile(join(root, 'artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4'), join(data, 'fixture-media.mp4'))
    server = createServer(async (request, response) => { try { const path = new URL(request.url, 'http://localhost').pathname; const file = join(root, 'apps/web/dist', path === '/' ? 'index.html' : path); response.setHeader('Content-Type', ({ '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml' })[extname(file)] ?? 'application/octet-stream'); response.end(await readFile(file)) } catch { response.statusCode = 404; response.end() } })
    await new Promise(resolve => server.listen(0, '127.0.0.1', resolve))
    app = await _electron.launch({ executablePath: require('electron'), args: ['--no-sandbox', join(root, 'apps/desktop')], cwd: root, env: { ...process.env, MIAOBB_WEB_URL: `http://127.0.0.1:${server.address().port}/index.html#/search`, MIAOBB_NATIVE_SIDECAR: join(root, 'target/debug/miaobb-native-host'), MIAOBB_SOURCE_MODE: 'fixture', MIAOBB_DATA_DIR: data, MIAOBB_USER_DATA_DIR: join(output, 'electron-user-data') }, timeout: 60000 })
    page = await app.firstWindow()
    report.identity = await app.evaluate(({ app }) => ({ name: app.getName(), userData: app.getPath('userData') }))
    assert.equal(report.identity.name, 'MiaoMusic'); assert.equal(report.identity.userData, join(output, 'electron-user-data'))
  }
  page.setDefaultTimeout(20000)
  page.on('pageerror', error => report.errors.push(error.message))
  await page.waitForFunction(() => Boolean(window.miaoWeb && document.querySelector('[data-testid="app-ready"]')))
  await phase('MiaoMusic identity and current Web build', async () => {
    assert.equal(await page.title(), 'MiaoMusic')
    report.build = await page.evaluate(() => fetch('./build-provenance.json', { cache: 'no-store' }).then(response => response.json()))
    assert.equal(report.build.product, 'MiaoMusic')
    const current = JSON.parse(await readFile(join(root, 'apps/web/dist/build-provenance.json'), 'utf8'))
    assert.equal(report.build.sourceRevision, current.sourceRevision)
    if (android) { const installed = adb('shell', 'dumpsys', 'package', options.package); assert.ok(installed.includes('versionName=0.1.0')) }
    report.initialWindow = await nativeWindow('initial'); if (android) { assert.equal(report.initialWindow.statusBarHidden, true); assert.equal(report.initialWindow.navigationBarHidden, true) }
  })
  await phase('native storage and common form/select controls', async () => {
    await navigate('/favorites')
    await page.getByRole('button', { name: '新建子收藏夹', exact: true }).click()
    const folderName = 'UI 验收 ' + Date.now(); await page.getByRole('textbox', { name: '收藏夹名称', exact: true }).fill(folderName); await dismissInputMethod()
    await page.getByRole('button', { name: '创建', exact: true }).click()
    await page.getByRole('dialog').waitFor({ state: 'hidden' })
    const select = page.getByRole('combobox', { name: '选择收藏夹', exact: true })
    await select.click(); await page.getByRole('option', { name: new RegExp(folderName), exact: false }).click()
    assert.ok((await select.innerText()).includes('UI 验收'))
    await navigate('/settings')
    const appearance = page.getByRole('combobox', { name: '外观', exact: true })
    await appearance.click(); await page.getByRole('option', { name: '跟随系统', exact: true }).click()
    await page.waitForFunction(() => document.documentElement.dataset.appearance === 'system')
    await page.emulateMedia({ colorScheme: 'dark' }); await delay(150)
    assert.equal(await page.locator('body').evaluate(element => getComputedStyle(element).color), 'rgb(237, 237, 237)')
    await capture('settings-dark')
    await page.emulateMedia({ colorScheme: 'light' })
  })
  await phase('search, detail and actual local media playback', async () => {
    await navigate('/search'); await page.getByRole('searchbox', { name: '搜索关键词' }).fill('现场'); await dismissInputMethod()
    await page.getByRole('button', { name: '搜索', exact: true }).click(); await page.getByTestId('video-card').first().click()
    await page.waitForURL(url => url.hash.startsWith('#/video/'))
    mediaEntryPath = await page.evaluate(() => location.hash.slice(1))
    await request('player.volume', { volume: 0 })
    assert.equal(await page.getByRole('button', { name: '立即播放', exact: true }).count(), 0)
    await until(value => value.state === 'playing' && value.positionMs > 400 && value.renderedFrames > 2 && value.audioFramesSubmitted > 0, 'automatic real media playback')
    await page.locator('[data-player-media][data-frame-ready="true"]').waitFor()
    await page.waitForFunction(() => getComputedStyle(document.querySelector('.video-poster')).opacity === '0')
    const pixels = await page.locator('[data-player-media] canvas').evaluate(canvas => { const image = canvas.getContext('2d').getImageData(0, 0, canvas.width, canvas.height).data; let nonBlack = 0; for (let index = 0; index < image.length; index += 400) if (image[index] + image[index + 1] + image[index + 2] > 40) nonBlack++; window.__acceptanceCanvas = canvas; return { width: canvas.width, height: canvas.height, nonBlack } })
    assert.ok(pixels.nonBlack > 10); report.media = { pixels, snapshot: await snapshot() }
    const inline = await page.locator('.media-player-stage').boundingBox()
    const coverSlot = await page.locator('.media-player-slot').boundingBox()
    assert.ok(Math.abs(inline.x - coverSlot.x) < .1 && Math.abs(inline.y - coverSlot.y) < .1 && Math.abs(inline.width - coverSlot.width) < .1 && Math.abs(inline.height - coverSlot.height) < .1)
    assert.ok(inline.width < (await page.evaluate(() => innerWidth)))
    assert.ok(Math.abs(inline.width / inline.height - 16 / 9) < .01)
    assert.equal(await page.evaluate(() => location.hash.slice(1)), mediaEntryPath)
    assert.equal(await page.locator('.media-player-stage.expanded').count(), 0)
    if (!android) assert.equal((await nativeWindow('inline')).fullscreen, report.initialWindow.fullscreen)
    report.inline = inline
    await capture('player-inline')
  })
  await phase('only the fullscreen button expands the existing inline player without H5 fullscreen', async () => {
    await page.mouse.move(20,20)
    await page.getByRole('button', { name: '全屏', exact: true }).click()
    await page.waitForFunction(() => document.querySelector('.media-player-stage.expanded') && document.getAnimations().every(animation => animation.effect.getTiming().iterations === Infinity))
    assert.equal(await page.evaluate(() => document.querySelector('[data-player-media] canvas') === window.__acceptanceCanvas), true)
    assert.equal(await page.evaluate(() => document.fullscreenElement === null), true)
    const dimensions = await page.locator('.player-page').evaluate(element => { const box = element.getBoundingClientRect(); return { x: box.x, y: box.y, width: box.width, height: box.height, viewportWidth: visualViewport?.width ?? innerWidth, viewportHeight: visualViewport?.height ?? innerHeight } })
    assert.equal(dimensions.x, 0); assert.equal(dimensions.y, 0); assert.ok(Math.abs(dimensions.width - dimensions.viewportWidth) < .5, 'player width must match the fractional viewport'); assert.ok(Math.abs(dimensions.height - dimensions.viewportHeight) < .5, 'player height must match the fractional viewport')
    report.fullscreen = { dimensions, native: await nativeWindow('fullscreen') }; assert.equal(await page.locator('html').evaluate(element => getComputedStyle(element).backgroundColor), 'rgb(0, 0, 0)')
    if (!android) { await page.waitForFunction(() => Boolean(document.querySelector('[aria-label="退出全屏"]'))); assert.equal((await nativeWindow('fullscreen')).fullscreen, true) } else { assert.equal(report.fullscreen.native.statusBarHidden, true); assert.equal(report.fullscreen.native.navigationBarHidden, true) }
  })
  await phase('timeline colors at 10/50/90 percent and playback controls', async () => {
    await request('player.pause'); await delay(200)
    const duration = (await snapshot()).durationMs
    for (const percentage of [10, 50, 90]) {
      await request('player.seek', { positionMs: duration * percentage / 100 })
      await page.waitForFunction(expected => Math.abs(parseFloat(document.querySelector('.timeline').style.getPropertyValue('--played')) - expected) < .2, percentage)
      assert.equal(await page.locator('.timeline-fill').evaluate(element => getComputedStyle(element).width), await page.locator('.timeline-track').evaluate(element => getComputedStyle(element).width))
      await capture('timeline-' + percentage)
    }
    await request('player.seek', { positionMs: 2000 }); await request('player.play'); await until(value => value.state === 'playing' && value.positionMs > 2300, 'resume')
    for (const label of ['分辨率', '音轨质量', '播放速度']) {
      await page.mouse.move(20, 20); const control = page.getByRole('button', { name: label, exact: true }); if (await control.isDisabled()) { assert.equal(label, '音轨质量', 'only unavailable progressive-source audio quality may be disabled'); report.audioQuality = 'not selectable for the progressive fixture source'; continue }; await control.click()
      assert.ok(await page.getByRole('option').count())
      if (label === '播放速度') { await page.getByRole('option', { name: '1.5×', exact: true }).click(); await until(value => value.rate === 1.5, 'rate change') }
      await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' })
    }
    await request('player.rate', { rate: 1 })
  })
  await phase('real plugin package installation and sidebar navigation stability', async () => {
    const source = join(root, `target/plugins/web/org.miaobb.separation-${pluginVersion}-web.mbplugin`)
    const path = android ? `/data/user/0/${options.package}/files/ui-acceptance.mbplugin` : source
    if ((await request('plugins.list')).items.some(item => item.manifest.id === 'org.miaobb.separation')) await request('plugins.uninstall', { id: 'org.miaobb.separation' })
    await request('plugins.import', { path })
    const plugin = (await request('plugins.list')).items.find(item => item.manifest.id === 'org.miaobb.separation')
    assert.equal(plugin.manifest.version, pluginVersion); report.pluginVersion = pluginVersion
    await request('plugins.setEnabled', { id: 'org.miaobb.separation', enabled: true })
    const before = await snapshot()
    await page.evaluate(() => { window.__acceptanceFrames = []; window.__acceptanceViewportFrames = []; window.__acceptanceRecording = true; const tick = () => { if (!window.__acceptanceRecording) return; const root = document.querySelector('.player-page'), box = document.querySelector('[data-player-media]').getBoundingClientRect(); window.__acceptanceFrames.push([box.x, box.y, box.width, box.height, root.scrollLeft, root.scrollTop, scrollX, scrollY]); window.__acceptanceViewportFrames.push({ width: visualViewport.width, height: visualViewport.height, scale: visualViewport.scale, devicePixelRatio, path: location.hash, active: document.activeElement?.tagName }); requestAnimationFrame(tick) }; requestAnimationFrame(tick) })
    await openSidebar(); await page.getByRole('link', { name: '人声分离', exact: true }).click()
    const frame = page.frameLocator('iframe[title="人声分离"]')
    await frame.getByRole('switch', { name: '人声分离', exact: true }).waitFor(); await delay(600)
    const after = await snapshot(); assert.equal(after.epoch, before.epoch); assert.ok(after.positionMs > before.positionMs)
    assert.equal(await page.evaluate(() => document.querySelector('[data-player-media] canvas') === window.__acceptanceCanvas), true)
    assert.equal(await frame.locator('body').evaluate(element => getComputedStyle(element).backgroundColor), 'rgba(0, 0, 0, 0)')
    assert.equal(await frame.locator('body').evaluate(element => getComputedStyle(element).color), 'rgb(245, 245, 245)')
    report.pluginPlaybackBoxModel = await auditRenderedBoxModel(page)
    assert.equal(report.pluginPlaybackBoxModel.documents, 2)
    await capture('plugin-secondary')
    if (android) adb('shell', 'input', 'keyevent', 'KEYCODE_BACK')
    else await page.getByRole('button', { name: '返回插件列表', exact: true }).click()
    await page.waitForURL(url => url.hash === '#' + mediaEntryPath)
    assert.equal(await page.getByRole('link', { name: '人声分离', exact: true }).evaluate(element => document.activeElement === element), true)
    await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' })
    const frames = await page.evaluate(() => { window.__acceptanceRecording = false; return window.__acceptanceFrames })
    await writeFile(join(output, 'sidebar-frames.json'), JSON.stringify({ frames, viewport: await page.evaluate(() => window.__acceptanceViewportFrames) }, null, 2))
    assert.ok(frames.length > 2); assert.ok(frames.every(frame => frame[0] === 0 && frame[1] === 0 && frame.slice(4).every(value => value === 0)))
    assert.equal(new Set(frames.map(frame => JSON.stringify(frame.slice(2, 4)))).size, 1)
    report.sidebarFrames = frames.length
  })
  await phase('plugin generic controls and effects retain parameter updates', async () => {
    await request('player.pause'); await request('player.seek', { positionMs: 1000 }); await request('player.play')
    await openSidebar(); await page.getByRole('link', { name: '人声分离', exact: true }).click()
    const frame = page.frameLocator('iframe[title="人声分离"]')
    await frame.getByRole('switch', { name: '人声分离', exact: true }).check()
    await until(value => value.state === 'playing' && value.nodes.some(node => node.pluginId === 'org.miaobb.separation'), 'separation playback', 180000)
    const epoch = (await snapshot()).epoch
    const slider = frame.getByRole('slider', { name: '人声比例', exact: true })
    await slider.focus(); await slider.press('Home'); await delay(250)
    await page.waitForFunction(async () => (await window.miaoWeb.request('player.getGraph')).nodes.find(node => node.pluginId === 'org.miaobb.separation')?.parameters[0] === 0)
    assert.equal((await snapshot()).epoch, epoch)
    await frame.getByRole('button', { name: '伴奏', exact: true }).click(); await delay(250)
    const node = (await request('player.getGraph')).nodes.find(node => node.pluginId === 'org.miaobb.separation')
    assert.equal(node.parameters[0], 0); assert.equal(node.parameters[1], 1)
    await frame.getByRole('button', { name: '离线处理', exact: true }).click(); await frame.getByRole('button', { name: '分离当前视频', exact: true }).waitFor()
    report.pluginControlsBoxModel = await auditRenderedBoxModel(page)
    assert.equal(report.pluginControlsBoxModel.documents, 2)
    await capture('plugin-controls')
    await frame.getByRole('switch', { name: '人声分离', exact: true }).uncheck(); await until(value => !value.nodes.some(node => node.pluginId === 'org.miaobb.separation'), 'disable effect')
    await page.getByRole('button', { name: '返回插件列表', exact: true }).click(); await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' })
  })
  await phase(android ? 'exit preserves app-wide immersive mode, plugin settings share the UI library' : 'exit restores native window, plugin settings share the UI library', async () => {
    await page.mouse.move(20, 20); await page.getByRole('button', { name: '返回', exact: true }).click()
    await page.waitForURL(url => url.hash.startsWith('#/video/')); await delay(300)
    await page.locator('.media-player-stage.expanded').waitFor({ state: 'hidden' })
    assert.equal(await page.evaluate(() => document.querySelector('[data-player-media] canvas') === window.__acceptanceCanvas), true)
    const restored = await page.locator('.media-player-stage').boundingBox()
    assert.ok(Math.abs(restored.width - report.inline.width) < 1 && Math.abs(restored.height - report.inline.height) < 1)
    report.restoredWindow = await nativeWindow('restored')
    if (!android) assert.equal(report.restoredWindow.fullscreen, report.initialWindow.fullscreen)
    else { assert.equal(report.restoredWindow.statusBarHidden, report.initialWindow.statusBarHidden); assert.equal(report.restoredWindow.navigationBarHidden, report.initialWindow.navigationBarHidden) }
    assert.equal(await page.evaluate(() => document.fullscreenElement === null), true)
    await navigate('/plugins/org.miaobb.separation')
    const frame = page.frameLocator('iframe[title="人声分离"]'), model = frame.getByRole('combobox', { name: '分离模型', exact: true })
    await model.waitFor(); await model.click(); assert.ok(await frame.getByRole('option').count()); await model.press('Escape')
    assert.ok((await model.innerText()).includes('UVR Karaoke Fast'))
    await capture('plugin-settings')
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' }); await delay(150)
    assert.equal(await frame.locator('html').evaluate(element => getComputedStyle(element).getPropertyValue('--motion-duration').trim()), '0s')
    await capture('plugin-settings-reduced-motion')
  })
  if (!android) await phase('pre-existing native fullscreen is preserved on exit', async () => {
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setFullScreen(true))
    for (let attempt = 0; attempt < 30 && !(await nativeWindow('preexisting')).fullscreen; attempt++) await delay(100)
    assert.equal((await nativeWindow('preexisting')).fullscreen, true)
    await navigate('/search'); await page.getByRole('searchbox', { name: '搜索关键词' }).fill('现场'); await dismissInputMethod()
    await page.getByRole('button', { name: '搜索', exact: true }).click(); await page.getByTestId('video-card').first().click()
    assert.equal(await page.getByRole('button', { name: '立即播放', exact: true }).count(), 0)
    await until(value => value.state === 'playing', 'playback from existing fullscreen')
    await page.getByRole('button', { name: '全屏', exact: true }).click()
    await page.locator('.media-player-stage.expanded').waitFor()
    assert.equal(await page.evaluate(() => document.fullscreenElement === null), true)
    await page.mouse.move(20,20); await page.getByRole('button', { name: '返回', exact: true }).click()
    await page.waitForURL(url => url.hash.startsWith('#/video/')); await delay(300)
    assert.equal((await nativeWindow('preexisting-restored')).fullscreen, true)
    await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setFullScreen(false))
  })
  assert.deepEqual(report.errors, [])
  report.status = 'PASS'; report.completedAt = new Date().toISOString(); await save()
  console.log(JSON.stringify({ status: report.status, platform: report.platform, cases: report.cases.length, output }, null, 2))
} catch (error) {
  report.status = 'FAIL'; report.failure = error.stack ?? String(error); await save()
  if (page) { await capture('failure').catch(() => {}); await writeFile(join(output, 'failure-state.json'), JSON.stringify(await page.evaluate(() => ({ url: location.href, text: document.body.innerText, fullscreen: Boolean(document.fullscreenElement) })).catch(() => null), null, 2)) }
  throw error
} finally {
  if (android) await browser?.close()
  else await app?.close()
  if (server) await new Promise(resolve => server.close(resolve))
}
