import { describe, it, expect } from 'vitest'
import {compilePlans,orderPlans,type PlannedSelection} from '@/playback/planner'
import {WebGraph,hostNode} from '@/playback/graph'
import type {AudioFrame,PlanOrder,PluginPlan} from '@plugin-sdk'
const plan=(id:string,order?:PlanOrder):PlannedSelection=>({selection:{pluginId:id,nodeId:'effect',instanceId:id},plan:{nodes:[{id:'effect',nodeId:'effect'}],edges:[],inputs:[{kind:'audio',to:{node:'effect',port:0}}],outputs:[{kind:'audio',from:{node:'effect',port:0}}],order}})
describe('plugin-designed processing plans',()=>{
 it('honours hard declarations and keeps activation or user list order for unconstrained plugins',()=>{
  expect(orderPlans([plan('b'),plan('a'),plan('c')]).map(p=>p.selection.pluginId)).toEqual(['b','a','c'])
  expect(orderPlans([plan('c',{after:['a']}),plan('b'),plan('a')]).map(p=>p.selection.pluginId)).toEqual(['b','a','c'])
  expect(orderPlans([plan('b',{stage:200}),plan('a',{stage:100}),plan('c',{stage:200})]).map(p=>p.selection.pluginId)).toEqual(['a','b','c'])
  expect(orderPlans([plan('b',{before:['not-installed']}),plan('a')]).map(p=>p.selection.pluginId)).toEqual(['b','a'])
 })
 it('rejects contradictory constraints rather than silently breaking plugin intent',()=>{
  expect(()=>orderPlans([plan('a',{after:['b']}),plan('b',{after:['a']})])).toThrow('PLUGIN_ORDER_CONFLICT')
  expect(()=>orderPlans([plan('a',{stage:1,after:['b']}),plan('b',{stage:2})])).toThrow('PLUGIN_ORDER_CONFLICT')
 })
 it('isolates local ids between instances and selects the plugin-declared output, not output zero',async()=>{
  const a=plan('a'),b=plan('b');a.plan.outputs[0]!.from.port=1
  const compiled=compilePlans([a,b]);expect(compiled.edges).toContainEqual({from:{node:'a/effect',port:1},to:{node:'b/effect',port:0}})
  const nodes=compiled.nodes.map(entry=>({...entry,descriptor:{id:'effect',name:'Effect',interface:'web-audio',abi:1,ports:{inputs:[{id:'in',kind:'audio' as const}],outputs:[{id:'first',kind:'audio' as const},{id:'second',kind:'audio' as const}]}},node:{process([input]:any[]){return[{...input,data:Float32Array.from(input.data,(v:number)=>v*.5)},{...input,data:Float32Array.from(input.data,(v:number)=>v*2)}]}}}))
  const frame:AudioFrame={kind:'audio',timestamp:1,sampleRate:48000,channels:2,frames:1,data:new Float32Array([.2,.4])}
  const output=await new WebGraph(nodes,compiled.edges).process(frame);if(output.kind==='audio')expect(output.data[0]).toBeCloseTo(.2)
  expect(frame.data[0]).toBeCloseTo(.2)
 })
 it('preserves plugin-owned branch/mix structure and updates owner parameters without replacing nodes',async()=>{
  const item=plan('branch');item.plan={nodes:[{id:'left',nodeId:'gain',parameters:{0:.5}},{id:'right',nodeId:'gain',parameters:{0:2}},{id:'blend',nodeId:'mix',host:true,parameters:{0:.25,1:.75}}],edges:[{from:{node:'left',port:0},to:{node:'blend',port:0}},{from:{node:'right',port:0},to:{node:'blend',port:1}}],inputs:[{kind:'audio',to:{node:'left',port:0}},{kind:'audio',to:{node:'right',port:0}}],outputs:[{kind:'audio',from:{node:'blend',port:0}}]}
  const compiled=compilePlans([item]),entries=compiled.nodes.map(entry=>entry.selection.pluginId==='$host'?{...entry,...hostNode('mix',2)}:{...entry,descriptor:{id:'gain',name:'Gain',interface:'web-audio',abi:1,ports:{inputs:[{id:'in',kind:'audio' as const}],outputs:[{id:'out',kind:'audio' as const}]}},node:{process([input]:any[],p:Record<string,number>){return[{...input,data:Float32Array.from(input.data,(v:number)=>v*p[0]!)}]}}})
  const graph=new WebGraph(entries,compiled.edges),frame:AudioFrame={kind:'audio',timestamp:0,sampleRate:48000,channels:2,frames:1,data:new Float32Array([.2,.4])},first=await graph.process(frame)
  if(first.kind==='audio')expect(first.data[0]).toBeCloseTo(.325)
  graph.parameters([{...item.selection,parameters:{0:1}}]);const second=await graph.process(frame);if(second.kind==='audio')expect(second.data[0]).toBeCloseTo(.2)
 })
 it('rejects foreign nodes and duplicate local ids before touching the current graph',()=>{
  const bad=plan('a');bad.plan.inputs[0]!.to.node='b/effect';expect(()=>compilePlans([bad])).toThrow('FOREIGN_NODE')
  const duplicate=plan('a');duplicate.plan.nodes.push({...duplicate.plan.nodes[0]!});expect(()=>compilePlans([duplicate])).toThrow('DUPLICATE_NODE')
 })
})
