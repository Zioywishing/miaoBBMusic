import {it,expect} from 'vitest'
import {PresentationClock} from '@/playback/PresentationClock'
it('presents render-ahead audio smoothly using device timestamps and holds actual processing gaps',()=>{
 const clock=new PresentationClock();clock.reset(10)
 clock.update({state:'playing',startPosition:10,position:10.1,contextTime:5,produced:4410,sampleRate:44100,rate:1})
 expect(clock.sample(5.04).position).toBeCloseTo(10.04)
 clock.update({state:'buffering',startPosition:10.2,position:10.2,contextTime:5.2,produced:0,sampleRate:44100,rate:1})
 expect(clock.sample(5.1).state).toBe('playing');expect(clock.sample(5.15).position).toBeCloseTo(10.15)
 expect(clock.sample(5.3)).toEqual({position:10.2,state:'buffering'})
 clock.update({state:'playing',startPosition:10.2,position:10.3,contextTime:5.5,produced:4410,sampleRate:44100,rate:1})
 expect(clock.sample(5.4).position).toBeCloseTo(10.2);expect(clock.sample(5.6).position).toBeCloseTo(10.3)
})
it('maps rate changes at the render boundary and resets seek epochs',()=>{const clock=new PresentationClock();clock.reset(0);clock.update({state:'playing',startPosition:0,position:.1,contextTime:0,produced:4410,sampleRate:44100,rate:1});clock.update({state:'playing',startPosition:1,position:1.2,contextTime:1,produced:4410,sampleRate:44100,rate:2});expect(clock.sample(1.1).position).toBeCloseTo(1.2);clock.reset(50);expect(clock.sample(2)).toEqual({position:50,state:'buffering'})})
