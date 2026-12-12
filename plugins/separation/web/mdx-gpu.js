// Plugin-owned FP32 WebGPU executor for the static MDX graph. No native inference or CPU model fallback.
const count=shape=>shape.reduce((a,b)=>a*b,1),u=n=>`${n}u`
const declarations=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<storage,read> w:array<f32>;@group(0) @binding(2) var<storage,read> b:array<f32>;@group(0) @binding(3) var<storage,read> norm:array<f32>;@group(0) @binding(4) var<storage,read_write> y:array<f32>;`
function constants(shape){const[N,C,H,W]=shape;return{N,C,H,W}}
function matrixShader({M,N,K,readA,readB,write,epilogue,unroll=true}){
  if(!unroll)return vectorMatrixShader({M,N,K,readA,readB,write,epilogue})
  const tileM=32,rows=4
  const accum=Array.from({length:rows},(_,r)=>`s${r}=fma(vec4<f32>(aa[i+${u(r*33)}]),bv,s${r});`).join('')
  const dot=Array.from({length:Math.min(32,K)},(_,k)=>`{let j=${k*33}u+l.x*4u;let bv=vec4<f32>(bb[j],bb[j+1u],bb[j+2u],bb[j+3u]);let i=l.y*${u(rows*33)}+${k}u;${accum}}`).join('')
  const stores=Array.from({length:rows},(_,r)=>Array.from({length:4},(_,c)=>`{let r=row+${r}u;let c=col+${c}u;${M%tileM||N%32?`if(r<${u(M)}&&c<${u(N)}){`:''}var value=s${r}.${'xyzw'[c]};${epilogue}${write}${M%tileM||N%32?'}':''}}`).join('')).join('')
  return `${declarations}var<workgroup> aa:array<f32,${tileM*33}>;var<workgroup> bb:array<f32,1056>;
@compute @workgroup_size(8,8) fn main(@builtin(local_invocation_id) l:vec3<u32>,@builtin(workgroup_id) g:vec3<u32>){
let lane=l.y*8u+l.x;let baseRow=g.y*${u(tileM)};let baseCol=g.x*32u;let row=baseRow+l.y*${u(rows)};let col=baseCol+l.x*4u;
${Array.from({length:rows},(_,r)=>`var s${r}=vec4<f32>(0.);`).join('')}
for(var base=0u;base<${u(K)};base+=32u){
 for(var t=lane;t<${u(tileM*32)};t+=64u){let r=baseRow+t/32u;let k=base+t%32u;var v=0.;if(r<${u(M)}&&k<${u(K)}){${readA}}aa[t+t/32u]=v;}
 for(var t=lane;t<1024u;t+=64u){let kk=base+t/32u;let c=baseCol+t%32u;var z=0.;if(kk<${u(K)}&&c<${u(N)}){${readB}}bb[t+t/32u]=z;}
 workgroupBarrier();${dot}workgroupBarrier();}
 ${stores}}
`
}
function vectorMatrixShader({M,N,K,readA,readB,write,epilogue}){
  const aLoads=Array.from({length:4},(_,j)=>`var a${j}=0.;{let r=baseRow+vector*4u+${j}u;let k=base+depth;var v=0.;if(r<${u(M)}&&k<${u(K)}){${readA}}a${j}=v;}`).join(''),bLoads=Array.from({length:4},(_,j)=>`var b${j}=0.;{let kk=base+depth;let c=baseCol+vector*4u+${j}u;var z=0.;if(kk<${u(K)}&&c<${u(N)}){${readB}}b${j}=z;}`).join('')
  const stores=Array.from({length:4},(_,r)=>Array.from({length:4},(_,c)=>`{let r=baseRow+l.y*4u+${r}u;let c=baseCol+l.x*4u+${c}u;if(r<${u(M)}&&c<${u(N)}){var value=s${r}.${'xyzw'[c]};${epilogue}${write}}}`).join('')).join('')
  return `${declarations}var<workgroup> aa:array<vec4<f32>,256>;var<workgroup> bb:array<vec4<f32>,256>;
