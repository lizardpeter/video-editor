//! Shared exact shutter sampling and bounded SDR temporal accumulation.
use anyhow::{bail,ensure,Context,Result};
use serde::{Serialize,Deserialize};
use crate::Project;
pub const MAX_SAMPLES:u8=16;
const MAX_PIXELS:u64=16*1024*1024;
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct MotionBlur{pub samples:u8,pub shutter_angle:u16}
impl Default for MotionBlur{fn default()->Self{Self{samples:1,shutter_angle:180}}}
impl MotionBlur{
 pub fn enabled(self)->bool{self.samples>1&&self.shutter_angle>0}
 pub fn validate(self,w:u32,h:u32)->Result<()>{
  ensure!((1..=MAX_SAMPLES).contains(&self.samples)&&self.shutter_angle<=360,"Invalid shutter settings");
  if self.enabled(){ensure!(u64::from(w)*u64::from(h)<=MAX_PIXELS,"Temporal blur is limited to 16 Mi pixels");}
  Ok(())
 }
}
/// Centered shutter. Sample at the center of equally-sized time bins, clamp at
/// project boundaries, and retain duplicates so edge weights stay correct.
pub fn frame_ticks(p:&Project,frame:u64)->Result<Vec<i64>>{
 export_ticks(p,frame,p.fps,0,p.duration)
}
/// Independent delivery rate and in/out range. No timeline edits are made.
pub fn export_ticks(p:&Project,frame:u64,rate:crate::Rate,start:i64,end:i64)->Result<Vec<i64>>{
 ensure!(rate.num>0&&rate.den>0&&f64::from(rate.num)/f64::from(rate.den)<=240.0,"Invalid output rate");
 ensure!(start>=0&&start<end&&end<=p.duration,"Invalid delivery range");
 let relative=rate.frame_tick(frame)?;
 let tick=start.checked_add(relative).context("Frame time overflow")?;
 ensure!(tick>=start&&tick<end,"Frame outside delivery range");
 let settings=p.motion_blur;settings.validate(p.width,p.height)?;
 if !settings.enabled(){return Ok(vec![tick])}
 let next=rate.frame_tick(frame.checked_add(1).context("Frame overflow")?)?;
 let span=i128::from(next-relative);let n=i128::from(settings.samples);let angle=i128::from(settings.shutter_angle);
 Ok((0..n).map(|i|{
  let offset=(2*i+1-n)*span*angle/(2*n*360);
  (i128::from(tick)+offset).clamp(i128::from(start),i128::from(end-1)) as i64
 }).collect())
}
/// Average in encoded SDR space. Transparent frames accumulate premultiplied RGB
/// and alpha separately, then convert back to straight alpha.
pub struct Accumulator{sum:Vec<u16>,premul:Option<Vec<u32>>,expected:u8,count:u8}
impl Accumulator{
 pub fn new(w:u32,h:u32,expected:u8)->Result<Self>{
  Self::new_with_alpha(w,h,expected,false)
 }
 pub fn new_with_alpha(w:u32,h:u32,expected:u8,transparent:bool)->Result<Self>{
  ensure!(w>0&&h>0&&u64::from(w)*u64::from(h)<=MAX_PIXELS,"Invalid temporal canvas");
  ensure!((2..=MAX_SAMPLES).contains(&expected),"Invalid temporal sample count");
  let len=usize::try_from(u64::from(w)*u64::from(h)*4)?;
  let mut sum=Vec::new();sum.try_reserve_exact(len).context("Allocate temporal accumulator")?;sum.resize(len,0);
  let premul=if transparent{ensure!(len<=8*1024*1024*4,"Transparent temporal canvas exceeds 8 Mi pixels");let mut v=Vec::new();v.try_reserve_exact(len/4*3).context("Allocate premultiplied accumulator")?;v.resize(len/4*3,0);Some(v)}else{None};
  Ok(Self{sum,premul,expected,count:0})
 }
 pub fn add(&mut self,rgba:&[u8])->Result<()>{
  ensure!(rgba.len()==self.sum.len()&&self.count<self.expected,"Invalid temporal frame");
  if let Some(premul)=&mut self.premul{
   for ((dst,acc),px) in self.sum.chunks_exact_mut(4).zip(premul.chunks_exact_mut(3)).zip(rgba.chunks_exact(4)){
    dst[3]+=u16::from(px[3]);
    for k in 0..3{acc[k]+=u32::from(px[k])*u32::from(px[3]);}
   }
   self.count+=1;return Ok(())
  }
  #[cfg(not(target_arch="wasm32"))]{use rayon::prelude::*;self.sum.par_iter_mut().zip(rgba.par_iter()).for_each(|(d,&v)|*d+=u16::from(v));}
  #[cfg(target_arch="wasm32")]for(d,&v)in self.sum.iter_mut().zip(rgba){*d+=u16::from(v);}
  self.count+=1;Ok(())
 }
 pub fn finish(self)->Result<Vec<u8>>{
  if self.count!=self.expected{bail!("Incomplete temporal frame")}
  let n=u16::from(self.count);
  if let Some(premul)=self.premul{
   let mut out=vec![0;self.sum.len()];
   for ((dst,acc),s) in out.chunks_exact_mut(4).zip(premul.chunks_exact(3)).zip(self.sum.chunks_exact(4)){
    let a=u32::from(s[3]);dst[3]=((s[3]+n/2)/n) as u8;
    if a>0&&dst[3]>0{for k in 0..3{dst[k]=((acc[k]+a/2)/a) as u8;}}
   }
   return Ok(out)
  }
  Ok(self.sum.into_iter().map(|v|((v+n/2)/n) as u8).collect())
 }
}
#[cfg(test)]mod tests{
 use super::*;use crate::Rate;
 #[test]fn shutter_and_boundary_weights(){
  let mut p=Project::new(64,64,Rate{num:30,den:1},240000);
  assert_eq!(frame_ticks(&p,1).unwrap(),vec![8000]);
  p.motion_blur=MotionBlur{samples:4,shutter_angle:180};
  assert_eq!(frame_ticks(&p,0).unwrap(),vec![0,0,500,1500]);assert_eq!(frame_ticks(&p,1).unwrap(),vec![6500,7500,8500,9500]);
  p.fps=Rate{num:30000,den:1001};assert_eq!(frame_ticks(&p,1).unwrap(),vec![6507,7508,8508,9509]);
  assert!(frame_ticks(&p,100).is_err());p.motion_blur.samples=17;assert!(p.validate().is_err());
 }
 #[test]fn delivery_rate_and_range_are_independent(){
  let mut p=Project::new(64,64,Rate{num:30,den:1},240000);
  assert_eq!(export_ticks(&p,1,Rate{num:60,den:1},120000,180000).unwrap(),vec![124000]);
  p.motion_blur=MotionBlur{samples:4,shutter_angle:180};
  assert_eq!(export_ticks(&p,0,Rate{num:60,den:1},120000,180000).unwrap(),vec![120000,120000,120250,120750]);
  assert!(export_ticks(&p,15,Rate{num:60,den:1},120000,180000).is_err());
  assert_eq!(p.fps.num,30);assert_eq!(p.duration,240000);
 }
 #[test]fn transparent_motion_blur_has_no_black_fringe(){
  let mut a=Accumulator::new_with_alpha(1,1,2,true).unwrap();
  a.add(&[255,0,0,255]).unwrap();a.add(&[0,255,0,0]).unwrap();
  assert_eq!(a.finish().unwrap(),[255,0,0,128]);
  let mut a=Accumulator::new_with_alpha(1,1,2,true).unwrap();
  a.add(&[255,0,0,128]).unwrap();a.add(&[0,0,255,128]).unwrap();
  assert_eq!(a.finish().unwrap(),[128,0,128,128]);
 }
 #[test]fn rounded_accumulation(){
  let mut a=Accumulator::new(1,1,4).unwrap();for v in [0,0,16,48]{a.add(&[v,0,0,255]).unwrap();}
  assert_eq!(a.finish().unwrap(),[16,0,0,255]);
  let mut a=Accumulator::new(1,1,2).unwrap();assert!(a.add(&[1]).is_err());a.add(&[1,2,3,255]).unwrap();assert!(a.finish().is_err());
 }
}
