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
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Filters{pub highpass_hz:f64,pub lowpass_hz:f64}
impl Default for Filters{fn default()->Self{Self{highpass_hz:0.0,lowpass_hz:0.0}}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Gate{pub enabled:bool,pub threshold_db:f64,pub hysteresis_db:f64,pub range_db:f64,pub attack_ms:f64,pub hold_ms:f64,pub release_ms:f64}
impl Default for Gate{fn default()->Self{Self{enabled:false,threshold_db:-45.0,hysteresis_db:6.0,range_db:60.0,attack_ms:2.0,hold_ms:80.0,release_ms:120.0}}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Deesser{pub enabled:bool,pub hz:f64,pub threshold_db:f64,pub ratio:f64,pub max_reduction_db:f64,pub attack_ms:f64,pub release_ms:f64}
impl Default for Deesser{fn default()->Self{Self{enabled:false,hz:6000.0,threshold_db:-24.0,ratio:4.0,max_reduction_db:9.0,attack_ms:1.0,release_ms:50.0}}}
#[derive(Debug,Clone,Default,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct Settings{pub output_gain_db:f64,pub filters:Filters,pub eq:Vec<EqBand>,pub gate:Gate,pub deesser:Deesser,pub compressor:Compressor,pub limiter:Limiter}
fn bounded(v:f64,lo:f64,hi:f64)->bool{v.is_finite()&&(lo..=hi).contains(&v)}
impl Settings{
 pub fn active(&self)->bool{self.output_gain_db!=0.0||self.filters.highpass_hz!=0.0||self.filters.lowpass_hz!=0.0||self.eq.iter().any(|b|b.gain_db!=0.0)||self.gate.enabled||self.deesser.enabled||self.compressor.enabled||self.limiter.enabled}
 pub fn is_default(&self)->bool{*self==Self::default()}
 pub fn validate(&self)->Result<()>{
  ensure!(bounded(self.output_gain_db,-60.0,24.0),"Invalid audio output gain");
  ensure!(self.eq.len()<=8&&self.eq.iter().all(|b|bounded(b.hz,20.0,20000.0)&&bounded(b.q,0.1,12.0)&&bounded(b.gain_db,-24.0,24.0)),"Invalid master EQ");
  let f=&self.filters;ensure!([f.highpass_hz,f.lowpass_hz].iter().all(|&v|v==0.0||bounded(v,20.0,20000.0))&&(f.highpass_hz==0.0||f.lowpass_hz==0.0||f.highpass_hz<f.lowpass_hz),"Invalid audio cutoff filters");
  let g=&self.gate;ensure!(bounded(g.threshold_db,-100.0,0.0)&&bounded(g.hysteresis_db,0.0,24.0)&&bounded(g.range_db,0.0,100.0)&&bounded(g.attack_ms,0.1,500.0)&&bounded(g.hold_ms,0.0,2000.0)&&bounded(g.release_ms,1.0,5000.0),"Invalid audio gate");
  let d=&self.deesser;ensure!(bounded(d.hz,2000.0,16000.0)&&bounded(d.threshold_db,-80.0,0.0)&&bounded(d.ratio,1.0,20.0)&&bounded(d.max_reduction_db,0.0,24.0)&&bounded(d.attack_ms,0.1,500.0)&&bounded(d.release_ms,1.0,5000.0),"Invalid de-esser");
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
 fn cutoff(hz:f64,high:bool)->Self{
  let w=std::f64::consts::TAU*hz/48000.0;let cos=w.cos();let alpha=w.sin()*std::f64::consts::FRAC_1_SQRT_2;let a0=1.0+alpha;
  let b=if high{let b=(1.0+cos)/2.0;[b,-2.0*b,b]}else{let b=(1.0-cos)/2.0;[b,2.0*b,b]};
  Self{b:b.map(|v|v/a0),a:[-2.0*cos/a0,(1.0-alpha)/a0],z:[[0.0;2];2]}
 }
 fn sample(&mut self,ch:usize,x:f64)->f64{
  let z=&mut self.z[ch];let y=self.b[0]*x+z[0];
  z[0]=self.b[1]*x-self.a[0]*y+z[1];z[1]=self.b[2]*x-self.a[1]*y;y
 }
}
pub struct Processor{settings:Settings,eq:Vec<Biquad>,cutoffs:Vec<Biquad>,deess_filter:Biquad,deess_reduction:f64,gate_open:bool,gate_hold:u32,gate_gain:f64,reduction_db:f64,limiter_gain:f64,attack:f64,release:f64,limit_release:f64}
impl Processor{
 pub fn new(settings:&Settings)->Result<Self>{settings.validate()?;let mut cutoffs=vec![];if settings.filters.highpass_hz>0.0{cutoffs.push(Biquad::cutoff(settings.filters.highpass_hz,true));}if settings.filters.lowpass_hz>0.0{cutoffs.push(Biquad::cutoff(settings.filters.lowpass_hz,false));}
 Ok(Self{settings:settings.clone(),cutoffs,deess_filter:Biquad::cutoff(settings.deesser.hz,true),deess_reduction:0.0,gate_open:false,gate_hold:0,gate_gain:db_gain(-settings.gate.range_db),eq:settings.eq.iter().filter(|b|b.gain_db!=0.0).map(Biquad::peak).collect(),reduction_db:0.0,limiter_gain:1.0,attack:smoothing(settings.compressor.attack_ms),release:smoothing(settings.compressor.release_ms),limit_release:smoothing(settings.limiter.release_ms)})}
 pub fn process(&mut self,pcm:&mut [f64])->Result<()>{
  ensure!(pcm.len()%2==0&&pcm.iter().all(|v|v.is_finite()),"Invalid master stereo PCM");
  if !self.settings.active(){return Ok(())}
  let c=&self.settings.compressor;let l=&self.settings.limiter;let makeup=db_gain(c.makeup_db);let ceiling=db_gain(l.ceiling_db);
  let output_gain=db_gain(self.settings.output_gain_db);
  let g=&self.settings.gate;let d=&self.settings.deesser;
  let gate_open=db_gain(g.threshold_db);let gate_close=db_gain(g.threshold_db-g.hysteresis_db);
  let gate_floor=db_gain(-g.range_db);let ga=smoothing(g.attack_ms);let gr=smoothing(g.release_ms);let hold=(g.hold_ms*48.0).round() as u32;
  let da=smoothing(d.attack_ms);let dr=smoothing(d.release_ms);
  for pair in pcm.chunks_exact_mut(2){
   for band in &mut self.cutoffs{for ch in 0..2{pair[ch]=band.sample(ch,pair[ch]);}}
   for band in &mut self.eq{for ch in 0..2{pair[ch]=band.sample(ch,pair[ch]);}}
   if g.enabled{
    let peak=pair[0].abs().max(pair[1].abs());
    if peak>=gate_open||self.gate_open&&peak>=gate_close{self.gate_open=true;self.gate_hold=hold;}
    else if self.gate_hold>0{self.gate_hold-=1;}else{self.gate_open=false;}
    let target=if self.gate_open{1.0}else{gate_floor};let coef=if target>self.gate_gain{ga}else{gr};
    self.gate_gain=target+(self.gate_gain-target)*coef;for v in pair.iter_mut(){*v*=self.gate_gain;}
   }
   if d.enabled{
    // Complementary high-band subtraction: unity when reduction is zero.
    let high=[self.deess_filter.sample(0,pair[0]),self.deess_filter.sample(1,pair[1])];
    let level=20.0*high[0].abs().max(high[1].abs()).max(1e-30).log10();
    let target=((level-d.threshold_db).max(0.0)*(1.0-1.0/d.ratio)).min(d.max_reduction_db);
    let coef=if target>self.deess_reduction{da}else{dr};
    self.deess_reduction=target+(self.deess_reduction-target)*coef;
    let reduction=1.0-db_gain(-self.deess_reduction);
    for ch in 0..2{pair[ch]-=reduction*high[ch];}
   }
   if c.enabled{
    let peak=pair[0].abs().max(pair[1].abs());
    let level=20.0*peak.max(1e-30).log10();
    let target=(level-c.threshold_db).max(0.0)*(1.0-1.0/c.ratio);
    let coef=if target>self.reduction_db{self.attack}else{self.release};
    self.reduction_db=target+(self.reduction_db-target)*coef;
    let gain=db_gain(-self.reduction_db)*makeup;pair[0]*=gain;pair[1]*=gain;
   }
   for v in pair.iter_mut(){*v*=output_gain;}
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
 #[test]fn filters_gate_deesser_and_block_state(){
  fn tone(hz:f64,amp:f64)->Vec<f64>{(0..48000).flat_map(|i|{let v=amp*(std::f64::consts::TAU*i as f64*hz/48000.0).sin();[v,v]}).collect()}
  fn rms(x:&[f64])->f64{(x.iter().map(|v|v*v).sum::<f64>()/x.len() as f64).sqrt()}
  let s=Settings{filters:Filters{highpass_hz:200.0,lowpass_hz:5000.0},..Default::default()};
  for (hz,max,min) in [(20.0,0.01,0.0),(1000.0,0.08,0.06),(18000.0,0.01,0.0)]{
   let mut x=tone(hz,0.1);Processor::new(&s).unwrap().process(&mut x).unwrap();let r=rms(&x[80000..]);assert!(r>=min&&r<=max,"{hz} {r}");
  }
  let gate=Settings{gate:Gate{enabled:true,threshold_db:-30.0,range_db:60.0,..Default::default()},..Default::default()};
  let mut x=vec![0.001;96000];Processor::new(&gate).unwrap().process(&mut x).unwrap();assert!(x[95999]<0.000002);
  let d=Settings{deesser:Deesser{enabled:true,threshold_db:-35.0,hz:4000.0,..Default::default()},..Default::default()};
  let mut low=tone(200.0,0.25);let mut high=tone(10000.0,0.25);let original=rms(&high[80000..]);
  Processor::new(&d).unwrap().process(&mut low).unwrap();Processor::new(&d).unwrap().process(&mut high).unwrap();
  assert!(rms(&low[80000..])>original*0.98);assert!(rms(&high[80000..])<original*0.7);
  let all=Settings{filters:s.filters,gate:gate.gate,deesser:d.deesser,..Default::default()};
  let mut x=tone(8000.0,0.25);let mut y=x.clone();Processor::new(&all).unwrap().process(&mut x).unwrap();let mut p=Processor::new(&all).unwrap();for b in y.chunks_mut(134){p.process(b).unwrap();}assert_eq!(x,y);
 }
 #[test]fn partition_independent_and_linked_limiter(){
  let settings=Settings{eq:vec![EqBand{gain_db:6.0,..Default::default()}],compressor:Compressor{enabled:true,..Default::default()},limiter:Limiter{enabled:true,..Default::default()},..Default::default()};
  let mut x:Vec<_>=(0..10000).flat_map(|i|{let a=2.0*(i as f64*0.1).sin();[a,a*0.25]}).collect();let mut y=x.clone();
  Processor::new(&settings).unwrap().process(&mut x).unwrap();let mut p=Processor::new(&settings).unwrap();for b in y.chunks_mut(126){p.process(b).unwrap();}
  assert_eq!(x,y);assert!(x.iter().all(|v|v.abs()<=db_gain(-1.0)));assert!(x.chunks_exact(2).all(|v|(v[1]-v[0]*0.25).abs()<1e-9));
 }
}
