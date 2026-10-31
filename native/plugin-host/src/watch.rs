//! One deadline for the currently executing native call, inspected externally
//! at low frequency. Idle/backpressure has no deadline and sends no heartbeat.
use std::{cell::RefCell,sync::{Arc,Mutex,OnceLock,atomic::{AtomicU64,AtomicUsize,Ordering}},time::{Duration,Instant}};
#[derive(Default)]
pub struct Watch {deadline:AtomicU64,current:AtomicUsize,names:Mutex<Vec<String>>}
thread_local! {static ACTIVE:RefCell<Option<Arc<Watch>>>=const {RefCell::new(None)};}
fn micros()->u64 {static ORIGIN:OnceLock<Instant>=OnceLock::new();ORIGIN.get_or_init(Instant::now).elapsed().as_micros().min(u64::MAX as u128) as u64+1}
pub fn install(watch:Arc<Watch>) {ACTIVE.with(|active|*active.borrow_mut()=Some(watch));}
pub fn register(name:&str)->usize {ACTIVE.with(|active|active.borrow().as_ref().map_or(0,|watch|{let mut names=watch.names.lock().unwrap();if let Some(index)=names.iter().position(|old|old==name) {index+1}else{names.push(name.into());names.len()}}))}
pub struct Call(Option<Arc<Watch>>);
impl Call {pub fn enter(id:usize,preparing:bool)->Self {let watch=ACTIVE.with(|active|active.borrow().clone());if let Some(watch)=&watch {watch.current.store(id,Ordering::Relaxed);watch.deadline.store(micros()+if preparing {300_000_000}else{120_000_000},Ordering::Release);}Self(watch)}}
impl Drop for Call {fn drop(&mut self) {if let Some(watch)=&self.0 {watch.deadline.store(0,Ordering::Release);}}}
impl Watch {pub fn expired(&self)->Option<String> {let deadline=self.deadline.load(Ordering::Acquire);if deadline==0 || micros()<deadline {return None;}let id=self.current.load(Ordering::Relaxed);let names=self.names.lock().unwrap();Some(format!("NATIVE_CALL_TIMEOUT:{}",id.checked_sub(1).and_then(|index|names.get(index)).map(String::as_str).unwrap_or("graphPreparation")))}pub fn remaining(&self)->Option<Duration> {let deadline=self.deadline.load(Ordering::Acquire);(deadline!=0).then(||Duration::from_micros(deadline.saturating_sub(micros())))}}
