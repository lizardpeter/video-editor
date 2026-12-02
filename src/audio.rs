//! Shared sample-clock mixer; 48 kHz stereo floating-point PCM.
use anyhow::{bail,Result,Context};
use serde::Serialize;
use crate::{Project,MediaKind,TICKS_PER_SECOND};
pub const RATE:u32=48000;
pub const CHANNELS:usize=2;
pub const BLOCK:usize=4096;
pub fn sample_ceil(tick:i64)->Result<u64>{
    if tick<0{bail!("Negative audio time")}
    u64::try_from((i128::from(tick)*i128::from(RATE)+i128::from(TICKS_PER_SECOND)-1)/i128::from(TICKS_PER_SECOND)).context("Audio time overflow")
}
pub fn sample_floor(tick:i64)->Result<u64>{
    if tick<0{bail!("Negative audio time")}
    u64::try_from(i128::from(tick)*i128::from(RATE)/i128::from(TICKS_PER_SECOND)).context("Audio time overflow")
}
#[derive(Debug,Clone,Serialize)]
pub struct Span{pub asset:String,pub source_sample:u64,pub output_offset:u64,pub frames:u64,pub gain:f64}
pub fn plan(p:&Project,start:u64,frames:u64)->Result<Vec<Span>>{
    let end=start.checked_add(frames).context("Audio range overflow")?.min(sample_ceil(p.duration)?);
    let mut spans=vec![];
    for c in &p.clips {
        let a=&p.assets[&c.asset];
        if a.kind==MediaKind::Image||(!a.has_audio&&a.kind!=MediaKind::Audio)||c.gain==0.0{continue}
        let first=sample_ceil(c.start)?;let last=sample_ceil(c.end().context("Clip end overflow")?)?;
        let left=first.max(start);let right=last.min(end);
        if left>=right{continue}
        let source_sample=sample_floor(c.source_in)?.checked_add(left-first).context("Source sample overflow")?;
        spans.push(Span{asset:c.asset.clone(),source_sample,output_offset:left-start,frames:right-left,gain:c.gain});
    }
    Ok(spans)
}
/// Accumulate in f64, clamp once after summing, and sanitize non-finite source samples.
pub fn mix<F>(p:&Project,start:u64,frames:usize,mut read:F)->Result<Vec<f32>>
where F:FnMut(&Span)->Result<Vec<f32>>{
    if frames>BLOCK{bail!("Audio block exceeds {BLOCK} frames")}
    let mut acc=vec![0.0_f64;frames*CHANNELS];
    for span in plan(p,start,frames as u64)?{
        let n=usize::try_from(span.frames)?*CHANNELS;
        let data=read(&span)?;
        if data.len()>n||data.len()%CHANNELS!=0{bail!("Invalid PCM source block")}
        let at=usize::try_from(span.output_offset)?*CHANNELS;
        for (a,s) in acc[at..at+data.len()].iter_mut().zip(data){
            if s.is_finite(){*a+=f64::from(s.clamp(-1.0,1.0))*span.gain.clamp(0.0,64.0);}
        }
    }
    Ok(acc.into_iter().map(|v|v.clamp(-1.0,1.0) as f32).collect())
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Asset,Clip,Edit,Rate};
    #[test]fn trim_delay_overlap_and_partition(){
        let mut p=Project::new(160,90,Rate{num:30,den:1},100);
        let asset=Asset{path:"audio.wav".into(),kind:MediaKind::Audio,duration:100,has_audio:true};
        let mut c=Clip::new("c".into(),"a".into(),10,15,30,0);c.gain=0.5;
        let mut d=Clip::new("d".into(),"a".into(),20,0,20,1);d.gain=0.5;
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:c},Edit::AddClip{clip:d}]).unwrap();
        let source=|s:&Span|Ok((0..s.frames).flat_map(|i|{let v=(s.source_sample+i) as f32/10.0;[v,-v]}).collect());
        let full=mix(&p,0,20,source).unwrap();
        assert_eq!(&full[..4],&[0.0;4]);assert!((full[4]-0.15).abs()<1e-6);
        assert!((full[8]-0.25).abs()<1e-6);
        let mut split=mix(&p,0,5,source).unwrap();split.extend(mix(&p,5,15,source).unwrap());assert_eq!(split,full);
        assert_eq!(sample_ceil(1).unwrap(),1);assert_eq!(sample_floor(4).unwrap(),0);
    }
}
