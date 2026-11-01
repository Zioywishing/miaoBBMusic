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
 const player={graph:async()=>({nodes:[],edges:null}),attachVideo:async()=>{},detachVideo:async()=>{},pause:async()=>({...base,state:'paused',desired:'paused'}),open:async()=>({...base,state:'paused',desired:'paused'}),play:async()=>snapshot,snapshot:vi.fn(async()=>snapshot),stop:async()=>({...base,state:'idle',desired:'paused'})}
 const services={player} as unknown as NativeServices
 const view=mount(defineComponent({setup(){const page=useWebPlayerPage(services);return()=>h('p',page.vm.value.playbackError)}}))
 try{await vi.advanceTimersByTimeAsync(1);expect(player.snapshot).toHaveBeenCalled();snapshot={...base,state:'error',error:'EXAMPLE_PLUGIN_FAILURE'};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toContain('暂时无法播放');snapshot={...base,positionMs:1100};await vi.advanceTimersByTimeAsync(100);expect(view.text()).toBe('')}finally{view.unmount();vi.useRealTimers()}
})
