//! Explicit, opt-in stereo master effects at the shared 48 kHz sample clock.
//! State is retained across blocks; callers pre-roll from timeline zero for
//! exact range export. The limiter is sample-peak, not a true-peak limiter.
use anyhow::{ensure,Result};
use serde::{Deserialize,Serialize};
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct EqBand{pub hz:f64,pub q:f64,pub gain_db:f64}
impl Default for EqBand{fn default()->Self{Self{hz:1000.0,q:1.0,gain_db:0.0}}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Compressor{pub enabled:bool,pub threshold_db:f64,pub ratio:f64,pub attack_ms:f64,pub release_ms:f64,pub makeup_db:f64}
impl Default for Compressor{fn default()->Self{Self{enabled:false,threshold_db:-18.0,ratio:3.0,attack_ms:10.0,release_ms:100.0,makeup_db:0.0}}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Limiter{pub enabled:bool,pub ceiling_db:f64,pub release_ms:f64}
impl Default for Limiter{fn default()->Self{Self{enabled:false,ceiling_db:-1.0,release_ms:80.0}}}
#[derive(Debug,Clone,Default,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Settings{pub eq:Vec<EqBand>,pub compressor:Compressor,pub limiter:Limiter}
fn bounded(v:f64,lo:f64,hi:f64)->bool{v.is_finite()&&(lo..=hi).contains(&v)}
impl Settings{
 pub fn active(&self)->bool{self.eq.iter().any(|b|b.gain_db!=0.0)||self.compressor.enabled||self.limiter.enabled}
 pub fn is_default(&self)->bool{*self==Self::default()}
 pub fn validate(&self)->Result<()>{
  ensure!(self.eq.len()<=8&&self.eq.iter().all(|b|bounded(b.hz,20.0,20000.0)&&bounded(b.q,0.1,12.0)&&bounded(b.gain_db,-24.0,24.0)),"Invalid master EQ");
  let c=&self.compressor;ensure!(bounded(c.threshold_db,-80.0,0.0)&&bounded(c.ratio,1.0,20.0)&&bounded(c.attack_ms,0.1,500.0)&&bounded(c.release_ms,1.0,5000.0)&&bounded(c.makeup_db,-24.0,24.0),"Invalid master compressor");
  let l=&self.limiter;ensure!(bounded(l.ceiling_db,-24.0,0.0)&&bounded(l.release_ms,1.0,5000.0),"Invalid master limiter");Ok(())
 }
}
fn db_gain(db:f64)->f64{10.0_f64.powf(db/20.0)}
fn smoothing(ms:f64)->f64{(-1.0/(ms*48.0)).exp()}
struct Biquad{b:[f64;3],a:[f64;2],z:[[f64;2];2]}
impl Biquad{
 fn peak(b:&EqBand)->Self{
  let w=std::f64::consts::TAU*b.hz/48000.0;let alpha=w.sin()/(2.0*b.q);let amp=10.0_f64.powf(b.gain_db/40.0);
  let a0=1.0+alpha/amp;
  Self{b:[(1.0+alpha*amp)/a0,-2.0*w.cos()/a0,(1.0-alpha*amp)/a0],a:[-2.0*w.cos()/a0,(1.0-alpha/amp)/a0],z:[[0.0;2];2]}
 }
 fn sample(&mut self,ch:usize,x:f64)->f64{
  let z=&mut self.z[ch];let y=self.b[0]*x+z[0];
  z[0]=self.b[1]*x-self.a[0]*y+z[1];z[1]=self.b[2]*x-self.a[1]*y;y
 }
}
pub struct Processor{settings:Settings,eq:Vec<Biquad>,reduction_db:f64,limiter_gain:f64,attack:f64,release:f64,limit_release:f64}
impl Processor{
 pub fn new(settings:&Settings)->Result<Self>{settings.validate()?;Ok(Self{settings:settings.clone(),eq:settings.eq.iter().filter(|b|b.gain_db!=0.0).map(Biquad::peak).collect(),reduction_db:0.0,limiter_gain:1.0,attack:smoothing(settings.compressor.attack_ms),release:smoothing(settings.compressor.release_ms),limit_release:smoothing(settings.limiter.release_ms)})}
 pub fn process(&mut self,pcm:&mut [f64])->Result<()>{
  ensure!(pcm.len()%2==0&&pcm.iter().all(|v|v.is_finite()),"Invalid master stereo PCM");
  if !self.settings.active(){return Ok(())}
  let c=&self.settings.compressor;let l=&self.settings.limiter;let makeup=db_gain(c.makeup_db);let ceiling=db_gain(l.ceiling_db);
  for pair in pcm.chunks_exact_mut(2){
   for band in &mut self.eq{for ch in 0..2{pair[ch]=band.sample(ch,pair[ch]);}}
   if c.enabled{
    let peak=pair[0].abs().max(pair[1].abs());
    let level=20.0*peak.max(1e-30).log10();
    let target=(level-c.threshold_db).max(0.0)*(1.0-1.0/c.ratio);
    let coef=if target>self.reduction_db{self.attack}else{self.release};
    self.reduction_db=target+(self.reduction_db-target)*coef;
    let gain=db_gain(-self.reduction_db)*makeup;pair[0]*=gain;pair[1]*=gain;
   }
   if l.enabled{
    let peak=pair[0].abs().max(pair[1].abs());
    let target=(ceiling/peak.max(1e-30)).min(1.0);
    self.limiter_gain=if target<self.limiter_gain{target}else{target+(self.limiter_gain-target)*self.limit_release};
    for v in pair.iter_mut(){*v=(*v*self.limiter_gain).clamp(-ceiling,ceiling);}
   }
  }
  ensure!(pcm.iter().all(|v|v.is_finite()),"Nonfinite master effect output");Ok(())
 }
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn bypass_and_validation(){
  let mut p=Processor::new(&Settings::default()).unwrap();let mut x=[2.0,-1.5,0.0,0.0];p.process(&mut x).unwrap();assert_eq!(x,[2.0,-1.5,0.0,0.0]);
  assert!(Processor::new(&Settings{eq:vec![EqBand{hz:48000.0,..Default::default()}],..Default::default()}).is_err());
 }
 #[test]fn eq_center_gain_and_compressor_steady_state(){
  let mut eq=Processor::new(&Settings{eq:vec![EqBand{hz:1000.0,q:1.0,gain_db:6.0}],..Default::default()}).unwrap();
  let mut x:Vec<_>=(0..48000).flat_map(|i|{let v=0.1*(std::f64::consts::TAU*i as f64/48.0).sin();[v,v]}).collect();
  eq.process(&mut x).unwrap();let peak=x[80000..].iter().fold(0.0_f64,|m,v|m.max(v.abs()));assert!((peak-0.1*db_gain(6.0)).abs()<1e-5);
  let mut c=Processor::new(&Settings{compressor:Compressor{enabled:true,threshold_db:-20.0,ratio:4.0,attack_ms:1.0,..Default::default()},..Default::default()}).unwrap();
  let mut x=vec![1.0;96000];c.process(&mut x).unwrap();assert!((x[95999]-db_gain(-15.0)).abs()<1e-9);
 }
 #[test]fn partition_independent_and_linked_limiter(){
  let settings=Settings{eq:vec![EqBand{gain_db:6.0,..Default::default()}],compressor:Compressor{enabled:true,..Default::default()},limiter:Limiter{enabled:true,..Default::default()}};
  let mut x:Vec<_>=(0..10000).flat_map(|i|{let a=2.0*(i as f64*0.1).sin();[a,a*0.25]}).collect();let mut y=x.clone();
  Processor::new(&settings).unwrap().process(&mut x).unwrap();let mut p=Processor::new(&settings).unwrap();for b in y.chunks_mut(126){p.process(b).unwrap();}
  assert_eq!(x,y);assert!(x.iter().all(|v|v.abs()<=db_gain(-1.0)));assert!(x.chunks_exact(2).all(|v|(v[1]-v[0]*0.25).abs()<1e-9));
 }
}
