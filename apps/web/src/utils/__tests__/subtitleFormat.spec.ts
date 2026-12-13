import { describe, expect, it } from 'vitest'
import {
  BILINGUAL_MERGE_TOLERANCE_MS,
  MAX_SUBTITLE_FILE_BYTES,
  MAX_SUBTITLE_LINES,
  SubtitleParseError,
  formatCuesToLrc,
  parseLrc,
  parseSrt,
  parseSubtitleFile,
} from '@/utils/subtitleFormat'

describe('subtitleFormat (.lrc / .srt parser & serializer)', () => {
  it('parses .lrc with UTF-8 BOM, CRLF, metadata, and normalized fractional milliseconds (.5 / .05 / .123)', () => {
    const raw =
      '\uFEFF[ti:夜曲]\r\n' +
      '[ar:周杰伦]\r\n' +
      '[00:01.5]第一句\r\n' +
      '[00:03.05]第二句\r\n' +
      '[00:05.123]第三句\r\n' +
      '[00:08]第四句无小数\r\n'

    const parsed = parseSubtitleFile(raw, 'nocturne.lrc', 12_000)
    expect(parsed.format).toBe('lrc')
    expect(parsed.title).toBe('夜曲')
    expect(parsed.secondaryCues).toEqual([])
    expect(parsed.cues).toEqual([
      { index: 0, fromMs: 1_500, toMs: 3_050, text: '第一句' },
      { index: 1, fromMs: 3_050, toMs: 5_123, text: '第二句' },
      { index: 2, fromMs: 5_123, toMs: 8_000, text: '第三句' },
      { index: 3, fromMs: 8_000, toMs: 12_000, text: '第四句无小数' },
    ])
  })

  it('expands multi-timestamp lines and sorts chronologically while honoring [offset:+/-ms]', () => {
    const raw = [
      '[offset:500]',
      '[00:10.00][01:20.50]副歌重复',
      '[00:00.20]前奏贴零',
      '[00:30.00]间奏之后',
    ].join('\n')

    const parsed = parseLrc(raw)
    // Standard LRC offset: positive shifts lyrics earlier (rawMs - 500, clamped >= 0)
    expect(parsed.cues.map((c) => ({ fromMs: c.fromMs, text: c.text }))).toEqual([
      { fromMs: 0, text: '前奏贴零' },
      { fromMs: 9_500, text: '副歌重复' },
      { fromMs: 29_500, text: '间奏之后' },
      { fromMs: 80_000, text: '副歌重复' },
    ])
  })

  it('treats empty-text LRC timestamps as explicit end-markers for the preceding cue', () => {
    const raw = [
      '[00:05.00]第一段结束前',
      '[00:09.50]',
      '[00:25.00]漫长间奏后',
      '[00:28.00]',
    ].join('\n')

    const parsed = parseLrc(raw)
    expect(parsed.cues).toEqual([
      { index: 0, fromMs: 5_000, toMs: 9_500, text: '第一段结束前' },
      { index: 1, fromMs: 25_000, toMs: 28_000, text: '漫长间奏后' },
    ])
  })

  it('splits same-timestamp (<= 50ms) bilingual LRC lines into primary and secondary cues cleanly', () => {
    expect(BILINGUAL_MERGE_TOLERANCE_MS).toBe(50)
    const raw = [
      '[00:10.00]星と僕らと',
      '[00:10.03]星空与我们',
      '[00:15.00]Line 1',
      '[00:15.00]Line 2',
      '[00:15.05]Line 3',
      '[00:20.00]Solo line',
    ].join('\n')

    const parsed = parseLrc(raw)
    expect(parsed.cues).toEqual([
      { index: 0, fromMs: 10_000, toMs: 15_000, text: '星と僕らと' },
      { index: 1, fromMs: 15_000, toMs: 20_000, text: 'Line 1' },
      { index: 2, fromMs: 20_000, toMs: 25_000, text: 'Solo line' },
    ])
    expect(parsed.secondaryCues).toEqual([
      { index: 0, fromMs: 10_000, toMs: 15_000, text: '星空与我们' },
      { index: 1, fromMs: 15_000, toMs: 20_000, text: 'Line 2 / Line 3' },
    ])
  })

  it('parses .srt, strips HTML & ASS override tags into safe plain text, and preserves line breaks', () => {
    const raw = [
      '\uFEFF1',
      '00:00:01,250 --> 00:00:04,500 align:center',
      '{\\an8}<font color="#ff0000"><b>Hello &amp; Welcome</b></font>',
      '<i>Second &lt;line&gt; &quot;quoted&quot;</i>',
      '',
      '2',
      '00:00:05.000 --> 00:00:05.050',
      '{\\pos(100,200)}Short cue enforced to 200ms',
      '',
      '00:00:08,000 --> 00:00:10,000',
      'Optional index line omitted &nbsp; cleanly',
    ].join('\r\n')

    const parsed = parseSubtitleFile(raw, 'concert.SRT')
    expect(parsed.format).toBe('srt')
    expect(parsed.secondaryCues).toEqual([])
    expect(parsed.cues).toEqual([
      { index: 0, fromMs: 1_250, toMs: 4_500, text: 'Hello & Welcome\nSecond <line> "quoted"' },
      { index: 1, fromMs: 5_000, toMs: 5_200, text: 'Short cue enforced to 200ms' },
      { index: 2, fromMs: 8_000, toMs: 10_000, text: 'Optional index line omitted   cleanly' },
    ])
    // Ensure zero raw HTML tags remain
    for (const cue of parsed.cues) {
      expect(cue.text).not.toMatch(/<\/?(?:b|i|font|script)\b/i)
    }
  })

  it('auto-detects format when filename is omitted and rejects > 1 MB, empty, and malformed inputs', () => {
    const autoSrt = parseSubtitleFile('1\n00:00:01,000 --> 00:00:03,000\nAuto SRT')
    expect(autoSrt.format).toBe('srt')
    expect(autoSrt.cues[0]?.text).toBe('Auto SRT')

    const autoLrc = parseSubtitleFile('[00:02.00]Auto LRC')
    expect(autoLrc.format).toBe('lrc')
    expect(autoLrc.cues[0]?.text).toBe('Auto LRC')

    const oversized = '[00:01.00]' + 'a'.repeat(MAX_SUBTITLE_FILE_BYTES + 16)
    expect(() => parseSubtitleFile(oversized, 'huge.lrc')).toThrowError(SubtitleParseError)
    try {
      parseSubtitleFile(oversized, 'huge.lrc')
    } catch (error) {
      expect((error as SubtitleParseError).code).toBe('SUBTITLE_TOO_LARGE')
    }

    expect(() => parseSubtitleFile('   \r\n  ', 'empty.lrc')).toThrowError(SubtitleParseError)
    try {
      parseSubtitleFile('   \r\n  ', 'empty.lrc')
    } catch (error) {
      expect((error as SubtitleParseError).code).toBe('SUBTITLE_EMPTY')
    }

    expect(() => parseSubtitleFile('not a subtitle at all', 'bad.txt')).toThrowError(SubtitleParseError)
    try {
      parseSrt('just random prose without timestamps')
    } catch (error) {
      expect((error as SubtitleParseError).code).toBe('SUBTITLE_INVALID_FORMAT')
    }
  })

  it('caps parsed cues at MAX_SUBTITLE_LINES (5000)', () => {
    const lines: string[] = []
    for (let i = 0; i < MAX_SUBTITLE_LINES + 50; i++) {
      const mm = Math.floor(i / 60)
      const ss = i % 60
      lines.push(`[${String(mm).padStart(2, '0')}:${String(ss).padStart(2, '0')}.00]Line ${i}`)
    }
    const parsed = parseLrc(lines.join('\n'))
    expect(parsed.cues).toHaveLength(MAX_SUBTITLE_LINES)
  })

  it('serializes bilingual cues to .lrc with active offsetMs and round-trips losslessly', () => {
    const cues = [
      { index: 0, fromMs: 10_000, toMs: 14_500, text: '君の知らない物語' },
      { index: 1, fromMs: 15_250, toMs: 20_000, text: 'あの日のこと' },
    ]
    const secondaryCues = [
      { index: 0, fromMs: 10_000, toMs: 14_500, text: '你不知道的故事' },
      { index: 1, fromMs: 15_250, toMs: 20_000, text: '那一天的事' },
    ]

    const lrc = formatCuesToLrc(cues, {
      title: '君の知らない物語 [Live]',
      creator: 'supercell\nLive',
      secondaryCues,
      offsetMs: 500,
    })

    expect(lrc).toContain('[ti:君の知らない物語 [Live]')
    expect(lrc).toContain('[ar:supercell Live]')
    expect(lrc).toContain('[00:10.50]君の知らない物語\n[00:10.50]你不知道的故事')
    expect(lrc).toContain('[00:15.75]あの日のこと\n[00:15.75]那一天的事')

    const roundTripped = parseLrc(lrc)
    expect(roundTripped.cues.map((c) => ({ fromMs: c.fromMs, text: c.text }))).toEqual([
      { fromMs: 10_500, text: '君の知らない物語' },
      { fromMs: 15_750, text: 'あの日のこと' },
    ])
    expect(roundTripped.secondaryCues.map((c) => ({ fromMs: c.fromMs, text: c.text }))).toEqual([
      { fromMs: 10_500, text: '你不知道的故事' },
      { fromMs: 15_750, text: '那一天的事' },
    ])
  })
})

