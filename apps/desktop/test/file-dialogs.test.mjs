import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  createTextFileDialogHandlers,
  HARD_MAX_BINARY_FILE_BYTES,
  HARD_MAX_TEXT_FILE_BYTES,
} from '../src/file-dialogs.mjs'

test('saveTextFile writes UTF-8 content when user confirms and returns saved:false on cancel', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'miaobb-file-dialogs-'))
  try {
    const outPath = join(dir, 'backup.miaomusic.json')
    let lastSaveOpts = null
    const handlers = createTextFileDialogHandlers({
      dialog: {
        async showSaveDialog(opts) {
          lastSaveOpts = opts
          return { canceled: false, filePath: outPath }
        },
        async showOpenDialog() {
          return { canceled: true, filePaths: [] }
        },
      },
      fsPromises: { readFile, stat, writeFile },
    })

    const saved = await handlers.saveTextFile({
      suggestedName: 'backup.miaomusic.json',
      content: '{"schemaVersion":1,"app":"MiaoMusic"}',
      filters: [{ name: 'MiaoMusic 备份', extensions: ['.json', 'miaomusic.json'] }],
    })
    assert.deepEqual(saved, { saved: true, canceled: false, supported: true })
    assert.equal(lastSaveOpts.defaultPath, 'backup.miaomusic.json')
    assert.deepEqual(lastSaveOpts.filters, [
      { name: 'MiaoMusic 备份', extensions: ['json', 'miaomusic.json'] },
    ])
    assert.equal(await readFile(outPath, 'utf8'), '{"schemaVersion":1,"app":"MiaoMusic"}')

    const canceledHandlers = createTextFileDialogHandlers({
      dialog: {
        async showSaveDialog() {
          return { canceled: true, filePath: undefined }
        },
        async showOpenDialog() {
          return { canceled: true, filePaths: [] }
        },
      },
      fsPromises: { readFile, stat, writeFile },
    })
    assert.deepEqual(
      await canceledHandlers.saveTextFile({ content: 'hello' }),
      { saved: false, canceled: true, supported: true },
    )
    await assert.rejects(
      () => handlers.saveTextFile({ content: 123 }),
      (err) => err.code === 'INVALID_PAYLOAD',
    )
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})

test('openTextFile reads UTF-8 file, handles cancel, and rejects files exceeding 5MB hard cap', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'miaobb-file-dialogs-'))
  try {
    const validPath = join(dir, 'library.miaomusic.json')
    await writeFile(validPath, '{"schemaVersion":1,"name":"练唱"}', 'utf8')

    const largePath = join(dir, 'oversize.json')
    await writeFile(largePath, 'x'.repeat(HARD_MAX_TEXT_FILE_BYTES + 16), 'utf8')

    let nextOpenResult = { canceled: false, filePaths: [validPath] }
    const handlers = createTextFileDialogHandlers({
      dialog: {
        async showSaveDialog() {
          return { canceled: true }
        },
        async showOpenDialog() {
          return nextOpenResult
        },
      },
      fsPromises: { readFile, stat, writeFile },
    })

    const opened = await handlers.openTextFile({
      filters: [{ name: 'Backup', extensions: ['json'] }],
    })
    assert.deepEqual(opened, {
      canceled: false,
      filename: 'library.miaomusic.json',
      content: '{"schemaVersion":1,"name":"练唱"}',
      supported: true,
    })

    // Custom smaller maxBytes limit rejects valid file
    await assert.rejects(
      () => handlers.openTextFile({ maxBytes: 10 }),
      (err) => err.code === 'FILE_TOO_LARGE',
    )

    // Oversized file > 5MB is rejected even if caller passes a huge maxBytes
    nextOpenResult = { canceled: false, filePaths: [largePath] }
    await assert.rejects(
      () => handlers.openTextFile({ maxBytes: 99 * 1024 * 1024 }),
      (err) => err.code === 'FILE_TOO_LARGE',
    )

    // Canceled dialog
    nextOpenResult = { canceled: true, filePaths: [] }
    assert.deepEqual(await handlers.openTextFile(), { canceled: true, supported: true })
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})

test('saveBinaryFile writes decoded PNG bytes, handles cancel, and enforces 25MB cap', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'miaobb-binary-dialogs-'))
  try {
    const outPath = join(dir, 'BV1TEST_01-23.png')
    const pngBytes = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x01, 0x02])
    let showSaveCalls = 0
    let lastSaveOpts = null
    const handlers = createTextFileDialogHandlers({
      dialog: {
        async showSaveDialog(opts) {
          showSaveCalls += 1
          lastSaveOpts = opts
          return { canceled: false, filePath: outPath }
        },
        async showOpenDialog() {
          return { canceled: true, filePaths: [] }
        },
      },
      fsPromises: { readFile, stat, writeFile },
    })

    const saved = await handlers.saveBinaryFile({
      suggestedName: 'BV1TEST_01-23.png',
      base64: `data:image/png;base64,${pngBytes.toString('base64')}`,
      mimeType: 'image/png',
      filters: [{ name: 'PNG 图片', extensions: ['.png'] }],
    })
    assert.deepEqual(saved, { saved: true, canceled: false, supported: true })
    assert.equal(lastSaveOpts.defaultPath, 'BV1TEST_01-23.png')
    assert.deepEqual(lastSaveOpts.filters, [{ name: 'PNG 图片', extensions: ['png'] }])
    assert.deepEqual(await readFile(outPath), pngBytes)

    // Oversized > 25MB rejects cleanly BEFORE opening dialog
    const beforeCalls = showSaveCalls
    const oversizedBase64 = 'A'.repeat(Math.ceil(((HARD_MAX_BINARY_FILE_BYTES + 32) * 4) / 3))
    await assert.rejects(
      () => handlers.saveBinaryFile({ suggestedName: 'huge.png', base64: oversizedBase64, mimeType: 'image/png' }),
      (err) => err.code === 'FILE_TOO_LARGE',
    )
    assert.equal(showSaveCalls, beforeCalls)

    // Invalid payloads rejected
    await assert.rejects(
      () => handlers.saveBinaryFile({ suggestedName: 'bad.png', base64: '!!!not-base64!!!' }),
      (err) => err.code === 'INVALID_PAYLOAD',
    )

    // Cancel path
    const canceledHandlers = createTextFileDialogHandlers({
      dialog: {
        async showSaveDialog() {
          return { canceled: true }
        },
        async showOpenDialog() {
          return { canceled: true, filePaths: [] }
        },
      },
      fsPromises: { readFile, stat, writeFile },
    })
    assert.deepEqual(
      await canceledHandlers.saveBinaryFile({
        suggestedName: 'x.png',
        base64: pngBytes.toString('base64'),
        mimeType: 'image/png',
      }),
      { saved: false, canceled: true, supported: true },
    )
  } finally {
    await rm(dir, { recursive: true, force: true })
  }
})