@compute @workgroup_size(8,8) fn main(@builtin(local_invocation_id) l:vec3<u32>,@builtin(workgroup_id) g:vec3<u32>){
let lane=l.y*8u+l.x;let baseRow=g.y*32u;let baseCol=g.x*32u;var s0=vec4<f32>(0.);var s1=vec4<f32>(0.);var s2=vec4<f32>(0.);var s3=vec4<f32>(0.);
for(var base=0u;base<${u(K)};base+=32u){for(var t=lane;t<256u;t+=64u){let depth=t/8u;let vector=t%8u;${aLoads}${bLoads}aa[t]=vec4<f32>(a0,a1,a2,a3);bb[t]=vec4<f32>(b0,b1,b2,b3);}workgroupBarrier();
for(var k=0u;k<${u(Math.min(32,K))};k++){let a=aa[k*8u+l.y];let b=bb[k*8u+l.x];s0=fma(vec4<f32>(a.x),b,s0);s1=fma(vec4<f32>(a.y),b,s1);s2=fma(vec4<f32>(a.z),b,s2);s3=fma(vec4<f32>(a.w),b,s3);}workgroupBarrier();}${stores}}
`
}
function isWinograd(node,model){const w=model.initializers[node.inputs[1]]?.shape,a=node.attributes??{};return node.op==='Conv'&&w?.[2]===3&&w[3]===3&&(a.strides??[1,1]).every(v=>v===1)&&(a.dilations??[1,1]).every(v=>v===1)}

export class MdxGpu {
  static async create(assets,name){if(!navigator.gpu)throw Error('WEBGPU_UNAVAILABLE');const adapter=await navigator.gpu.requestAdapter({powerPreference:'high-performance'});if(!adapter)throw Error('WEBGPU_ADAPTER_UNAVAILABLE');const device=await adapter.requestDevice({requiredFeatures:adapter.features.has('timestamp-query')?['timestamp-query']:[],requiredLimits:{maxStorageBufferBindingSize:adapter.limits.maxStorageBufferBindingSize,maxBufferSize:adapter.limits.maxBufferSize}})
    try{const[model,bytes]=await Promise.all([fetch(assets[`${name}.graph.json`]).then(r=>{if(!r.ok)throw Error('MODEL_GRAPH_FETCH_FAILED');return r.json()}),fetch(assets[name]).then(r=>{if(!r.ok)throw Error('MODEL_FETCH_FAILED');return r.arrayBuffer()})]);const result=new MdxGpu(device,adapter,model,bytes);await result.prepare();return result}catch(error){device.destroy();throw error}}
  constructor(device,adapter,model,bytes){this.device=device;this.adapter={vendor:adapter.info.vendor,architecture:adapter.info.architecture,description:adapter.info.description};this.winoSize=adapter.info.vendor==='qualcomm'?4:2;this.model=model;this.bytes=bytes;this.buffers=new Set();this.values=new Map();this.steps=[];this.pipelineCache=new Map();this.profileSupported=adapter.features.has('timestamp-query');this.lost=undefined;device.lost.then(info=>{this.lost=Error(`WEBGPU_DEVICE_LOST:${info.reason}:${info.message}`)})}
  buffer(size,usage=GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_DST|GPUBufferUsage.COPY_SRC){const b=this.device.createBuffer({size:Math.max(16,Math.ceil(size/16)*16),usage});this.buffers.add(b);return b}
  floats(id){const t=this.model.initializers[id];if(!t)throw Error(`MODEL_WEIGHT_MISSING:${id}`);if(t.values)return Float32Array.from(t.values);const raw=new Uint8Array(this.bytes,t.offset,t.length*4);return new Float32Array(raw.slice().buffer)}
  upload(data){const b=this.buffer(data.byteLength);this.device.queue.writeBuffer(b,0,data);return b}
  async pipeline(code,count,uniform=[]){let pipeline=this.pipelineCache.get(code);if(!pipeline){const group=this.device.createBindGroupLayout({entries:Array.from({length:count},(_,binding)=>({binding,visibility:GPUShaderStage.COMPUTE,buffer:{type:uniform.includes(binding)?'uniform':binding===count-1?'storage':'read-only-storage'}}))});pipeline=this.device.createComputePipelineAsync({layout:this.device.createPipelineLayout({bindGroupLayouts:[group]}),compute:{module:this.device.createShaderModule({code}),entryPoint:'main'}});this.pipelineCache.set(code,pipeline)}return pipeline}
  async prepare(){const{model}=this,shapes=model.shapes,inputShape=shapes[model.input];if(inputShape.length!==4||inputShape[0]!==1)throw Error('MDX_STATIC_BATCH_REQUIRED');this.input=this.buffer(count(inputShape)*4);this.uploadInput=this.buffer(count(inputShape)*4);this.values.set(model.input,{buffer:this.input,shape:inputShape});
    const first=constants(inputShape),inputCode=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<storage,read_write> y:array<f32>;@compute @workgroup_size(256) fn main(@builtin(global_invocation_id) g:vec3<u32>){let i=g.x+g.y*262144u;if(i>=${u(count(inputShape))}){return;}let c=i%${u(first.C)};let at=i/${u(first.C)};y[i]=x[c*${u(first.H*first.W)}+at];}`;
    this.inputStep=await this.step(inputCode,[this.uploadInput,this.input],[Math.ceil(count(inputShape)/256),1,1]);
    this.zero=this.upload(new Float32Array(4));const lastUse=new Map();model.nodes.forEach((n,i)=>n.inputs.forEach(id=>lastUse.set(id,i)));lastUse.set(model.output,model.nodes.length);const pool=[];
    const tile=this.winoSize,alpha=tile+2,planes=alpha*alpha;let xBytes=16,mBytes=16;for(const n of model.nodes)if(isWinograd(n,model)){const x=model.shapes[n.inputs[0]],tiles=x[0]*Math.ceil(n.shape[2]/tile)*Math.ceil(n.shape[3]/tile),capacity=Math.min(tile===4?4096:8192,tiles);xBytes=Math.max(xBytes,capacity*x[1]*planes*4);mBytes=Math.max(mBytes,capacity*n.shape[1]*planes*4)}this.winoX=this.buffer(xBytes);this.winoM=this.buffer(mBytes)
    for(let index=0;index<model.nodes.length;index++){const node=model.nodes[index],x=this.values.get(node.inputs[0]);if(!x)throw Error(`MODEL_INPUT_MISSING:${node.name}`);const length=count(node.shape),size=length*4,slot=pool.find(s=>s.free&&s.size>=size),output=slot?(slot.free=false,slot):{buffer:this.buffer(size),size,free:false};if(!slot)pool.push(output);this.values.set(node.output,{buffer:output.buffer,shape:node.shape,slot:output});const step=await this.compile(node,x,output.buffer);this.steps.push(...(Array.isArray(step)?step:[step]));
      for(const id of node.inputs)if(lastUse.get(id)===index){const value=this.values.get(id);if(value?.slot)value.slot.free=true;}
    }
    const final=this.values.get(model.output),s=constants(final.shape);this.output=this.buffer(count(final.shape)*4);this.readback=this.buffer(count(final.shape)*4,GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST);this.outputBytes=count(final.shape)*4;
    const code=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<storage,read_write> y:array<f32>;@compute @workgroup_size(256) fn main(@builtin(global_invocation_id) g:vec3<u32>){let i=g.x+g.y*262144u;if(i>=${u(count(final.shape))}){return;}let c=i/${u(s.H*s.W)};let at=i%${u(s.H*s.W)};y[i]=x[at*${u(s.C)}+c];}`;this.outputStep=await this.step(code,[final.buffer,this.output],[Math.ceil(count(final.shape)/256),1,1]);this.bytes=undefined
    const all=[{name:'InputLayout',op:'Transpose'},...this.steps,{name:'OutputLayout',op:'Transpose'}],ops=new Map(model.nodes.map(n=>[n.name,n.op]));this.profileGroups=[];this.profilePoints=[]
    for(let i=0;i<all.length;i++){const name=all[i].name.split('/')[0],previous=this.profileGroups.at(-1);if(previous?.name!==name){if(i)this.profilePoints[i-1].last=true;this.profileGroups.push({name,op:ops.get(name)??all[i].op});this.profilePoints.push({group:this.profileGroups.length-1,first:true,last:false})}else this.profilePoints.push({group:this.profileGroups.length-1,first:false,last:false})}this.profilePoints.at(-1).last=true
  }
  async step(code,buffers,dispatch,uniform=[]){const pipeline=await this.pipeline(code,buffers.length,uniform),layout=pipeline.getBindGroupLayout(0),group=this.device.createBindGroup({layout,entries:buffers.map((buffer,binding)=>({binding,resource:{buffer}}))});return{pipeline,group,dispatch}}
  async winograd(node,x,out){
    const s=constants(x.shape),o=constants(node.shape),pads=node.attributes.pads??[0,0,0,0],tile=this.winoSize,alpha=tile+2,planes=alpha*alpha,tileH=Math.ceil(o.H/tile),tileW=Math.ceil(o.W/tile),tiles=o.N*tileH*tileW,capacity=Math.min(tile===4?4096:8192,tiles),raw=this.floats(node.inputs[1]),packed=new Float32Array(planes*s.C*o.C)
    // Lavin & Gray, Fast Algorithms for CNNs, F(2,3)/F(4,3). Arithmetic and storage remain FP32.
    const G=tile===2?[[1,0,0],[.5,.5,.5],[.5,-.5,.5],[0,0,1]]:[[.25,0,0],[-1/6,-1/6,-1/6],[-1/6,1/6,-1/6],[1/24,1/12,1/6],[1/24,-1/12,1/6],[0,0,1]],B=tile===2?[[1,0,-1,0],[0,1,1,0],[0,-1,1,0],[0,1,0,-1]]:[[4,0,-5,0,1,0],[0,-4,-4,1,1,0],[0,4,-4,-1,1,0],[0,-2,-1,2,1,0],[0,2,-1,-2,1,0],[0,4,0,-5,0,1]],A=tile===2?[[1,1,1,0],[0,1,-1,-1]]:[[1,1,1,1,1,0],[0,1,-1,2,-2,0],[0,1,1,4,4,0],[0,1,-1,8,-8,1]]
    const linear=(row,values)=>row.flatMap((v,i)=>v===0?[]:[`${v<0?'-':'+'}${Math.abs(v)===1?'':`${Math.abs(v)}.0*`}${values[i]}`]).join('').replace(/^\+/,'')
    for(let oc=0;oc<o.C;oc++)for(let ic=0;ic<s.C;ic++)for(let a=0;a<alpha;a++)for(let b=0;b<alpha;b++){let v=0;for(let h=0;h<3;h++)for(let w=0;w<3;w++)v+=G[a][h]*raw[((oc*s.C+ic)*3+h)*3+w]*G[b][w];packed[((a*alpha+b)*s.C+ic)*o.C+oc]=v}
    const weights=this.upload(packed),bias=this.upload(node.inputs[2]?this.floats(node.inputs[2]):new Float32Array(o.C)),normData=new Float32Array(o.C*2);for(let c=0;c<o.C;c++)normData[c*2]=1
    if(node.normalization){const[scale,b,mean,variance]=node.normalization.inputs.map(id=>this.floats(id));for(let c=0;c<o.C;c++){const factor=scale[c]/Math.sqrt(variance[c]+node.normalization.epsilon);normData[c*2]=factor;normData[c*2+1]=b[c]-mean[c]*factor}}
    const norm=this.upload(normData)
    let transform='';for(let h=0;h<alpha;h++)for(let w=0;w<alpha;w++)transform+=`let d${h}${w}=readPixel(i32(th*${u(tile)})-${pads[0]}+${h},i32(tw*${u(tile)})-${pads[1]}+${w},batch,c);`
    for(let h=0;h<alpha;h++)for(let w=0;w<alpha;w++)transform+=`let t${h}${w}=${linear(B[h],Array.from({length:alpha},(_,k)=>`d${k}${w}`))};`
    for(let h=0;h<alpha;h++)for(let w=0;w<alpha;w++)transform+=`y[${u((h*alpha+w)*capacity*s.C)}+local*${u(s.C)}+c]=${linear(B[w],Array.from({length:alpha},(_,k)=>`t${h}${k}`))};`
    const inputCode=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<uniform> config:vec4<u32>;@group(0) @binding(2) var<storage,read_write> y:array<f32>;
fn readPixel(h:i32,w:i32,n:u32,c:u32)->f32{if(h<0||w<0||h>=${s.H}||w>=${s.W}){return 0.;}return x[((n*${u(s.H)}+u32(h))*${u(s.W)}+u32(w))*${u(s.C)}+c];}
@compute @workgroup_size(256) fn main(@builtin(global_invocation_id) g:vec3<u32>){let i=g.x;if(i>=config.y*${u(s.C)}){return;}let local=i/${u(s.C)};let c=i%${u(s.C)};let tile=config.x+local;let th=tile/${u(tileW)}%${u(tileH)};let tw=tile%${u(tileW)};let batch=tile/${u(tileH*tileW)};${transform}}`
    const matrixCode=matrixShader({M:capacity,N:o.C,K:s.C,readA:`v=x[(g.z*${u(capacity)}+r)*${u(s.C)}+k];`,readB:`z=w[(g.z*${u(s.C)}+kk)*${u(o.C)}+c];`,write:`y[(g.z*${u(capacity)}+r)*${u(o.C)}+c]=value;`,epilogue:'',unroll:this.adapter.vendor!=='qualcomm'})
    const matrix=await this.step(matrixCode,[this.winoX,weights,this.zero,this.zero,this.winoM],[Math.ceil(o.C/32),Math.ceil(capacity/32),planes])
    let inverse='';for(let h=0;h<alpha;h++)for(let w=0;w<alpha;w++)inverse+=`let m${h}${w}=x[${u((h*alpha+w)*capacity*o.C)}+local*${u(o.C)}+c];`
    for(let h=0;h<tile;h++)for(let w=0;w<alpha;w++)inverse+=`let a${h}${w}=${linear(A[h],Array.from({length:alpha},(_,k)=>`m${k}${w}`))};`
    for(let h=0;h<tile;h++)for(let w=0;w<tile;w++)inverse+=`{let oh=th*${u(tile)}+${h}u;let ow=tw*${u(tile)}+${w}u;if(oh<${u(o.H)}&&ow<${u(o.W)}){var value=(${linear(A[w],Array.from({length:alpha},(_,k)=>`a${h}${k}`))})+b[c];${node.normalization?'value=value*norm[c*2u]+norm[c*2u+1u];':''}${node.relu?'value=max(value,0.);':''}y[((batch*${u(o.H)}+oh)*${u(o.W)}+ow)*${u(o.C)}+c]=value;}}`
    const outputCode=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<uniform> config:vec4<u32>;@group(0) @binding(2) var<storage,read> b:array<f32>;@group(0) @binding(3) var<storage,read> norm:array<f32>;@group(0) @binding(4) var<storage,read_write> y:array<f32>;
