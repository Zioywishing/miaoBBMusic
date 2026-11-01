// Only presentation lives on the real-time thread. No model, fetch, allocation or plugin call per render quantum.
class PcmOutput extends AudioWorkletProcessor {
  constructor() {
    super(); this.queue = []; this.offset = 0; this.position = 0; this.epoch = 0; this.desired = false; this.rate = 1; this.volume = 1; this.horizon = 0; this.ended = false; this.tick = 0; this.previous = ''; this.port.onmessage = ({ data: d }) => {
      if (d.type === 'reset') { this.queue = []; this.offset = 0; this.position = d.position; this.epoch = d.epoch; this.horizon = d.position; this.ended = false; this.desired = false; this.previous = '' }
      if (d.epoch !== undefined && d.epoch !== this.epoch) return
      if (d.type === 'audio') this.queue.push(d)
      if (d.type === 'control') { this.desired = d.playing; this.rate = d.rate; this.volume = d.volume; this.horizon = d.horizon }
      if (d.type === 'end') this.ended = true
    }
  }
  process(_inputs, outputs) {
    const output = outputs[0], startPosition=this.position;let produced=0; let state = this.desired ? 'playing' : 'paused'
    for (let i = 0; i < output[0].length; i++) {
      let packet = this.queue[0]
      while (packet && this.offset >= packet.frames) { this.offset -= packet.frames; this.queue.shift(); this.port.postMessage({ type: 'consumed', epoch: this.epoch, id: packet.id }); packet = this.queue[0] }
      if (!this.desired) break
      if (!packet || this.position + this.rate / sampleRate > this.horizon + .001) { state = this.ended && !packet ? 'ended' : 'buffering'; break }
      const j = Math.floor(this.offset), f = this.offset - j, next=this.queue[1]
      if(f>0&&j+1>=packet.frames&&!next&&!this.ended){state='buffering';break}
      for (let c = 0; c < output.length; c++) { const a = packet.data[j * 2 + c], b = j+1<packet.frames?packet.data[(j+1)*2+c]:next?next.data[c]:a; output[c][i] = (a + (b - a) * f) * this.volume }
      produced++; this.offset += packet.sampleRate * this.rate / sampleRate; this.position = packet.timestamp + this.offset / packet.sampleRate
    }
    if (++this.tick >= 8 || state !== this.previous) { this.tick = 0; this.previous = state; this.port.postMessage({ type: 'position', epoch: this.epoch, position: this.position, startPosition, produced, sampleRate, rate:this.rate, state, contextTime: currentTime }) }
    return true
  }
}
registerProcessor('miaobb-pcm', PcmOutput)
