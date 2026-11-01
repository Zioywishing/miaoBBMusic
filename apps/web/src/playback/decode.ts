import { Input, ALL_FORMATS, AudioSampleSink } from 'mediabunny'
import type { AudioFrame } from '@plugin-sdk'
import { indexedSource } from '@/playback/indexedSource'
import { SincResampler } from '@plugin-dsp'
export const AUDIO_RATE = 48000
export function mediaInput(url: string) { return new Input({ source: indexedSource(url), formats: ALL_FORMATS }) }
/** Streaming, sample-grid aligned SRC; equal-rate audio is copied without conversion. */
export async function* audioFrames(input: Input, start: number, blockFrames: number, contentIdentity: unknown, signal?: AbortSignal, endTimestamp = Infinity, padUntil?: number, targetRate = AUDIO_RATE): AsyncGenerator<AudioFrame> {
  const track = await input.getPrimaryAudioTrack(); if (!track) throw Error('AUDIO_TRACK_MISSING')
  const firstFrame = Math.round(start * targetRate); start = firstFrame / targetRate
  let block = new Float32Array(blockFrames * 2), filled = 0, total = 0, inputRate = 0, rawStart = 0, raw = new Float32Array(0), converter: SincResampler | undefined
  const make = (data: Float32Array, frames: number): AudioFrame => ({kind:'audio',timestamp:(firstFrame+total-frames)/targetRate,sampleRate:targetRate,channels:2,frames,data,contentIdentity})
  for await (const sample of new AudioSampleSink(track).samples(Math.max(0, start - .1), Number.isFinite(endTimestamp) ? endTimestamp : undefined)) {
    try {
      if (signal?.aborted) return
      if (!inputRate) { inputRate=sample.sampleRate;rawStart=Math.round(sample.timestamp*inputRate);converter=new SincResampler(inputRate,targetRate) }
      if (sample.sampleRate!==inputRate||![1,2].includes(sample.numberOfChannels))throw Error('UNSUPPORTED_AUDIO_LAYOUT_CHANGE')
      const incoming=Math.round(sample.timestamp*inputRate)
      if (raw.length&&Math.abs(incoming-(rawStart+raw.length/2))>2)throw Error('AUDIO_TIMESTAMP_GAP')
      const source=new Float32Array(sample.numberOfFrames*sample.numberOfChannels);sample.copyTo(source,{planeIndex:0,format:'f32'})
      const joined=new Float32Array(raw.length+sample.numberOfFrames*2);joined.set(raw)
      if(sample.numberOfChannels===2)joined.set(source,raw.length);else for(let i=0;i<sample.numberOfFrames;i++)joined[raw.length+i*2]=joined[raw.length+i*2+1]=source[i]!
      if(!raw.length)rawStart=incoming;raw=joined
      const lookahead=inputRate===targetRate?0:converter!.radius
      while((firstFrame+total)/targetRate<endTimestamp){
        const position=(firstFrame+total)*inputRate/targetRate-rawStart;if(position>=raw.length/2-lookahead)break
        block[filled*2]=converter!.sample(raw,position,0);block[filled*2+1]=converter!.sample(raw,position,1);filled++;total++
        if(filled===blockFrames){yield make(block,filled);block=new Float32Array(blockFrames*2);filled=0}
      }
      const consumed=Math.min(Math.max(0,raw.length/2-converter!.radius*2),Math.max(0,Math.floor((firstFrame+total)*inputRate/targetRate-rawStart)-converter!.radius))
      if(consumed){raw=raw.subarray(Math.min(consumed,raw.length/2)*2);rawStart+=consumed}
    }finally{sample.close()}
  }
  if(converter)while(!signal?.aborted&&(firstFrame+total)/targetRate<endTimestamp){const position=(firstFrame+total)*inputRate/targetRate-rawStart;if(position>=raw.length/2)break;block[filled*2]=converter.sample(raw,position,0);block[filled*2+1]=converter.sample(raw,position,1);filled++;total++;if(filled===blockFrames){yield make(block,filled);block=new Float32Array(blockFrames*2);filled=0}}
  while(!signal?.aborted&&padUntil!==undefined&&(firstFrame+total+1)/targetRate<padUntil){const count=Math.min(blockFrames-filled,Math.ceil(padUntil*targetRate)-firstFrame-total);filled+=count;total+=count;if(filled===blockFrames){yield make(block,filled);block=new Float32Array(blockFrames*2);filled=0}}
  if(filled)yield make(block.slice(0,filled*2),filled)
}
