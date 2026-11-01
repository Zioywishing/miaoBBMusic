// Build-time model metadata only: no inference, execution probes or quality tests.
import {createRequire} from 'node:module'
import {createHash} from 'node:crypto'
const require=createRequire(new URL('../../plugins/separation/package.json',import.meta.url)),{onnx}=require(new URL('../../plugins/separation/node_modules/onnxruntime-web/lib/onnxjs/ort-schema/protobuf/onnx.js',import.meta.url).pathname)
const size=d=>d.reduce((a,b)=>a*b,1)
export function compileMdxModel(bytes){
  const model=onnx.ModelProto.decode(bytes),g=model.graph,initializers={},shapes={}
  for(const t of g.initializer){const shape=t.dims.map(Number);if(t.dataType!==1)throw Error(`MDX initializer must be FP32: ${t.name}`);const count=size(shape)
    initializers[t.name]=t.rawData.length?{shape,offset:t.rawData.byteOffset-bytes.byteOffset,length:count}:{shape,values:t.floatData};shapes[t.name]=shape
  }
  const input=g.input.find(i=>!initializers[i.name]);shapes[input.name]=input.type.tensorType.shape.dim.map(d=>Number(d.dimValue)||1)
  const consumers=new Map();for(const n of g.node)for(const id of n.input)consumers.set(id,(consumers.get(id)??0)+1)
  const normalized=g.node.map(n=>({name:n.name,op:n.opType,inputs:n.input,output:n.output[0],attributes:Object.fromEntries(n.attribute.map(a=>[a.name,a.ints.length?a.ints.map(Number):a.type===1?a.f:Number(a.i)]))}))
  for(const n of normalized){const a=n.attributes,x=shapes[n.inputs[0]],w=shapes[n.inputs[1]];let out
    if(n.op==='Conv'||n.op==='ConvTranspose'){if(a.group!==undefined&&a.group!==1)throw Error('MDX_GROUP_UNSUPPORTED');const stride=a.strides??[1,1],pads=a.pads??[0,0,0,0],d=a.dilations??[1,1],op=a.output_padding??[0,0];out=[x[0],n.op==='Conv'?w[0]:w[1],0,0];for(let k=0;k<2;k++)out[k+2]=n.op==='Conv'?Math.floor((x[k+2]+pads[k]+pads[k+2]-d[k]*(w[k+2]-1)-1)/stride[k])+1:(x[k+2]-1)*stride[k]-pads[k]-pads[k+2]+d[k]*(w[k+2]-1)+op[k]+1}
    else if(n.op==='MatMul')out=[...x.slice(0,-1),w[w.length-1]]
    else if(n.op==='Transpose')out=a.perm.map(i=>x[i])
    else if(n.op==='Add'||n.op==='Mul'){const rank=Math.max(x.length,w.length),xx=[...Array(rank-x.length).fill(1),...x],ww=[...Array(rank-w.length).fill(1),...w];out=xx.map((v,i)=>{if(v!==ww[i]&&v!==1&&ww[i]!==1)throw Error('MDX_BROADCAST_UNSUPPORTED');return Math.max(v,ww[i])})}
    else if(n.op==='Relu'||n.op==='BatchNormalization')out=[...x]
    else throw Error(`MDX_OPERATOR_UNSUPPORTED:${n.op}`)
    shapes[n.output]=out;n.shape=out
  }
  const nodes=[]
  for(let i=0;i<normalized.length;i++){const n=normalized[i];if(['Conv','ConvTranspose','MatMul'].includes(n.op)){
      let next=normalized[i+1];if(next?.op==='BatchNormalization'&&next.inputs[0]===n.output&&consumers.get(n.output)===1){n.normalization={inputs:next.inputs.slice(1),epsilon:next.attributes.epsilon??1e-5};n.output=next.output;n.shape=next.shape;i++;next=normalized[i+1]}
      if(next?.op==='Relu'&&next.inputs[0]===n.output&&consumers.get(n.output)===1){n.relu=true;n.output=next.output;n.shape=next.shape;i++}
    }nodes.push(n)
  }
  return{format:'mdx-fp32-v1',sourceSha256:createHash('sha256').update(bytes).digest('hex'),input:input.name,output:g.output[0].name,initializers,shapes,nodes}
}
