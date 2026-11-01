// One WASM arena per model worker. No platform imports or per-FFT plans/allocations.
export class Dsp {
  static async create(url,n,bins){const bytes=await fetch(url).then(r=>{if(!r.ok)throw Error('DSP_FETCH_FAILED');return r.arrayBuffer()}),{instance}=await WebAssembly.instantiate(bytes);return new Dsp(instance.exports,n,bins)}
  constructor(api,n,bins){this.api=api;this.handle=api.dsp_create(n,bins);this.buffers=new Map();this.reserve('input',1024*1024);this.reserve('resampled',1024*1024);this.reserve('spectrum',4*bins*256);this.reserve('wave',261120*2)}
  reserve(key,length){let b=this.buffers.get(key);if(!b||b.length<length){if(b)this.api.dsp_free(b.pointer,b.length);b={pointer:this.api.dsp_alloc(length),length};this.buffers.set(key,b)}return b}
  view(b,length=b.length){return new Float32Array(this.api.memory.buffer,b.pointer,length)}
  resample(data,inputRate,outputRate,frames=Math.round(data.length/2*outputRate/inputRate)){if(inputRate===outputRate&&data.length===frames*2)return data;const input=this.reserve('input',data.length),output=this.reserve('resampled',frames*2);this.view(input,data.length).set(data);this.api.dsp_resample(this.handle,input.pointer,data.length/2,inputRate,outputRate,output.pointer,frames);return new Float32Array(this.view(output,frames*2))}
  stft(data){const input=this.reserve('input',data.length),output=this.buffers.get('spectrum');this.view(input,data.length).set(data);this.api.dsp_stft(this.handle,input.pointer,output.pointer);return this.view(output)}
  istft(data){const input=this.buffers.get('spectrum'),output=this.buffers.get('wave');this.view(input,data.length).set(data);this.api.dsp_istft(this.handle,input.pointer,output.pointer);return this.view(output)}
  dispose(){for(const b of this.buffers.values())this.api.dsp_free(b.pointer,b.length);this.buffers.clear();this.api.dsp_destroy(this.handle)}
}
