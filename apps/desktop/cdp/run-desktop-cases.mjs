import { chromium } from 'playwright'

const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9222'
const browser = await chromium.connectOverCDP(endpoint)
const page = browser.contexts()[0].pages()[0]
const errors = []
const stamp = Date.now()
const parentName = `一级-${stamp}`
const childName = `二级-${stamp}`
const renamedName = `练唱-${stamp}`
page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()) })
page.on('pageerror', (error) => errors.push(error.message))

async function visible(locator, label) {
  await locator.waitFor({ state: 'visible', timeout: 20_000 })
  if (!await locator.isVisible()) throw new Error(`${label} 不可见`)
}

await visible(page.getByTestId('app-ready'), '应用')
await visible(page.getByTestId('search-idle'), '搜索空状态')
await page.getByRole('link', { name: '本地收藏' }).click()
await page.getByRole('button', { name: '新建子收藏夹' }).click()
await page.getByRole('textbox', { name: '收藏夹名称' }).fill(parentName)
await page.getByRole('button', { name: '创建', exact: true }).click()
await page.getByRole('button', { name: `选择 ${parentName}` }).click()
await page.getByRole('button', { name: '新建子收藏夹' }).click()
await page.getByRole('textbox', { name: '收藏夹名称' }).fill(childName)
await page.getByRole('button', { name: '创建', exact: true }).click()
await page.getByRole('button', { name: `选择 ${childName}` }).click()
await page.getByRole('button', { name: '重命名收藏夹' }).click()
await page.getByRole('textbox', { name: '收藏夹名称' }).fill(renamedName)
await page.getByRole('button', { name: '保存', exact: true }).click()

await page.getByRole('link', { name: '搜索' }).click()
await page.getByRole('textbox', { name: '搜索关键词' }).fill('验收歌曲')
await page.getByRole('button', { name: '搜索', exact: true }).click()
await visible(page.getByTestId('video-card').first(), '搜索结果')
const title = await page.getByTestId('video-card').first().locator('.card-body strong').textContent()
await page.getByTestId('video-card').first().click()
await visible(page.getByRole('heading', { level: 1 }), '详情页')
await page.getByText('收藏到…').click()
await page.getByText(renamedName, { exact: true }).click()
await page.getByRole('button', { name: '确认收藏' }).click()
await page.getByRole('button', { name: '立即播放' }).click()
await visible(page.getByRole('button', { name: '暂停' }), '播放器')
const videoUrlBefore = await page.locator('[data-player-media]').getAttribute('src')
if (!videoUrlBefore?.startsWith('http://127.0.0.1:')) throw new Error('视频未走 Native Media Gateway')
await page.getByRole('button', { name: '伴奏' }).click()
await visible(page.getByText('正在生成伴奏…'), '推理 loading 状态')
const videoUrlAfter = await page.locator('[data-player-media]').getAttribute('src')
if (videoUrlAfter !== videoUrlBefore) throw new Error('切换伴奏后视频画面流被替换')
if (!await page.locator('[data-player-media]').evaluate((video) => video.paused)) throw new Error('推理未完成时视频没有保持暂停')
if (await page.locator('[data-player-audio]').count()) throw new Error('推理未完成时不应暴露未完成伴奏')
const firstTask = await page.evaluate(() => window.miaoNative.request('app.getBootstrapSnapshot', {}))
const runningTask = firstTask.tasks?.find((task) => task.kind === 'separation' && task.status === 'running')
if (!runningTask || runningTask.playable) throw new Error(`推理中的任务被错误标记为可播放: ${JSON.stringify(runningTask)}`)
await page.getByRole('button', { name: '取消处理' }).evaluate((button) => button.click())
await visible(page.locator('.mode button.active', { hasText: '原声' }), '取消后原声音轨')
if (await page.locator('[data-player-audio]').count()) throw new Error('取消分离后仍保留伴奏音轨')

await page.getByRole('button', { name: '伴奏' }).click()
await visible(page.getByText('正在生成伴奏…'), '第二次推理 loading 状态')
if (!await page.locator('[data-player-media]').evaluate((video) => video.paused)) throw new Error('第二次推理未完成时视频没有保持暂停')
if (await page.locator('[data-player-audio]').count()) throw new Error('第二次推理未完成时不应创建伴奏音轨')
await visible(page.getByText('伴奏已准备好'), '完整分离状态')
const finalAudioUrl = await page.locator('[data-player-audio]').getAttribute('src')
if (!finalAudioUrl?.startsWith('http://127.0.0.1:')) throw new Error('完成后的伴奏没有使用 Native 最终音轨')
await page.waitForFunction(() => {
  const video = document.querySelector('[data-player-media]')
  const audio = document.querySelector('[data-player-audio]')
  return video && audio && !video.paused && !audio.paused && audio.currentTime > 0.08 && Math.abs(audio.currentTime - video.currentTime) < 0.5
}, undefined, { timeout: 20_000 })
const finalAudio = await page.request.get(finalAudioUrl, { headers: { Range: 'bytes=0-43' } })
if (finalAudio.status() !== 206 || !(await finalAudio.body()).subarray(0, 4).equals(Buffer.from('RIFF'))) throw new Error('最终伴奏不支持 Range seek')
for (const rate of [1.25, 1.5, 2, 1]) {
  await page.getByRole('button', { name: '切换播放速度' }).click()
  const actual = await page.evaluate(() => ({
    video: document.querySelector('[data-player-media]').playbackRate,
    audio: document.querySelector('[data-player-audio]').playbackRate,
  }))
  if (actual.video !== rate || actual.audio !== rate) throw new Error(`双轨倍速 ${rate}x 未同步: ${JSON.stringify(actual)}`)
}
await page.locator('[aria-label="播放进度"]').evaluate((input) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set
  setter.call(input, '3000')
  input.dispatchEvent(new Event('change', { bubbles: true }))
})
await page.waitForFunction(() => {
  const video = document.querySelector('[data-player-media]')
  const audio = document.querySelector('[data-player-audio]')
  return video && audio && video.currentTime > 2.7 && audio.currentTime > 2.7 && Math.abs(video.currentTime - audio.currentTime) < 0.5
})

await page.getByRole('link', { name: '本地收藏' }).click()
await page.getByRole('button', { name: `选择 ${renamedName}` }).click()
await visible(page.getByText(title ?? '', { exact: true }), '真实收藏视频元数据')
await page.getByRole('button', { name: `从收藏夹移除 ${title}` }).click()
await visible(page.getByText('这个收藏夹还是空的'), '移除收藏结果')
await page.getByRole('button', { name: '删除收藏夹' }).click()
await page.getByRole('button', { name: '确认删除' }).click()

await page.getByRole('link', { name: '模型管理' }).click()
await visible(page.getByText('UVR Custom Model'), 'Native 模型状态')
await page.getByRole('link', { name: '设置' }).click()
await page.getByRole('button', { name: '清理音乐与伴奏缓存' }).click()
await visible(page.getByText(/已清理/), '真实缓存提示')
await page.reload()
await page.getByRole('link', { name: '本地收藏' }).click()
await visible(page.getByRole('button', { name: `选择 ${parentName}` }), 'SQLite 多级收藏夹持久化')

if (errors.length) throw new Error(`Electron fixture CDP console errors:\n${errors.join('\n')}`)
console.log('Electron Native CDP acceptance passed: all v0 screens, nested favorites, chunked inference with completion-gated dual-track playback, models and real storage')
await browser.close()