import { vi } from 'vitest'
import { openTextFile } from '@/hybrid/FileTransfer'
import { AppError } from '@/types/app'
import type { NativeServices } from '@/services/NativeServices'

describe('FileTransfer.openTextFile size-error parameterization', () => {
  it('preserves default BACKUP_TOO_LARGE / 5 MB error when no custom error options are passed', async () => {
    const services = {
      system: {
        openTextFile: vi.fn(async () => ({
          canceled: false,
          filename: 'backup.json',
          content: 'x'.repeat(32),
        })),
      },
    } as unknown as NativeServices

    await expect(openTextFile(services, { maxBytes: 16 })).rejects.toMatchObject({
      code: 'BACKUP_TOO_LARGE',
      message: '备份文件不能超过 5 MB',
    })
  })

  it('uses custom tooLargeCode / tooLargeMessage for 1 MB subtitle files and remaps native FILE_TOO_LARGE / BACKUP_TOO_LARGE', async () => {
    const servicesOversized = {
      system: {
        openTextFile: vi.fn(async () => ({
          canceled: false,
          filename: 'song.lrc',
          content: 'x'.repeat(32),
        })),
      },
    } as unknown as NativeServices

    await expect(
      openTextFile(servicesOversized, {
        maxBytes: 16,
        tooLargeCode: 'SUBTITLE_TOO_LARGE',
        tooLargeMessage: '字幕文件不能超过 1 MB',
      }),
    ).rejects.toMatchObject({
      code: 'SUBTITLE_TOO_LARGE',
      message: '字幕文件不能超过 1 MB',
    })

    const servicesNativeReject = {
      system: {
        openTextFile: vi.fn(async () => {
          throw new AppError('BACKUP_TOO_LARGE', false, '备份文件不能超过 5 MB')
        }),
      },
    } as unknown as NativeServices

    await expect(
      openTextFile(servicesNativeReject, {
        maxBytes: MAX_SUBTITLE_FILE_BYTES,
        tooLargeCode: 'SUBTITLE_TOO_LARGE',
        tooLargeMessage: '字幕文件不能超过 1 MB',
      }),
    ).rejects.toMatchObject({
      code: 'SUBTITLE_TOO_LARGE',
      message: '字幕文件不能超过 1 MB',
    })
  })
})
