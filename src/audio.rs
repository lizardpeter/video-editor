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
pub struct Span{pub asset:String,pub source_sample:u64,pub output_offset:u64,pub frames:u64,pub gain:f64,pub local_tick:i64,pub duration:i64,pub fade_in:i64,pub fade_out:i64,pub fade_offset:i64,pub fade_duration:i64,#[serde(skip)]pub volume:crate::animation::Curve,#[serde(skip)]pub pan:crate::animation::Curve}
pub fn plan(p:&Project,start:u64,frames:u64)->Result<Vec<Span>>{
    let end=start.checked_add(frames).context("Audio range overflow")?.min(sample_ceil(p.duration)?);
    let mut spans=vec![];
    for c in &p.clips {
        let a=&p.assets[&c.asset];
        if !p.track_audible(c.track)||a.kind==MediaKind::Image||(!a.has_audio&&a.kind!=MediaKind::Audio)||c.gain==0.0{continue}
        let first=sample_ceil(c.start)?;let last=sample_ceil(c.end().context("Clip end overflow")?)?;
        let left=first.max(start);let right=last.min(end);
        if left>=right{continue}
        let local_tick=i64::try_from(i128::from(left)*5-i128::from(c.start)).context("Audio local time overflow")?;
        // Calculate from absolute timeline phase, so even a split at a fractional
        // sample boundary retains exactly the same source-sample mapping.
        let source_sample=sample_floor(c.source_in.checked_add(local_tick).context("Source sample overflow")?)?;
        let env=c.envelope();
        spans.push(Span{asset:c.asset.clone(),source_sample,output_offset:left-start,frames:right-left,gain:c.gain,local_tick,duration:c.duration,fade_in:c.fade_in,fade_out:c.fade_out,fade_offset:env.offset,fade_duration:env.duration,volume:c.volume.clone(),pan:c.pan.clone()});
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
        for (i,(dst,src)) in acc[at..at+data.len()].chunks_exact_mut(CHANNELS).zip(data.chunks_exact(CHANNELS)).enumerate(){
            let local=span.local_tick+5*i as i64;
            let env_tick=span.fade_offset+local;
            let fade_in=if span.fade_in==0{1.0}else{(env_tick as f64/span.fade_in as f64).clamp(0.0,1.0)};
            let fade_out=if span.fade_out==0{1.0}else{((span.fade_duration-env_tick) as f64/span.fade_out as f64).clamp(0.0,1.0)};
            let vol=span.volume.sample(local);let pan=span.pan.sample(local);
            let volume=if vol.is_finite(){vol.clamp(0.0,4.0)}else{1.0};
            let pan=if pan.is_finite(){pan.clamp(-1.0,1.0)}else{0.0};
            let gain=span.gain.clamp(0.0,64.0)*fade_in*fade_out*volume;
            let balance=[1.0-pan.max(0.0),1.0+pan.min(0.0)];
            for (ch,(a,&s)) in dst.iter_mut().zip(src).enumerate(){if s.is_finite(){*a+=f64::from(s.clamp(-1.0,1.0))*gain*balance[ch];}}
        }
    }
    Ok(acc.into_iter().map(|v|v.clamp(-1.0,1.0) as f32).collect())
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Asset,Clip,Edit,Rate};
    #[test]fn fades_are_sample_accurate_and_partition_independent(){
        let mut p=Project::new(160,90,Rate{num:30,den:1},100);
        let asset=Asset{path:"a.wav".into(),kind:MediaKind::Audio,duration:100,has_audio:true,generator:None};
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),3,0,40,0)},Edit::SetAudioFades{id:"c".into(),fade_in:20,fade_out:20}]).unwrap();
        let read=|s:&Span|Ok(vec![1.0;2*s.frames as usize]);
        let full=mix(&p,0,20,read).unwrap();
        for (i,v) in [0.0,0.1,0.35,0.6,0.85,0.9,0.65,0.4,0.15,0.0].iter().enumerate(){assert!((full[2*i]-v).abs()<1e-6,"sample {i}");assert_eq!(full[2*i],full[2*i+1]);}
        let mut split=mix(&p,0,4,read).unwrap();split.extend(mix(&p,4,16,read).unwrap());assert_eq!(split,full);
        assert!(p.apply(&[Edit::SetAudioFades{id:"c".into(),fade_in:-1,fade_out:0}]).is_err());
        p.apply(&[Edit::TrimClip{id:"c".into(),source_in:0,duration:10}]).unwrap();assert_eq!(p.clips[0].fade_in,10);assert_eq!(p.clips[0].fade_out,10);
    }
    #[test]fn automated_volume_and_balance_are_sample_accurate(){
        use crate::{Property,animation::{Curve,Keyframe,Easing}};
        let mut p=Project::new(160,90,Rate{num:30,den:1},100);
        let asset=Asset{path:"audio.wav".into(),kind:MediaKind::Audio,duration:100,has_audio:true,generator:None};
        let curve=|a,b|Curve{layers:vec![],default:a,keys:vec![Keyframe{tick:0,value:a,easing:Easing::Linear},Keyframe{tick:40,value:b,easing:Easing::Linear}]};
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,100,0)},Edit::SetCurve{id:"c".into(),property:Property::Volume,curve:curve(0.0,1.0)},Edit::SetCurve{id:"c".into(),property:Property::Pan,curve:curve(-1.0,1.0)}]).unwrap();
        let read=|s:&Span|Ok(vec![0.5;s.frames as usize*2]);let full=mix(&p,0,20,read).unwrap();
        assert_eq!(&full[0..2],&[0.0,0.0]);assert_eq!(&full[8..10],&[0.25,0.25]);assert_eq!(&full[16..18],&[0.0,0.5]);assert_eq!(&full[38..40],&[0.0,0.5]);
        let mut split=mix(&p,0,7,read).unwrap();split.extend(mix(&p,7,13,read).unwrap());assert_eq!(full,split);
    }
    #[test]fn trim_delay_overlap_and_partition(){
        let mut p=Project::new(160,90,Rate{num:30,den:1},100);
        let asset=Asset{path:"audio.wav".into(),kind:MediaKind::Audio,duration:100,has_audio:true,generator:None};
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

