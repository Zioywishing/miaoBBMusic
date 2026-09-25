import { chromium } from 'playwright'

const endpoint = process.env.MIAOBB_CDP_ENDPOINT ?? 'http://127.0.0.1:9227'
const browser = await chromium.connectOverCDP(endpoint)
const page = browser.contexts()[0].pages()[0]
const errors = []
page.on('console', (message) => { if (message.type() === 'error') errors.push(message.text()) })
page.on('pageerror', (error) => errors.push(error.message))

try {
  await page.getByTestId('app-ready').waitFor({ state: 'visible', timeout: 20_000 })
  await page.evaluate(() => { location.hash = '#/models' })
  await page.getByRole('heading', { level: 1, name: '模型管理' }).waitFor({ state: 'visible' })
  const failedModel = page.locator('.model-grid article').filter({ hasText: 'UVR Karaoke Fast' })
  await failedModel.getByText('校验失败或文件已损坏', { exact: true }).waitFor({ state: 'visible' })
  await failedModel.getByRole('button', { name: '重试 UVR Karaoke Fast' }).waitFor({ state: 'visible' })
  const snapshot = await page.evaluate(() => window.miaoNative.request('app.getBootstrapSnapshot', {}))
  const model = snapshot.models?.find((item) => item.id === 'uvr-karaoke-fast')
  if (model?.status !== 'failed' || model?.active !== false) {
    throw new Error(`损坏模型的 Native 状态无效: ${JSON.stringify(snapshot)}`)
  }
  if (errors.length) throw new Error(`Electron packaged edge-state console errors:\n${errors.join('\n')}`)
  console.log('Electron packaged edge-state CDP passed: corrupt model is rejected and rendered as retryable failure')
} finally {
  await browser.close()
}
