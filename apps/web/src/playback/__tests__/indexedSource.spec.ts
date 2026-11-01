import { describe, it, expect, vi } from 'vitest'
import { randomAccessTail, indexedSource } from '@/playback/indexedSource'
function box(type: string, ...parts: Uint8Array[]) {
  const bytes = new Uint8Array(8 + parts.reduce((n, p) => n + p.length, 0)), view = new DataView(bytes.buffer)
  view.setUint32(0, bytes.length); bytes.set([...type].map(c => c.charCodeAt(0)), 4)
  let at = 8; for (const part of parts) { bytes.set(part, at); at += part.length }
  return bytes
}
function source(version: number, nested = false) {
  const header = new Uint8Array(20), clock = new Uint8Array(20)
  new DataView(header.buffer).setUint32(12, 7); new DataView(clock.buffer).setUint32(12, 48000)
  const movie = box('moov', box('trak', box('tkhd', header), box('mdia', box('mdhd', clock))))
  const index = new Uint8Array((version ? 32 : 24) + 24), view = new DataView(index.buffer)
  index[0] = version; view.setUint32(4, 7); view.setUint32(8, 1000)
  if (version) { view.setBigUint64(12, 5000n); view.setBigUint64(20, 32n) } else { view.setUint32(12, 5000); view.setUint32(16, 32) }
  view.setUint16(version ? 30 : 22, 2)
  const at = version ? 32 : 24
  view.setUint32(at, nested ? 0x80000000 : 100); view.setUint32(at + 4, 2000)
  view.setUint32(at + 12, 200); view.setUint32(at + 16, 3000)
  const sidx = box('sidx', index), prefix = new Uint8Array(movie.length + sidx.length)
  prefix.set(movie); prefix.set(sidx, movie.length)
  return prefix
}
describe('DASH random access index', () => {
  for (const version of [0, 1]) it(`preserves segment byte offsets and converts timeline units (sidx v${version})`, () => {
    const prefix = source(version), before = prefix.slice(), tail = randomAccessTail(prefix), view = new DataView(tail.buffer)
    expect(prefix).toEqual(before)
    expect(String.fromCharCode(...tail.subarray(4, 8))).toBe('mfra')
    expect(view.getBigUint64(32)).toBe(240000n)
    expect(view.getBigUint64(40)).toBe(BigInt(prefix.length + 32))
    expect(view.getBigUint64(51)).toBe(336000n)
    expect(view.getBigUint64(59)).toBe(BigInt(prefix.length + 132))
    expect(view.getUint32(tail.length - 4)).toBe(tail.length)
  })
  it('leaves nonindexed containers and nested segment indexes to the normal demuxer', () => {
    expect(randomAccessTail(box('free', new Uint8Array(8)))).toHaveLength(0)
    expect(randomAccessTail(source(0, true))).toHaveLength(0)
  })
  it('surfaces a definite HTTP refusal once with a recognizable status for source refresh', async () => {
    const request = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(null, { status: 403 }))
    const source = indexedSource('https://media.invalid/signed'), lease = source.ref()
    try {
      await expect(source.getSize()).rejects.toThrow(/\b403\b/)
      expect(request).toHaveBeenCalledTimes(1)
    } finally { lease.free(); request.mockRestore() }
  })
})
