//! Objective inspection only. No creative decisions or project mutations.
use anyhow::{ensure,Result};
use serde::{Serialize,Deserialize};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use crate::{Project,MediaKind};

pub const REPORT_VERSION:u32=1;
pub fn fingerprint(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
pub fn project_summary(p:&Project)->Result<Value>{
    p.validate()?;
    let frames=(i128::from(p.duration)*i128::from(p.fps.num)+i128::from(crate::TICKS_PER_SECOND)*i128::from(p.fps.den)-1)/(i128::from(crate::TICKS_PER_SECOND)*i128::from(p.fps.den));
    let tracks:std::collections::BTreeSet<i32>=p.tracks.keys().copied().chain(p.clips.iter().map(|c|c.track)).collect();
    let tracks=tracks.into_iter().map(|track|{
        let clips:Vec<_>=p.clips.iter().filter(|c|c.track==track).collect();
        json!({"track":track,"visible":p.track_visible(track),"audible":p.track_audible(track),"locked":p.track_locked(track),"clip_count":clips.len(),"clips":clips.iter().map(|c|json!({"id":c.id,"asset":c.asset,"start_tick":c.start,"end_tick":c.start+c.duration,"source_in_tick":c.source_in,"audio_effects":c.audio_effects})).collect::<Vec<_>>()})
    }).collect::<Vec<_>>();
    let assets=p.assets.iter().map(|(id,a)|json!({"id":id,"path":a.path,"kind":a.kind,"duration_ticks":a.duration,"has_audio":a.has_audio,"generated":a.generator.is_some(),"references":p.clips.iter().filter(|c|&c.asset==id).count()})).collect::<Vec<_>>();
    Ok(json!({"report_version":REPORT_VERSION,"ticks_per_second":crate::TICKS_PER_SECOND,"markers":p.markers,"canvas":{"width":p.width,"height":p.height,"fps":p.fps},"duration_ticks":p.duration,"frame_count":u64::try_from(frames)?,"audio_sample_rate":crate::audio::RATE,"audio_channels":crate::audio::CHANNELS,"master_audio":p.master_audio,"track_audio":p.track_audio,"audio_frames":crate::audio::sample_ceil(p.duration)?,"assets":assets,"tracks":tracks,"captions":p.captions.len(),"linked_caption_groups":p.caption_links.len(),"motion_blur":p.motion_blur}))
}
pub fn timeline_at(p:&Project,tick:i64)->Result<Value>{
    ensure!(tick>=0&&tick<p.duration,"Inspection tick outside project");
    let visual=crate::frame_plan::samples_at(p,tick)?;
    let audio=p.active_clips(tick).into_iter().filter(|c|{let a=&p.assets[&c.asset];c.includes_audio()&&p.track_audible(c.track)&&c.gain>0.0&&(a.kind==MediaKind::Audio||(a.kind==MediaKind::Video&&a.has_audio))}).map(|c|json!({"id":c.id,"track":c.track,"asset":c.asset,"source_tick":c.source_in+tick-c.start,"gain":c.gain,"volume":c.volume.sample(tick-c.start),"pan":c.pan.sample(tick-c.start)})).collect::<Vec<_>>();
    let captions=p.captions.iter().filter(|c|tick>=c.words[0].start&&tick<c.words.last().unwrap().end).map(|c|json!({"id":c.id,"font_id":c.font_id,"words":c.words,"active_word":c.words.iter().position(|w|w.start<=tick&&tick<w.end),"source_linked":p.caption_links.contains_key(&c.id)})).collect::<Vec<_>>();
    Ok(json!({"report_version":REPORT_VERSION,"tick":tick,"visual_layers":visual,"audio_clips":audio,"caption_groups":captions}))
}

#[derive(Debug,Serialize,Deserialize,PartialEq)]
pub struct FrameMetrics{
    pub width:u32,pub height:u32,pub rgba_sha256:String,pub mean_luma_code:f64,
    pub min_luma_code:u8,pub max_luma_code:u8,pub near_black_fraction:f64,
    pub near_white_fraction:f64,pub nonopaque_fraction:f64,
}
/// Full-raster display-referred luma, not HDR luminance. Fixed 8-bit thresholds.
pub fn frame_metrics(width:u32,height:u32,rgba:&[u8])->Result<FrameMetrics>{
    let n=u64::from(width)*u64::from(height);
    ensure!(n>0&&n.checked_mul(4)==Some(rgba.len() as u64),"Invalid RGBA dimensions");
    let(mut sum,mut black,mut white,mut transparent)=(0u64,0u64,0u64,0u64);
    let(mut min,mut max)=(255u8,0u8);
    for px in rgba.chunks_exact(4){
        let y=((54*u32::from(px[0])+183*u32::from(px[1])+19*u32::from(px[2])+128)/256) as u8;
        sum+=u64::from(y);min=min.min(y);max=max.max(y);
        black+=u64::from(y<=8);white+=u64::from(y>=247);transparent+=u64::from(px[3]!=255);
    }
    Ok(FrameMetrics{width,height,rgba_sha256:fingerprint(rgba),mean_luma_code:sum as f64/n as f64,min_luma_code:min,max_luma_code:max,near_black_fraction:black as f64/n as f64,near_white_fraction:white as f64/n as f64,nonopaque_fraction:transparent as f64/n as f64})
}

#[derive(Debug,Default)]
pub struct AudioAccumulator{frames:u64,peak:[f64;2],sum_sq:[f64;2],over:[u64;2],full_scale:[u64;2]}
fn db(v:f64)->Option<f64>{(v>0.0).then(||20.0*v.log10())}
impl AudioAccumulator{
    pub fn add(&mut self,pcm:&[f64])->Result<()>{
        ensure!(pcm.len()%2==0&&pcm.iter().all(|x|x.is_finite()),"Invalid stereo diagnostic PCM");
        for pair in pcm.chunks_exact(2){
            for ch in 0..2{let a=pair[ch].abs();self.peak[ch]=self.peak[ch].max(a);self.over[ch]+=u64::from(a>1.0);let clamped=a.min(1.0);self.full_scale[ch]+=u64::from(clamped==1.0);self.sum_sq[ch]+=clamped*clamped;}
            self.frames+=1;
        }
        Ok(())
    }
    pub fn report(&self)->Value{
        let channels=(0..2).map(|ch|{
            let rms=if self.frames==0{0.0}else{(self.sum_sq[ch]/self.frames as f64).sqrt()};
            json!({"channel":if ch==0{"left"}else{"right"},"pre_clamp_peak":self.peak[ch],"pre_clamp_peak_dbfs":db(self.peak[ch]),"output_sample_peak_dbfs":db(self.peak[ch].min(1.0)),"output_rms_dbfs":db(rms),"overload_samples":self.over[ch],"full_scale_samples":self.full_scale[ch]})
        }).collect::<Vec<_>>();
        json!({"sample_frames":self.frames,"channels":channels})
    }
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn exact_pixel_metrics(){
    let m=frame_metrics(2,1,&[0,0,0,255,255,255,255,255]).unwrap();
    assert_eq!(m.mean_luma_code,127.5);assert_eq!(m.near_black_fraction,0.5);assert_eq!(m.near_white_fraction,0.5);
    assert!(frame_metrics(3,1,&[0;8]).is_err());
 }
 #[test]fn audio_reports_preclamp_overload_and_silence(){
    let mut a=AudioAccumulator::default();a.add(&[2.0,0.0,-0.5,0.0]).unwrap();
    let r=a.report();assert_eq!(r["sample_frames"],2);assert_eq!(r["channels"][0]["overload_samples"],1);assert_eq!(r["channels"][0]["pre_clamp_peak"],2.0);assert_eq!(r["channels"][1]["output_rms_dbfs"],Value::Null);
 }
 #[test]fn summary_and_tick_bounds(){
    let p=Project::new(160,90,crate::Rate{num:30000,den:1001},240000);
    assert_eq!(project_summary(&p).unwrap()["frame_count"],30);
    assert!(timeline_at(&p,p.duration).is_err());
    assert_eq!(timeline_at(&p,0).unwrap()["visual_layers"],json!([]));
 }
}
