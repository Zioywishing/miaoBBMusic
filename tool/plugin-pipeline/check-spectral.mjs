// Run only after the complete implementation and cleanup stage has finished.
import {readFile} from 'node:fs/promises'
import assert from 'node:assert/strict'
import {Dsp} from '../../plugins/separation/web/dsp.js'
const bytes=await readFile('target/plugin-pipeline/dsp-build/wasm32-unknown-unknown/release/miaobb_separation_dsp.wasm')
for(const[n,bins]of [[6144,2048],[5120,2048]]){
 const {instance}=await WebAssembly.instantiate(bytes),dsp=new Dsp(instance.exports,n,bins),frames=261120,data=new Float32Array(frames*2)
 try{for(let i=0;i<frames;i++){data[i*2]=.4*Math.sin(2*Math.PI*440*i/44100);data[i*2+1]=.3*Math.sin(2*Math.PI*200*i/44100)}const restored=dsp.istft(dsp.stft(data));let error=0;for(let i=n*2;i<data.length-n*2;i++)error=Math.max(error,Math.abs(data[i]-restored[i]));assert(error<1e-5,`${n}: ${error}`)
  const up=dsp.resample(data,44100,48000),roundtrip=dsp.resample(up,48000,44100,frames);let squared=0,reference=0;for(let i=160;i<data.length-160;i++){squared+=(data[i]-roundtrip[i])**2;reference+=data[i]**2}const snr=10*Math.log10(reference/squared);assert(snr>65,`SRC passband SNR ${snr}`)
  const high=Float32Array.from({length:48000*2},(_,i)=>.4*Math.sin(2*Math.PI*23000*Math.floor(i/2)/48000)),low=dsp.resample(high,48000,44100);let energy=0;for(let i=160;i<low.length-160;i++)energy+=low[i]**2;const rms=Math.sqrt(energy/(low.length-320));assert(rms<.03,`SRC alias RMS ${rms}`)
  console.log(JSON.stringify({n,roundtripMaxError:error,srcSnrDb:snr,aliasRms:rms}))
 }finally{dsp.dispose()}
}