@compute @workgroup_size(256) fn main(@builtin(global_invocation_id) g:vec3<u32>){let i=g.x;if(i>=config.y*${u(o.C)}){return;}let local=i/${u(o.C)};let c=i%${u(o.C)};let tile=config.x+local;let th=tile/${u(tileW)}%${u(tileH)};let tw=tile%${u(tileW)};let batch=tile/${u(tileH*tileW)};${inverse}}`
    const steps=[];for(let start=0;start<tiles;start+=capacity){const take=Math.min(capacity,tiles-start),config=this.buffer(16,GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST);this.device.queue.writeBuffer(config,0,new Uint32Array([start,take,0,0]));steps.push({...await this.step(inputCode,[x.buffer,config,this.winoX],[Math.ceil(take*s.C/256),1,1],[1]),name:node.name+'/InputTransform',op:'WinogradInput'},{...matrix,dispatch:[Math.ceil(o.C/32),Math.ceil(take/32),planes],name:node.name+'/Multiply',op:'WinogradMatMul'},{...await this.step(outputCode,[this.winoM,config,bias,norm,out],[Math.ceil(take*o.C/256),1,1],[1]),name:node.name+'/OutputTransform',op:'WinogradOutput'})}
    return steps
  }
  async matmul(node,input,out){
    const s=constants(input.shape),o=constants(node.shape),M=o.W,N=o.C,K=s.W,packed=this.floats(node.inputs[1]),norm=new Float32Array(N*2);for(let c=0;c<N;c++)norm[c*2]=1
    if(node.normalization){const[scale,bias,mean,variance]=node.normalization.inputs.map(id=>this.floats(id));for(let c=0;c<N;c++){const f=scale[c]/Math.sqrt(variance[c]+node.normalization.epsilon);norm[c*2]=f;norm[c*2+1]=bias[c]-mean[c]*f}}
    if(M%4||N%4)throw Error('MDX_MATMUL_VECTOR_SHAPE_UNSUPPORTED')
    const stores=Array.from({length:4},(_,r)=>`{let r=baseRow+l.y*4u+${r}u;if(r<${u(M)}){var value=s${r};${node.normalization?'value=value*scale+shift;':''}${node.relu?'value=max(value,vec4<f32>(0.));':''}y[(plane*${u(M)}+r)*${u(N/4)}+baseCol+l.x]=value;}}`).join('')
    const normVector=offset=>`vec4<f32>(${Array.from({length:4},(_,j)=>`norm[(baseCol*4u+l.x*4u+${j}u)*2u+${offset}u]`).join(',')})`
    const code=`@group(0) @binding(0) var<storage,read> weights:array<vec4<f32>>;@group(0) @binding(1) var<storage,read> input:array<vec4<f32>>;@group(0) @binding(2) var<storage,read> norm:array<f32>;@group(0) @binding(3) var<uniform> config:vec4<u32>;@group(0) @binding(4) var<storage,read_write> y:array<vec4<f32>>;
