import { execFileSync } from 'node:child_process'
import { _electron as electron } from 'playwright'
import { mkdtemp, mkdir, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import assert from 'node:assert/strict'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const output = join(root, 'artifacts/v2-ui')
await mkdir(output, { recursive: true })
const media = join(output, 'fixture.mp4')
const cover = join(output, 'fixture-cover.jpg')
execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=size=640x360:rate=24', '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000', '-t', '60', '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', '-c:a', 'aac', '-movflags', '+faststart', media])
execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', '-i', media, '-frames:v', '1', cover])
const data = await mkdtemp(join(tmpdir(), 'miaobb-v2-ui-'))
const app = await electron.launch({ args: [join(root, 'apps/desktop'), `--user-data-dir=${join(data, 'electron')}`], env: {
  ...process.env, MIAOBB_FIXTURE_MEDIA: media, MIAOBB_DATA_DIR: data, MIAOBB_SOURCE_MODE: 'fixture', MIAOBB_WINDOW_VISIBLE: 'false',
  MIAOBB_WEB_URL: 'http://127.0.0.1:4173/#/search',
}, timeout: 60000 })
const checks = []
try {
  const page = await app.firstWindow()
  // This fixture source uses a deliberately nonexistent remote cover URL.
  // Supply a deterministic test cover only in this isolated renderer test.
  await page.route('http://127.0.0.1:*/media/*', route => route.request().resourceType() === 'image' && !page.url().includes('/login') ? route.fulfill({ path: cover, contentType: 'image/jpeg' }) : route.continue())
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.getByTestId('app-ready').waitFor()
  assert.equal(await page.getByRole('link', { name: '插件', exact: true }).count(), 0)
  assert.equal(await page.getByRole('link', { name: '模型管理', exact: true }).count(), 0)
  await page.screenshot({ path: join(output, '01-search-empty-desktop.png') })
  checks.push('minimal navigation and empty search')

  await page.getByRole('link', { name: '收藏', exact: true }).click()
  await page.getByRole('button', { name: '新建子收藏夹' }).click()
  await page.getByRole('textbox', { name: '收藏夹名称' }).fill('V2 回归收藏')
  await page.getByRole('button', { name: '创建', exact: true }).click()
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  const option = page.getByRole('combobox', { name: '选择收藏夹' }).locator('option').filter({ hasText: 'V2 回归收藏' })
  const folderId = await option.getAttribute('value')
  assert.ok(folderId)
  await page.getByRole('combobox', { name: '选择收藏夹' }).selectOption(folderId)
  checks.push('create folder through modal and select without sidebar tree')

  await page.getByRole('link', { name: '搜索', exact: true }).click()
  await page.getByRole('searchbox', { name: '搜索关键词' }).fill('V2')
  await page.getByRole('button', { name: '搜索', exact: true }).click()
  await page.getByTestId('video-card').first().waitFor()
  await page.screenshot({ path: join(output, '02-search-results-desktop.png') })
  await page.setViewportSize({ width: 390, height: 844 })
  await page.screenshot({ path: join(output, '03-search-results-mobile.png') })
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth))
  await page.getByTestId('video-card').first().click()
  await page.getByRole('button', { name: '立即播放' }).waitFor()
  await page.screenshot({ path: join(output, '04-detail-mobile.png') })
  await page.getByRole('button', { name: '收藏', exact: true }).click()
  await page.getByRole('radio', { name: 'V2 回归收藏', exact: true }).check()
  await page.getByRole('button', { name: '确认收藏' }).click()
  await page.getByRole('dialog').waitFor({ state: 'hidden' })
  checks.push('mobile search and detail, real native favorite mutation')

  await page.getByRole('button', { name: '立即播放' }).click()
  await page.locator('[data-player-media]').waitFor()
  await page.waitForFunction(() => document.querySelector('video')?.currentTime > .1, undefined, { timeout: 30000 })
  assert.equal(await page.locator('.topbar').count(), 0)
  const box = await page.locator('.player-page').boundingBox()
  assert.ok(Math.abs(box.width - 390) < 1); assert.ok(Math.abs(box.height - 844) < 1) // Chromium device-scale rounding
  assert.equal(await page.getByRole('combobox', { name: '人声分离模型' }).count(), 0)
  await page.screenshot({ path: join(output, '05-player-mobile.png') })
  await page.getByRole('button', { name: '音频增强', exact: true }).click()
  await page.getByRole('combobox', { name: '人声分离模型' }).waitFor()
  assert.ok(await page.getByRole('dialog', { name: '音频增强设置' }).isVisible())
  await page.screenshot({ path: join(output, '06-enhancement-mobile.png') })
  await page.keyboard.press('Escape')
  assert.equal(await page.getByRole('combobox', { name: '人声分离模型' }).count(), 0)
  checks.push('fullscreen page, playable single video, lazy enhancement sidebar and Escape')

  await page.setViewportSize({ width: 1440, height: 900 })
  await page.mouse.move(800, 400)
  await page.screenshot({ path: join(output, '07-player-desktop.png') })
  await page.getByRole('button', { name: '音频增强', exact: true }).click()
  await page.getByRole('combobox', { name: '人声分离模型' }).waitFor()
  await page.screenshot({ path: join(output, '08-enhancement-desktop.png') })
  await page.getByRole('button', { name: '关闭音频增强设置' }).click()
  await page.getByRole('button', { name: '返回', exact: true }).click()
  await page.getByRole('link', { name: '收藏', exact: true }).click()
  await page.getByRole('combobox', { name: '选择收藏夹' }).selectOption(folderId)
  await page.getByTestId('video-card').waitFor()
  await page.screenshot({ path: join(output, '09-favorites-desktop.png') })
  await page.getByRole('link', { name: '设置', exact: true }).click()
  await page.getByRole('button', { name: '清理缓存', exact: true }).waitFor()
  await page.getByRole('combobox', { name: '外观' }).selectOption('light')
  await page.screenshot({ path: join(output, '10-settings-desktop.png') })
  await page.reload()
  assert.equal(await page.getByRole('combobox', { name: '外观' }).inputValue(), 'light')
  // Keep the QR visible for the screenshot before the fixture's instant approval.
  await page.clock.install({ time: new Date('2026-10-29T00:00:00Z') })
  await page.clock.pauseAt(new Date('2026-10-29T00:00:01Z'))
  // Fixture source begins authenticated; exercise logout before QR login.
  if (await page.getByRole('button', { name: '退出', exact: true }).count()) {
    await page.getByRole('button', { name: '退出', exact: true }).click()
  } else await page.getByRole('button', { name: '登录', exact: true }).click()
  await page.locator('.qr img').waitFor()
  await page.screenshot({ path: join(output, '11-login-desktop.png') })
  await page.clock.runFor(2000)
  await page.waitForURL('**/#/search')
  checks.push('saved favorites, persisted appearance, QR login')
  assert.deepEqual(errors, [])
  await writeFile(join(output, 'report.json'), JSON.stringify({ status: 'PASS', source: 'native test-fixtures, isolated temporary database; mobile viewport is not Android device validation', checks }, null, 2))
  console.log(JSON.stringify({ status: 'PASS', checks, output }, null, 2))
} catch (error) {
  const page = (await app.windows())[0]
  await page?.screenshot({ path: join(output, 'failure.png') }).catch(() => {})
  await writeFile(join(output, 'report.json'), JSON.stringify({ status: 'FAIL', checks, error: String(error) }, null, 2))
  throw error
} finally { await app.close(); await rm(data, { recursive: true, force: true }) }
