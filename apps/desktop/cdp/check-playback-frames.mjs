// Assess persisted live-run frame metrics independently of functional toggles.
import { readFile } from 'node:fs/promises'
const paths = process.argv.slice(2)
if (!paths.length) throw Error('usage: check-playback-frames.mjs REPORT.json ...')
let failed = false
for (const path of paths) {
  const report = JSON.parse(await readFile(path, 'utf8'))
  for (const item of report.cases) {
    const video = item.video
    const ratio = video?.totalFrames > 0 ? video.droppedFrames / video.totalFrames : Infinity
    const pass = ratio <= .01 && video.maximumPresentedFrameGapMs <= 100
    failed ||= !pass
    console.log(JSON.stringify({ report: path, title: item.title, functionalStatus: item.status, frameStatus: pass ? 'PASS' : 'FAIL', droppedRatio: ratio, maximumPresentedFrameGapMs: video?.maximumPresentedFrameGapMs, criteria: 'dropped <= 1%; presentation gap <= 100ms; measurements required' }))
  }
}
process.exitCode = failed ? 1 : 0