/// Peak overview of source stereo PCM. Two floats per time bin (minimum, maximum).
/// Finite values only; bins partition samples by exact integer boundaries.
pub fn peak_envelope(pcm:&[f32],max_bins:usize)->Result<Vec<f32>>{
    if pcm.len()%CHANNELS!=0||max_bins==0||max_bins>16384{bail!("Invalid waveform input")}
    let frames=pcm.len()/CHANNELS;if frames==0{return Ok(vec![])}
    let bins=frames.min(max_bins);let mut out=Vec::with_capacity(bins*2);
    for i in 0..bins{
        let a=(i as u128*frames as u128/bins as u128) as usize;let b=((i+1) as u128*frames as u128/bins as u128) as usize;
        let mut lo=0.0_f32;let mut hi=0.0_f32;
        for &v in &pcm[a*CHANNELS..b*CHANNELS]{if v.is_finite(){lo=lo.min(v.clamp(-1.0,1.0));hi=hi.max(v.clamp(-1.0,1.0));}}
        out.extend([lo,hi]);
    }Ok(out)
}
#[cfg(test)]mod peak_tests{
 use super::*;
 #[test]fn peak_bins_exact_and_finite(){let pcm=[0.25,-0.5,0.1,0.4,2.0,-2.0,f32::NAN,0.0];assert_eq!(peak_envelope(&pcm,2).unwrap(),vec![-0.5,0.4,-1.0,1.0]);assert!(peak_envelope(&pcm,0).is_err());assert!(peak_envelope(&pcm[..7],2).is_err());}
}
