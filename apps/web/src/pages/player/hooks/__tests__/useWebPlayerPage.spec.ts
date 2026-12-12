import {mount} from '@vue/test-utils'
import {createPinia,setActivePinia} from 'pinia'
import {defineComponent,h} from 'vue'
import {expect,it,vi} from 'vitest'
import {useWebPlayerPage} from '@/pages/player/hooks/useWebPlayerPage'
import {usePlayerStore} from '@/stores/player'
import type {NativeServices} from '@/services/NativeServices'

it('clears a runtime failure after a plugin change restores playback',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 const store=usePlayerStore();store.replace({sessionId:'test',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:true,quality:80})
 const base={state:'playing',desired:'playing',epoch:1,graphRevision:1,positionMs:1000,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 let snapshot:Record<string,unknown>={...base}
 const player={fullscreen:vi.fn(async(fullscreen:boolean)=>({fullscreen})),graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>({...base,state:'paused',desired:'paused'}),open:async()=>({...base,state:'paused',desired:'paused'}),play:async()=>snapshot,snapshot:vi.fn(async()=>snapshot),stop:async()=>({...base,state:'idle',desired:'paused'})}
 const services={player} as unknown as NativeServices
 const view=mount(defineComponent({setup(){const page=useWebPlayerPage(services);return()=>h('p',page.vm.value.playbackError)}}))
 try{await vi.advanceTimersByTimeAsync(1);expect(player.snapshot).toHaveBeenCalled();snapshot={...base,state:'error',error:'EXAMPLE_PLUGIN_FAILURE'};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toContain('暂时无法播放');snapshot={...base,positionMs:1100};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toBe('')}finally{view.unmount();vi.useRealTimers()}
})

it('plays inline and requests host fullscreen only after an explicit action, restoring even if entry is interrupted',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 const store=usePlayerStore();store.replace({sessionId:'fullscreen',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:false,quality:80})
 let finishEntry!:(value:{fullscreen:boolean})=>void
 const fullscreen=vi.fn((enabled:boolean,restore:boolean)=>restore?Promise.resolve({fullscreen:false}):new Promise<{fullscreen:boolean}>(resolve=>{finishEntry=resolve}))
 const state={state:'paused',desired:'paused',epoch:1,graphRevision:0,positionMs:0,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 const player={fullscreen,graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>state,open:async()=>state,snapshot:async()=>state,stop:async()=>state}
 let page!:ReturnType<typeof useWebPlayerPage>
 const view=mount(defineComponent({setup(){page=useWebPlayerPage({player} as unknown as NativeServices);return()=>h('div')}}))
 try{
  await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).not.toHaveBeenCalled();expect(page.vm.value.fullscreen).toBe(false);expect(store.attached).toBe(true)
  void page.actions.fullscreen();await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).toHaveBeenNthCalledWith(1,true,false);expect(page.vm.value.fullscreen).toBe(true)
  view.unmount();expect(fullscreen).toHaveBeenCalledTimes(1)
  finishEntry({fullscreen:true});await vi.advanceTimersByTimeAsync(1)
  expect(fullscreen).toHaveBeenNthCalledWith(2,false,true);expect(store.attached).toBe(false);expect(store.expanded).toBe(false)
 }finally{view.unmount();vi.useRealTimers()}
})

it('keeps inline player expansion independent from Android always-fullscreen system bars',async()=>{
 vi.useFakeTimers();setActivePinia(createPinia())
 usePlayerStore().replace({sessionId:'locked',videoId:'video',partId:'part',title:'Video',authorName:'Author',durationMs:60000,positionMs:0,playing:false,quality:80})
 const fullscreen=vi.fn(async()=>({fullscreen:true,locked:true}))
 const state={state:'paused',desired:'paused',epoch:1,graphRevision:0,positionMs:0,durationMs:60000,volume:1,rate:1,nodes:[],edges:null,error:null}
 const player={fullscreen,graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>state,open:async()=>state,snapshot:async()=>state,stop:async()=>state}
 let page!:ReturnType<typeof useWebPlayerPage>
 const view=mount(defineComponent({setup(){page=useWebPlayerPage({player} as unknown as NativeServices);return()=>h('div')}}))
 try{
  await vi.advanceTimersByTimeAsync(1);expect(fullscreen).not.toHaveBeenCalled();expect(page.vm.value.fullscreen).toBe(false)
  await page.actions.fullscreen();expect(page.vm.value.fullscreen).toBe(true)
  await page.actions.fullscreen();expect(page.vm.value.fullscreen).toBe(false)
  expect(fullscreen).toHaveBeenNthCalledWith(1,true,false);expect(fullscreen).toHaveBeenNthCalledWith(2,false,true)
 }finally{view.unmount();vi.useRealTimers()}
})
