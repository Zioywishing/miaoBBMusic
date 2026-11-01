//! Plugin-private WASM DSP. No application, decoder, network or platform imports.
use rustfft::{Fft, FftPlannerWasmSimd, num_complex::Complex32};
use std::{sync::Arc, collections::HashMap};
use core::arch::wasm32::*;
const FRAMES: usize = 256;
const HOP: usize = 1024;
const WINDOW: usize = (FRAMES - 1) * HOP;
struct Filter { weights: Vec<f32> }
pub struct Dsp {
    n: usize, bins: usize, forward: Arc<dyn Fft<f32>>, inverse: Arc<dyn Fft<f32>>,
    scratch: Vec<Complex32>, spectrum: Vec<Complex32>, window: Vec<f32>, normalizer: Vec<f32>, waves: [Vec<f32>; 2], filters: HashMap<(u32,u32),Filter>,
}
impl Dsp {
    fn new(n: usize,bins:usize)->Self {
        let mut planner=FftPlannerWasmSimd::<f32>::new().expect("WASM_SIMD_REQUIRED");let forward=planner.plan_fft_forward(n);let inverse=planner.plan_fft_inverse(n);
        let window:Vec<f32>=(0..n).map(|i|0.5-0.5*(2.*std::f32::consts::PI*i as f32/n as f32).cos()).collect();
        let mut normalizer=vec![0.;WINDOW+n];for f in 0..FRAMES {for i in 0..n {normalizer[f*HOP+i]+=window[i]*window[i];}}
        let scratch=vec![Complex32::default();forward.get_inplace_scratch_len().max(inverse.get_inplace_scratch_len())];
        Self{n,bins,forward,inverse,scratch,spectrum:vec![Complex32::default();n],window,normalizer,waves:[vec![0.;WINDOW+n],vec![0.;WINDOW+n]],filters:HashMap::new()}
    }
    fn stft(&mut self,data:&[f32],output:&mut[f32]) {
        for c in 0..2 {for f in 0..FRAMES {for i in 0..self.n {
            let at=(f*HOP+i) as isize-(self.n/2) as isize;
            let at=if at<0 {-at} else if at>=WINDOW as isize {2*WINDOW as isize-2-at} else {at} as usize;
            self.spectrum[i]=Complex32::new(data[at*2+c]*self.window[i],0.);
        }self.forward.process_with_scratch(&mut self.spectrum,&mut self.scratch);
        for b in 0..self.bins {output[(c*2*self.bins+b)*FRAMES+f]=self.spectrum[b].re;output[((c*2+1)*self.bins+b)*FRAMES+f]=self.spectrum[b].im;}}}
    }
    fn istft(&mut self,data:&[f32],output:&mut[f32]) {
        self.waves[0].fill(0.);self.waves[1].fill(0.);
        for c in 0..2 {for f in 0..FRAMES {
            self.spectrum.fill(Complex32::default());for b in 0..self.bins {self.spectrum[b]=Complex32::new(data[(c*2*self.bins+b)*FRAMES+f],data[((c*2+1)*self.bins+b)*FRAMES+f]);}
            for b in 1..self.n/2 {self.spectrum[self.n-b]=self.spectrum[b].conj();}
            self.inverse.process_with_scratch(&mut self.spectrum,&mut self.scratch);
            for i in 0..self.n {self.waves[c][f*HOP+i]+=self.spectrum[i].re*self.window[i]/self.n as f32;}
        }}
        for i in 0..WINDOW {let at=i+self.n/2;let w=self.normalizer[at];for c in 0..2 {output[i*2+c]=if w>1e-8 {self.waves[c][at]/w} else {0.};}}
    }
    fn resample(&mut self,data:&[f32],input_rate:u32,output_rate:u32,output:&mut[f32]) {
        if input_rate==output_rate && output.len()==data.len() {output.copy_from_slice(data);return;}
        let filter=self.filters.entry((input_rate,output_rate)).or_insert_with(|| {
            let mut weights=vec![0.;1024*40];let cutoff=(output_rate as f64/input_rate as f64).min(1.)*0.94;
            for p in 0..1024 {let mut total=0.;for tap in 0..40 {let d=tap as f64-19.-p as f64/1024.;let x=d*cutoff;let w=0.42+0.5*(std::f64::consts::PI*d/20.).cos()+0.08*(2.*std::f64::consts::PI*d/20.).cos();let v=(if x.abs()<1e-12 {1.} else {(std::f64::consts::PI*x).sin()/(std::f64::consts::PI*x)})*cutoff*w;weights[p*40+tap]=v as f32;total+=v;}
                for tap in 0..40 {weights[p*40+tap]/=total as f32;}}
            Filter{weights}
        });
        let frames=data.len()/2;
        for i in 0..output.len()/2 {let pos=i as f64*input_rate as f64/output_rate as f64;let center=pos.floor() as isize;let phase=(((pos-center as f64)*1024.).floor() as usize).min(1023);let weights=&filter.weights[phase*40..phase*40+40];
            let (left,right)=if center>=19 && center+20<frames as isize {
                // Two interleaved stereo taps per vector; bounds were checked once above.
                unsafe {let mut sum=f32x4_splat(0.);for tap in (0..40).step_by(2) {let samples=v128_load(data.as_ptr().add(((center-19) as usize+tap)*2) as *const v128);let w=f32x4(weights[tap],weights[tap],weights[tap+1],weights[tap+1]);sum=f32x4_add(sum,f32x4_mul(samples,w));}(f32x4_extract_lane::<0>(sum)+f32x4_extract_lane::<2>(sum),f32x4_extract_lane::<1>(sum)+f32x4_extract_lane::<3>(sum))}
            }else{let(mut l,mut r)=(0.,0.);for tap in 0..40 {let at=(center+tap as isize-19).clamp(0,frames as isize-1) as usize;l+=data[at*2]*weights[tap];r+=data[at*2+1]*weights[tap];}(l,r)};
            output[i*2]=left;output[i*2+1]=right;
        }
    }
}
#[unsafe(no_mangle)]pub extern "C" fn dsp_create(n:usize,bins:usize)->*mut Dsp {Box::into_raw(Box::new(Dsp::new(n,bins)))}
#[unsafe(no_mangle)]pub unsafe extern "C" fn dsp_destroy(p:*mut Dsp){unsafe{drop(Box::from_raw(p));}}
#[unsafe(no_mangle)]pub extern "C" fn dsp_alloc(len:usize)->*mut f32 {Box::into_raw(vec![0f32;len].into_boxed_slice()) as *mut f32}
#[unsafe(no_mangle)]pub unsafe extern "C" fn dsp_free(p:*mut f32,len:usize){unsafe{drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(p,len)));}}
#[unsafe(no_mangle)]pub unsafe extern "C" fn dsp_stft(p:*mut Dsp,input:*const f32,output:*mut f32){unsafe{let d=&mut*p;d.stft(std::slice::from_raw_parts(input,WINDOW*2),std::slice::from_raw_parts_mut(output,4*d.bins*FRAMES));}}
#[unsafe(no_mangle)]pub unsafe extern "C" fn dsp_istft(p:*mut Dsp,input:*const f32,output:*mut f32){unsafe{let d=&mut*p;d.istft(std::slice::from_raw_parts(input,4*d.bins*FRAMES),std::slice::from_raw_parts_mut(output,WINDOW*2));}}
#[unsafe(no_mangle)]pub unsafe extern "C" fn dsp_resample(p:*mut Dsp,input:*const f32,frames:usize,input_rate:u32,output_rate:u32,output:*mut f32,output_frames:usize){unsafe{(&mut*p).resample(std::slice::from_raw_parts(input,frames*2),input_rate,output_rate,std::slice::from_raw_parts_mut(output,output_frames*2));}}
