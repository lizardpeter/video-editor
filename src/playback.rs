//! Native desktop audio output. Prepare the shared mix off the UI thread, then use the
//! device's sample clock as the viewer's master. No decoding, locks or allocations in
//! the real-time data callback. The current preview cache is bounded to 256 MiB.
use anyhow::{bail,ensure,Context,Result};
use cpal::{traits::{DeviceTrait,HostTrait,StreamTrait},SampleFormat,Stream,StreamConfig};
use std::{path::PathBuf,sync::{Arc,mpsc::{self,Receiver,TryRecvError},atomic::{AtomicBool,AtomicU64,Ordering}},thread};
use crate::{Project,MediaKind,audio,native_audio};
const MAX_PCM_BYTES:u64=256*1024*1024;
pub type Prepared=Arc<[f32]>;
pub fn has_audio(p:&Project)->bool{p.clips.iter().any(|c|{let a=&p.assets[&c.asset];c.includes_audio()&&p.track_audible(c.track)&&c.gain>0.0&&(a.kind==MediaKind::Audio||a.kind==MediaKind::Video&&a.has_audio)})}
pub struct Preparation{cancel:Arc<AtomicBool>,rx:Receiver<std::result::Result<Prepared,String>>}
impl Preparation{
 pub fn start(p:Project,path:PathBuf)->Self{
  let (tx,rx)=mpsc::channel();let cancel=Arc::new(AtomicBool::new(false));let flag=cancel.clone();
  thread::spawn(move||{
   let result=(||->Result<Prepared>{
    let total=audio::sample_ceil(p.duration)?;let bytes=total.checked_mul(8).context("PCM size overflow")?;
    ensure!(bytes<=MAX_PCM_BYTES,"Audio preview exceeds 256 MiB; use silent preview or native export");
    let mut session=native_audio::Session::new_cancellable(&p,&path,Some(&flag))?;
    let mut pcm=Vec::new();pcm.try_reserve_exact((total*2) as usize).context("Allocate audio preview")?;
    let mut start=0;while start<total{
     ensure!(!flag.load(Ordering::Acquire),"Audio preparation cancelled");
     let n=(total-start).min(audio::BLOCK as u64) as usize;pcm.extend(session.block(start,n)?);start+=n as u64;
    }
    Ok(pcm.into())
   })().map_err(|e|format!("{e:#}"));let _=tx.send(result);
  });Self{cancel,rx}
 }
 pub fn poll(&self)->Option<std::result::Result<Prepared,String>>{match self.rx.try_recv(){Ok(v)=>Some(v),Err(TryRecvError::Empty)=>None,Err(TryRecvError::Disconnected)=>Some(Err("Audio preparation worker disconnected".into()))}}
}
impl Drop for Preparation{fn drop(&mut self){self.cancel.store(true,Ordering::Release);}}
/// Rational sample position: no cumulative floating-point timing drift when the device
/// runs at 44.1, 48, 96 kHz or other rates.
struct Cursor{pcm:Prepared,start:u64,device_frames:u64,rate:u32,end:u64}
impl Cursor{
 fn source_position(&self,frames:u64)->u64{
  self.start.saturating_add(((u128::from(frames)*u128::from(audio::RATE))/u128::from(self.rate)).min(u128::from(u64::MAX)) as u64).min(self.end)
 }
 fn next(&mut self)->[f32;2]{
  let numerator=u128::from(self.device_frames)*u128::from(audio::RATE);let i=self.source_position(self.device_frames) as usize;
  self.device_frames=self.device_frames.saturating_add(1);
  let total=self.end as usize;if i>=total{return [0.0,0.0]}
  let next=(i+1).min(total-1);let t=(numerator%u128::from(self.rate)) as f32/self.rate as f32;
  [self.pcm[i*2]+(self.pcm[next*2]-self.pcm[i*2])*t,self.pcm[i*2+1]+(self.pcm[next*2+1]-self.pcm[i*2+1])*t]
 }
}
pub struct Playback{_stream:Stream,position:Arc<AtomicU64>,failed:Arc<AtomicBool>,total:u64,pub device_rate:u32,pub channels:u16}
impl Playback{
 pub fn start(pcm:Prepared,start:u64)->Result<Self>{
  Self::interval(pcm,start,None)
 }
 pub fn interval(pcm:Prepared,start:u64,end:Option<u64>)->Result<Self>{
  let frames=(pcm.len()/2) as u64;
  let total=end.unwrap_or(frames).min(frames);
  ensure!(pcm.len()%2==0&&start<total,"Invalid playback interval");
  let host=cpal::default_host();let device=host.default_output_device().context("No default audio output device")?;
  let supported=device.default_output_config().context("Default audio output format")?;
  let config:StreamConfig=supported.config();ensure!(config.channels>0&&config.sample_rate.0>0,"Invalid audio device configuration");
  let position=Arc::new(AtomicU64::new(start));let failed=Arc::new(AtomicBool::new(false));
  let stream=match supported.sample_format(){
   SampleFormat::F32=>build::<f32>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::F64=>build::<f64>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::I8=>build::<i8>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::I16=>build::<i16>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::I32=>build::<i32>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::I64=>build::<i64>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::U8=>build::<u8>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::U16=>build::<u16>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::U32=>build::<u32>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   SampleFormat::U64=>build::<u64>(&device,&config,pcm,start,total,position.clone(),failed.clone())?,
   other=>bail!("Unsupported output sample format {other:?}")
  };
  stream.play().context("Start audio device")?;
  Ok(Self{_stream:stream,position,failed,total,device_rate:config.sample_rate.0,channels:config.channels})
 }
 pub fn sample(&self)->u64{self.position.load(Ordering::Acquire).min(self.total)}
 pub fn ended(&self)->bool{self.sample()>=self.total}
 pub fn failed(&self)->bool{self.failed.load(Ordering::Acquire)}
}
fn build<T>(device:&cpal::Device,config:&StreamConfig,pcm:Prepared,start:u64,end:u64,position:Arc<AtomicU64>,failed:Arc<AtomicBool>)->Result<Stream>
where T:cpal::SizedSample+cpal::FromSample<f32>{
 let rate=config.sample_rate.0;let channels=config.channels as usize;
 let mut cursor=Cursor{pcm,start,device_frames:0,rate,end};
 let stream=device.build_output_stream(config,move|data:&mut[T],info:&cpal::OutputCallbackInfo|{
  let timestamp=info.timestamp();
  let latency=timestamp.playback.duration_since(&timestamp.callback).map(|d|d.as_secs_f64()).unwrap_or(0.0);
  let latency_frames=(latency*rate as f64).round().max(0.0) as u64;
  // The first frame in this callback is queued for playback after the reported latency.
  // Publish a monotonic estimate of the currently audible source position.
  let audible=cursor.source_position(cursor.device_frames.saturating_sub(latency_frames));
  position.fetch_max(audible,Ordering::Release);
  for frame in data.chunks_mut(channels){
   let [l,r]=cursor.next();for (i,dst) in frame.iter_mut().enumerate(){let v=if channels==1{(l+r)*0.5}else{match i{0=>l,1=>r,_=>0.0}};*dst=T::from_sample(v);}
  }
 },move|_error|{failed.store(true,Ordering::Release);},None).context("Build audio output stream")?;
 Ok(stream)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn selection_ends_before_next_sample_even_with_interpolation(){
  let mut c=Cursor{pcm:vec![0.,0.,0.5,0.5,1.,1.].into(),start:1,device_frames:0,rate:96000,end:2};
  assert_eq!(c.next(),[0.5,0.5]);assert_eq!(c.next(),[0.5,0.5]);assert_eq!(c.next(),[0.,0.]);
 }
 #[test]fn rational_resampling_and_clock(){
  let pcm:Prepared=vec![0.0,0.0,1.0,-1.0,0.0,0.0].into();let mut cursor=Cursor{pcm,start:0,device_frames:0,rate:96000,end:3};
  assert_eq!(cursor.next(),[0.0,0.0]);assert_eq!(cursor.next(),[0.5,-0.5]);assert_eq!(cursor.next(),[1.0,-1.0]);assert_eq!(cursor.next(),[0.5,-0.5]);assert_eq!(cursor.next(),[0.0,0.0]);assert_eq!(cursor.next(),[0.0,0.0]);assert_eq!(cursor.next(),[0.0,0.0]);
  let c=Cursor{pcm:vec![0.0;96010].into(),start:5,device_frames:0,rate:44100,end:48005};assert_eq!(c.source_position(44100),48005);assert_eq!(c.source_position(0),5);
 }
}
