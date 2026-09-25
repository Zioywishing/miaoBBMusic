import { chromium } from 'playwright'

const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9226'
const browser = await chromium.connectOverCDP(endpoint)
const page = browser.contexts()[0].pages()[0]
const errors = []
page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()) })
page.on('pageerror', (error) => errors.push(error.message))

await page.getByTestId('app-ready').waitFor({ state: 'visible', timeout: 20_000 })
await page.getByTestId('search-idle').waitFor({ state: 'visible', timeout: 20_000 })
await page.getByRole('img', { name: '等待搜索音乐视频' }).waitFor({ state: 'visible' })

await page.evaluate(() => { location.hash = '#/login' })
await page.getByRole('button', { name: '获取登录二维码' }).click()
const qr = page.getByRole('img', { name: '哔哩哔哩登录二维码' })
await qr.waitFor({ state: 'visible', timeout: 20_000 })
if (!(await qr.getAttribute('src'))?.startsWith('http://127.0.0.1:')) throw new Error('真实登录二维码未经过 Native Media Gateway')

await page.evaluate(() => { location.hash = '#/search' })
await page.getByRole('textbox', { name: '搜索关键词' }).fill('周杰伦')
await page.getByRole('button', { name: '搜索', exact: true }).click()
await page.getByTestId('video-card').first().waitFor({ state: 'visible', timeout: 30_000 })
const firstTitle = await page.getByTestId('video-card').first().locator('.card-body strong').textContent()
const coverUrl = await page.getByTestId('video-card').first().locator('.thumb img').getAttribute('src')
if (!coverUrl?.startsWith('http://127.0.0.1:')) throw new Error(`搜索封面未经过 Native Media Gateway: ${coverUrl}`)
const coverResponse = await page.request.get(coverUrl)
if (coverResponse.status() !== 200 || !coverResponse.headers()['content-type']?.startsWith('image/')) throw new Error(`真实搜索封面读取失败: ${coverResponse.status()}`)

const firstPageCount = await page.getByTestId('video-card').count()
const sentinel = page.getByTestId('load-more-trigger')
if (await sentinel.count()) {
  await sentinel.scrollIntoViewIfNeeded()
  await page.waitForFunction((count) => document.querySelectorAll('[data-testid="video-card"]').length > count, firstPageCount, { timeout: 30_000 })
}

await page.getByTestId('video-card').first().click()
await page.waitForURL(/#\/video\/BV1/, { timeout: 30_000 })
await page.getByRole('heading', { level: 1 }).waitFor({ state: 'visible', timeout: 30_000 })
const detailCover = await page.locator('.hero > img').getAttribute('src')
if (!detailCover?.startsWith('http://127.0.0.1:')) throw new Error('详情封面不是 Native 真实资源')
await page.getByText('收藏到…').click()
await page.locator('.folder-options input[type="radio"]').first().check()
await page.getByRole('button', { name: '确认收藏' }).click()
await page.getByRole('button', { name: '立即播放' }).click()
await page.getByRole('button', { name: '暂停' }).waitFor({ state: 'visible', timeout: 30_000 })
const mediaUrl = await page.locator('[data-player-media]').getAttribute('src')
if (!mediaUrl?.startsWith('http://127.0.0.1:')) throw new Error(`播放器泄漏源站 URL: ${mediaUrl}`)
const response = await page.request.get(mediaUrl, { headers: { Range: 'bytes=0-1023' } })
if (response.status() !== 206 || !(await response.body()).includes(Buffer.from('ftyp'))) throw new Error('真实视频 Range 响应不是 MP4')

await page.getByRole('link', { name: '本地收藏' }).click()
await page.getByText(firstTitle ?? '', { exact: true }).waitFor({ state: 'visible' })
await page.getByRole('link', { name: '模型管理' }).click()
await page.locator('.model-grid article').first().waitFor({ state: 'visible', timeout: 20_000 })
if (await page.locator('.model-grid article').count() !== 3) throw new Error('内置模型目录不是三个真实模型')
await page.getByRole('link', { name: '设置', exact: true }).click()
await page.getByText('未登录', { exact: true }).first().waitFor({ state: 'visible' })

if (errors.length) throw new Error(`Electron live-source console errors:\n${errors.join('\n')}`)
console.log('Electron packaged live-source CDP passed: blank search, QR login, infinite search, real covers/detail/video, favorites, models and storage UI')
await browser.close()
