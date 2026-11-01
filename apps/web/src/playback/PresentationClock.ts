/** Map the device's presented AudioContext time to content time, including gaps. */
export class PresentationClock {
  private segments: { time: number; position: number; rate: number; state: string }[] = []
  private initial = 0
  reset(position: number) { this.initial = position; this.segments = [] }
  update(value: { state: string; startPosition: number; position: number; contextTime: number; produced: number; sampleRate: number; rate: number }) {
    const last = () => this.segments.at(-1)
    if (value.produced > 0 && (last()?.state !== 'playing' || last()?.rate !== value.rate)) this.segments.push({ time: value.contextTime, position: value.startPosition, rate: value.rate, state: 'playing' })
    if (value.state !== 'playing' && last()?.state !== value.state) this.segments.push({ time: value.contextTime + value.produced / value.sampleRate, position: value.position, rate: 0, state: value.state })
  }
  sample(contextTime: number) {
    let index = -1
    for (let i = 0; i < this.segments.length && this.segments[i]!.time <= contextTime; i++) index = i
    if (index < 0) return { position: this.initial, state: 'buffering' }
    const segment = this.segments[index]!
    if (index > 0) this.segments.splice(0, index)
    return { position: segment.position + Math.max(0, contextTime - segment.time) * segment.rate, state: segment.state }
  }
}
