import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtemp, readFile, rm, stat, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  createTextFileDialogHandlers,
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