var<workgroup> aa:array<vec4<f32>,256>;var<workgroup> bb:array<vec4<f32>,256>;
@compute @workgroup_size(8,8) fn main(@builtin(local_invocation_id) l:vec3<u32>,@builtin(workgroup_id) g:vec3<u32>){
let plane=g.z+config.x;let lane=l.y*8u+l.x;let baseRow=g.y*32u;let baseCol=g.x*8u;var s0=vec4<f32>(0.);var s1=vec4<f32>(0.);var s2=vec4<f32>(0.);var s3=vec4<f32>(0.);
for(var base=0u;base<${u(K)};base+=32u){for(var t=lane;t<256u;t+=64u){let k=base+t/8u;let r=baseRow/4u+t%8u;var a=vec4<f32>(0.);if(k<${u(K)}&&r<${u(M/4)}){a=weights[k*${u(M/4)}+r];}aa[t]=a;let c=baseCol+t%8u;var b=vec4<f32>(0.);if(k<${u(K)}&&c<${u(N/4)}){b=input[(plane*${u(K)}+k)*${u(N/4)}+c];}bb[t]=b;}workgroupBarrier();
for(var k=0u;k<${u(Math.min(32,K))};k++){let a=aa[k*8u+l.y];let b=bb[k*8u+l.x];s0=fma(vec4<f32>(a.x),b,s0);s1=fma(vec4<f32>(a.y),b,s1);s2=fma(vec4<f32>(a.z),b,s2);s3=fma(vec4<f32>(a.w),b,s3);}workgroupBarrier();}
if(baseCol+l.x>=${u(N/4)}){return;}${node.normalization?`let scale=${normVector(0)};let shift=${normVector(1)};`:''}${stores}}
`
    const weights=this.upload(packed),normalization=this.upload(norm),steps=[]
    for(let plane=0;plane<s.N*s.H;plane+=64){const config=this.buffer(16,GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST);this.device.queue.writeBuffer(config,0,new Uint32Array([plane,0,0,0]));steps.push({...await this.step(code,[weights,input.buffer,normalization,config,out],[Math.ceil(N/32),Math.ceil(M/32),Math.min(64,s.N*s.H-plane)],[3]),name:node.name+'/Slice',op:node.op})}
    return steps
  }
  async compile(node,x,out){if(node.op==='MatMul')return this.matmul(node,x,out);if(isWinograd(node,this.model))return this.winograd(node,x,out);const a=node.attributes??{},s=constants(x.shape),o=constants(node.shape),weights=node.inputs[1]&&this.model.initializers[node.inputs[1]],num=count(node.shape);let code,dispatch,bindings
    if(node.op==='Conv'||node.op==='ConvTranspose'){
      const raw=this.floats(node.inputs[1]),norm=new Float32Array(o.C*2);for(let c=0;c<o.C;c++)norm[c*2]=1
      if(node.normalization){const[scale,bias,mean,variance]=node.normalization.inputs.map(id=>this.floats(id));for(let c=0;c<o.C;c++){const f=scale[c]/Math.sqrt(variance[c]+node.normalization.epsilon);norm[c*2]=f;norm[c*2+1]=bias[c]-mean[c]*f}}
      let packed,bias,M,N,K,readA,readB,write,channel,planes=1
        const kh=weights.shape[2],kw=weights.shape[3],stride=a.strides??[1,1],pads=a.pads??[0,0,0,0],d=a.dilations??[1,1];M=o.N*o.H*o.W;N=o.C;K=s.C*kh*kw;packed=new Float32Array(K*o.C);bias=node.inputs[2]?this.floats(node.inputs[2]):new Float32Array(o.C)
        for(let ic=0;ic<s.C;ic++)for(let h=0;h<kh;h++)for(let w=0;w<kw;w++)for(let oc=0;oc<o.C;oc++){const k=(h*kw+w)*s.C+ic;packed[k*o.C+oc]=node.op==='Conv'?raw[((oc*s.C+ic)*kh+h)*kw+w]:raw[((ic*o.C+oc)*kh+h)*kw+w]}
        const splitTranspose=node.op==='ConvTranspose'&&kh===2&&kw===2&&stride.every(v=>v===2)&&pads.every(v=>v===0)&&d.every(v=>v===1);
        const coords=`let ic=k%${u(s.C)};let kernel=k/${u(s.C)};let fh=kernel/${u(kw)};let fw=kernel%${u(kw)};let oh=r/${u(o.W)}%${u(o.H)};let ow=r%${u(o.W)};let batch=r/${u(o.H*o.W)};`
        if(node.op==='Conv')readA=coords+`let ih=i32(oh*${u(stride[0])}+fh*${u(d[0])})-${pads[0]};let iw=i32(ow*${u(stride[1])}+fw*${u(d[1])})-${pads[1]};if(ih>=0&&iw>=0&&ih<${s.H}&&iw<${s.W}){v=x[((batch*${u(s.H)}+u32(ih))*${u(s.W)}+u32(iw))*${u(s.C)}+ic];}`
        else readA=coords+`let hh=i32(oh)+${pads[0]}-i32(fh*${u(d[0])});let ww=i32(ow)+${pads[1]}-i32(fw*${u(d[1])});if(hh>=0&&ww>=0&&hh%${stride[0]}==0&&ww%${stride[1]}==0){let ih=u32(hh)/${u(stride[0])};let iw=u32(ww)/${u(stride[1])};if(ih<${u(s.H)}&&iw<${u(s.W)}){v=x[((batch*${u(s.H)}+ih)*${u(s.W)}+iw)*${u(s.C)}+ic];}}`
        readB=`z=w[kk*${u(o.C)}+c];`;channel='c';write=`y[r*${u(o.C)}+c]=value;`;
        if(splitTranspose){M=s.N*s.H*s.W;K=s.C;planes=4;readA=`v=x[r*${u(s.C)}+k];`;readB=`z=w[(g.z*${u(s.C)}+kk)*${u(o.C)}+c];`;write=`let ih=r/${u(s.W)}%${u(s.H)};let iw=r%${u(s.W)};let batch=r/${u(s.H*s.W)};let oh=ih*2u+g.z/2u;let ow=iw*2u+g.z%2u;y[((batch*${u(o.H)}+oh)*${u(o.W)}+ow)*${u(o.C)}+c]=value;`}
      code=matrixShader({M,N,K,readA,readB,write,unroll:this.adapter.vendor!=='qualcomm',epilogue:`let channel=${channel};value+=b[channel];${node.normalization?'value=value*norm[channel*2u]+norm[channel*2u+1u];':''}${node.relu?'value=max(value,0.);':''}`});bindings=[x.buffer,this.upload(packed),this.upload(bias),this.upload(norm),out];dispatch=[Math.ceil(N/32),Math.ceil(M/32),planes]
    }else{
      const head=`@group(0) @binding(0) var<storage,read> x:array<f32>;@group(0) @binding(1) var<storage,read> b:array<f32>;@group(0) @binding(2) var<storage,read_write> y:array<f32>;@compute @workgroup_size(256) fn main(@builtin(global_invocation_id) g:vec3<u32>){let i=g.x+g.y*262144u;if(i>=${u(num)}){return;}`;let body
      if(node.op==='Transpose'){const perm=a.perm;if(perm.join(',')!=='0,1,3,2')throw Error('MDX_TRANSPOSE_UNSUPPORTED');body=`let c=i%${u(o.C)};let at=i/${u(o.C)};let h=at/${u(o.W)}%${u(o.H)};let w=at%${u(o.W)};let n=at/${u(o.H*o.W)};y[i]=x[((n*${u(s.H)}+w)*${u(s.W)}+h)*${u(s.C)}+c];`}
      else if(node.op==='Relu')body='y[i]=max(x[i],0.);'
      else if(node.op==='BatchNormalization'){const[scale,bias,mean,variance]=node.inputs.slice(1).map(id=>this.floats(id)),combined=new Float32Array(o.C*2);for(let c=0;c<o.C;c++){const v=scale[c]/Math.sqrt(variance[c]+(a.epsilon??1e-5));combined[c*2]=v;combined[c*2+1]=bias[c]-mean[c]*v}bindings=[x.buffer,this.upload(combined),out];body=`let c=i%${u(o.C)};y[i]=x[i]*b[c*2u]+b[c*2u+1u];`}
      else if(node.op==='Add'||node.op==='Mul'){let other=this.values.get(node.inputs[1]);if(!other){const data=this.floats(node.inputs[1]);other={buffer:this.upload(data),shape:weights.shape}}const shape=other.shape;let index;if(count(shape)===1)index='0u';else if(shape.join(',')===node.shape.join(','))index='i';else if(shape.length===4&&shape[0]===1&&shape[2]===1&&shape[3]===1&&shape[1]===o.C)index=`i%${u(o.C)}`;else throw Error('MDX_BROADCAST_UNSUPPORTED');bindings=[x.buffer,other.buffer,out];body=`y[i]=x[i]${node.op==='Add'?'+':'*'}b[${index}];`}
      else throw Error(`MDX_OPERATOR_UNSUPPORTED:${node.op}`)
      code=head+body+'}';bindings??=[x.buffer,this.zero,out];dispatch=[Math.min(1024,Math.ceil(num/256)),Math.ceil(num/256/1024),1]
    }
    return {...await this.step(code,bindings,dispatch),name:node.name,op:node.op}
  }
  setProfiling(enabled){this.profiling=enabled&&this.profileSupported;if(this.profiling&&!this.queries){const count=this.profileGroups.length*2;this.queries=this.device.createQuerySet({type:'timestamp',count});this.queryResolve=this.buffer(count*8,GPUBufferUsage.QUERY_RESOLVE|GPUBufferUsage.COPY_SRC);this.queryRead=this.buffer(count*8,GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST)}return this.profiling}
  encode(encoder,step,index){const point=this.profilePoints[index],pass=encoder.beginComputePass(this.profiling&&(point.first||point.last)?{timestampWrites:{querySet:this.queries,beginningOfPassWriteIndex:point.first?point.group*2:undefined,endOfPassWriteIndex:point.last?point.group*2+1:undefined}}:{});pass.setPipeline(step.pipeline);pass.setBindGroup(0,step.group);pass.dispatchWorkgroups(...step.dispatch);pass.end()}
  async run(spectrum,signal){if(this.lost)throw this.lost;if(signal?.aborted)throw new DOMException('Cancelled','AbortError');const t=performance.now();this.device.queue.writeBuffer(this.uploadInput,0,spectrum);let encoder=this.device.createCommandEncoder();this.encode(encoder,this.inputStep,0)
    // Wait every four dispatches so video submission can interleave without changing FP32 kernels or output.
    for(let i=0;i<this.steps.length;i++){this.encode(encoder,this.steps[i],i+1);this.device.queue.submit([encoder.finish()]);if((i+1)%4===0){await this.device.queue.onSubmittedWorkDone();if(this.lost)throw this.lost;if(signal?.aborted)throw new DOMException('Cancelled','AbortError')}encoder=this.device.createCommandEncoder()}
    this.encode(encoder,this.outputStep,this.steps.length+1);if(this.profiling){const count=this.profileGroups.length*2;encoder.resolveQuerySet(this.queries,0,count,this.queryResolve,0);encoder.copyBufferToBuffer(this.queryResolve,0,this.queryRead,0,count*8);}encoder.copyBufferToBuffer(this.output,0,this.readback,0,this.outputBytes);this.device.queue.submit([encoder.finish()]);await this.readback.mapAsync(GPUMapMode.READ);try{if(signal?.aborted)throw new DOMException('Cancelled','AbortError');const data=new Float32Array(this.readback.getMappedRange()).slice();this.lastInferenceMs=performance.now()-t;if(this.profiling){await this.queryRead.mapAsync(GPUMapMode.READ);try{const times=new BigUint64Array(this.queryRead.getMappedRange());this.lastProfile=this.profileGroups.map((step,i)=>({name:step.name,op:step.op,gpuMs:Number(times[i*2+1]-times[i*2])/1e6}))}finally{this.queryRead.unmap()}}return data}finally{this.readback.unmap()}}
  dispose(){this.queries?.destroy();for(const b of this.buffers)b.destroy();this.buffers.clear();this.device.destroy()}
}
