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
pub struct Span{pub clip_id:String,pub asset:String,pub track:i32,pub source_sample:u64,pub output_offset:u64,pub frames:u64,pub gain:f64,pub local_tick:i64,pub duration:i64,pub fade_in:i64,pub fade_out:i64,pub fade_offset:i64,pub fade_duration:i64,#[serde(skip)]pub volume:crate::animation::Curve,#[serde(skip)]pub pan:crate::animation::Curve}
pub fn plan(p:&Project,start:u64,frames:u64)->Result<Vec<Span>>{
    let end=start.checked_add(frames).context("Audio range overflow")?.min(sample_ceil(p.duration)?);
    let mut spans=vec![];
    for c in &p.clips {
        let a=&p.assets[&c.asset];
        if !c.includes_audio()||!p.track_audible(c.track)||a.kind==MediaKind::Image||(!a.has_audio&&a.kind!=MediaKind::Audio)||c.gain==0.0{continue}
        let first=sample_ceil(c.start)?;let last=sample_ceil(c.end().context("Clip end overflow")?)?;
        let left=first.max(start);let right=last.min(end);
        if left>=right{continue}
        let local_tick=i64::try_from(i128::from(left)*5-i128::from(c.start)).context("Audio local time overflow")?;
        // Calculate from absolute timeline phase, so even a split at a fractional
        // sample boundary retains exactly the same source-sample mapping.
        let source_sample=sample_floor(c.source_in.checked_add(local_tick).context("Source sample overflow")?)?;
        let env=c.envelope();
        spans.push(Span{clip_id:c.id.clone(),asset:c.asset.clone(),track:c.track,source_sample,output_offset:left-start,frames:right-left,gain:c.gain,local_tick,duration:c.duration,fade_in:c.fade_in,fade_out:c.fade_out,fade_offset:env.offset,fade_duration:env.duration,volume:c.volume.clone(),pan:c.pan.clone()});
    }
    Ok(spans)
}
/// Merged speech intervals with a deterministic, seekable gain envelope.
struct DuckEnvelope{intervals:Vec<(i64,i64)>,attack:i64,release:i64,depth_db:f64}
impl DuckEnvelope{
    fn new(p:&Project,rule:&crate::DuckingRule)->Self{
        let sources:std::collections::BTreeSet<_>=p.clips.iter().filter(|c|{
            let a=&p.assets[&c.asset];
            c.track==rule.source_track&&c.includes_audio()&&p.track_audible(c.track)&&c.gain>0.0&&
                (a.kind==MediaKind::Audio||(a.kind==MediaKind::Video&&a.has_audio))
        }).map(|c|c.id.as_str()).collect();
        let mut spans=Vec::new();
        match rule.source{
            crate::DuckSource::Clips=>for c in &p.clips{if sources.contains(c.id.as_str()){if let Some(end)=c.end(){spans.push((c.start,end));}}},
            crate::DuckSource::Words=>for cap in &p.captions{
                if p.caption_links.get(&cap.id).is_some_and(|l|sources.contains(l.clip_id.as_str())){
                    spans.extend(cap.words.iter().map(|w|(w.start,w.end)));
                }
            },
        }
        spans.sort_unstable();
        let mut intervals:Vec<(i64,i64)>=Vec::new();
        for (start,end) in spans{
            let end=end.saturating_add(rule.hold_ticks).min(p.duration);
            if let Some(last)=intervals.last_mut(){if start<=last.1{last.1=last.1.max(end);continue}}
            intervals.push((start,end));
        }
        Self{intervals,attack:rule.attack_ticks,release:rule.release_ticks,depth_db:rule.reduction_db}
    }
    fn depth_at(&self,tick:i64)->f64{
        let i=self.intervals.partition_point(|&(start,_)|start<=tick);
        let mut depth=0.0_f64;
        if i>0{
            let end=self.intervals[i-1].1;
            if tick<end{depth=1.0;}
            else if self.release>0{depth=(1.0-(tick-end) as f64/self.release as f64).clamp(0.0,1.0);}
        }
        if let Some(&(start,_))=self.intervals.get(i){if self.attack>0{
            depth=depth.max((1.0-(start-tick) as f64/self.attack as f64).clamp(0.0,1.0));
        }}
        // Smoothstep in dB avoids abrupt changes of envelope slope.
        depth*depth*(3.0-2.0*depth)
    }
    fn gain_at(&self,tick:i64)->f64{10.0_f64.powf(-self.depth_db*self.depth_at(tick)/20.0)}
}
/// Accumulate in f64, clamp once after summing, and sanitize non-finite source samples.
pub fn mix<F>(p:&Project,start:u64,frames:usize,read:F)->Result<Vec<f32>>
where F:FnMut(&Span)->Result<Vec<f32>>{
    Ok(mix_unclamped(p,start,frames,read)?.into_iter().map(|v|v.clamp(-1.0,1.0) as f32).collect())
}
/// Exact mix before final output saturation, for diagnostic measurements.
pub fn mix_float<F>(p:&Project,start:u64,frames:usize,read:F)->Result<Vec<f32>>
where F:FnMut(&Span)->Result<Vec<f32>>{
    Ok(mix_unclamped(p,start,frames,read)?.into_iter().map(|v|v.clamp(-(f32::MAX as f64),f32::MAX as f64) as f32).collect())
}
pub fn mix_unclamped<F>(p:&Project,start:u64,frames:usize,read:F)->Result<Vec<f64>>
where F:FnMut(&Span)->Result<Vec<f32>>{
    mix_tracks(p,start,frames,read,None,None)
}
fn mix_tracks<F>(p:&Project,start:u64,frames:usize,mut read:F,mut effects:Option<&mut std::collections::BTreeMap<i32,crate::master_audio::Processor>>,mut clip_effects:Option<&mut std::collections::BTreeMap<String,crate::master_audio::Processor>>)->Result<Vec<f64>>
where F:FnMut(&Span)->Result<Vec<f32>>{
    if frames>BLOCK{bail!("Audio block exceeds {BLOCK} frames")}
    let mut acc=vec![0.0_f64;frames*CHANNELS];
    let spans=plan(p,start,frames as u64)?;
    let mut processed:std::collections::BTreeMap<i32,Vec<f64>>=effects.as_ref().map(|e|e.keys().map(|&track|(track,vec![0.0;frames*CHANNELS])).collect()).unwrap_or_default();
    let mut duck=std::collections::BTreeMap::new();
    let first=i64::try_from(i128::from(start)*5).context("Audio block time overflow")?;
    for rule in &p.ducking{
        if !rule.enabled{continue}
        if !spans.iter().any(|s|s.track==rule.target_track){continue}
        let envelope=DuckEnvelope::new(p,rule);
        if envelope.intervals.is_empty(){continue}
        let gains=(0..frames).map(|i|envelope.gain_at(first.saturating_add(i as i64*5))).collect::<Vec<_>>();
        duck.insert(rule.target_track,gains);
    }
    for span in spans{
        let n=usize::try_from(span.frames)?*CHANNELS;
        let data=read(&span)?;
        if data.len()>n||data.len()%CHANNELS!=0{bail!("Invalid PCM source block")}
        let clip_pcm=if let Some(chain)=clip_effects.as_mut().and_then(|e|e.get_mut(&span.clip_id)){
            let mut pcm=vec![0.0;n];for (dst,&src) in pcm.iter_mut().zip(&data){if src.is_finite(){*dst=f64::from(src);}}
            chain.process(&mut pcm)?;Some(pcm)
        }else{None};
        let at=usize::try_from(span.output_offset)?*CHANNELS;
        let duck_gain=duck.get(&span.track);
        let bus=processed.get_mut(&span.track).unwrap_or(&mut acc);
        let count=clip_pcm.as_ref().map_or(data.len(),|p|p.len());
        for (i,dst) in bus[at..at+count].chunks_exact_mut(CHANNELS).enumerate(){
            let local=span.local_tick+5*i as i64;
            let env_tick=span.fade_offset+local;
            let fade_in=if span.fade_in==0{1.0}else{(env_tick as f64/span.fade_in as f64).clamp(0.0,1.0)};
            let fade_out=if span.fade_out==0{1.0}else{((span.fade_duration-env_tick) as f64/span.fade_out as f64).clamp(0.0,1.0)};
            let vol=span.volume.sample(local);let pan=span.pan.sample(local);
            let volume=if vol.is_finite(){vol.clamp(0.0,4.0)}else{1.0};
            let pan=if pan.is_finite(){pan.clamp(-1.0,1.0)}else{0.0};
            let gain=span.gain.clamp(0.0,64.0)*fade_in*fade_out*volume*duck_gain.map_or(1.0,|g|g[at/CHANNELS+i]);
            let balance=[1.0-pan.max(0.0),1.0+pan.min(0.0)];
            for (ch,a) in dst.iter_mut().enumerate(){let idx=i*CHANNELS+ch;let s=clip_pcm.as_ref().map_or_else(||f64::from(data[idx]),|p|p[idx]);if s.is_finite(){*a+=s*gain*balance[ch];}}
        }
    }
    if let Some(chains)=effects.as_mut(){
        for (track,pcm) in processed.iter_mut(){
            // Feed silence through all enabled audible tracks, including gaps,
            // so filters and dynamics retain their exact timeline history.
            chains.get_mut(track).context("Missing track processor")?.process(pcm)?;
            for (dst,src) in acc.iter_mut().zip(pcm.iter()){*dst+=*src;}
        }
    }
    Ok(acc)
}
/// Stateful DSP shared by native and WASM. Consume consecutive blocks from
/// timeline zero (or any start if all effects are bypassed).
pub struct TimelineMixer{
    tracks:std::collections::BTreeMap<i32,crate::master_audio::Processor>,
    clips:std::collections::BTreeMap<String,crate::master_audio::Processor>,
    master:crate::master_audio::Processor,
    next:u64,active:bool,
}
pub fn effects_active(p:&Project)->bool{
    p.master_audio.active()||p.track_audio.iter().any(|(&t,s)|p.track_audible(t)&&s.active())||p.clips.iter().any(|c|c.includes_audio()&&p.track_audible(c.track)&&c.gain>0.0&&c.audio_effects.active()&&{let a=&p.assets[&c.asset];a.kind==MediaKind::Audio||a.kind==MediaKind::Video&&a.has_audio})
}
impl TimelineMixer{
    pub fn new(p:&Project)->Result<Self>{
        let mut tracks=std::collections::BTreeMap::new();
        for (&id,settings) in &p.track_audio{
            if p.track_audible(id)&&settings.active(){tracks.insert(id,crate::master_audio::Processor::new(settings)?);}
        }
        Ok(Self{tracks,clips:Default::default(),master:crate::master_audio::Processor::new(&p.master_audio)?,next:0,active:effects_active(p)})
    }
    pub fn next(&self)->u64{self.next}
    pub fn block<F>(&mut self,p:&Project,start:u64,frames:usize,read:F)->Result<Vec<f64>> where F:FnMut(&Span)->Result<Vec<f32>>{
        if self.active&&start!=self.next{bail!("Audio effects require consecutive blocks from timeline zero")}
        // Create clip processors only during their active interval; state
        // starts at the clip in-point and never extends beyond its out-point.
        let spans=plan(p,start,frames as u64)?;
        let active_ids:std::collections::BTreeSet<_>=spans.iter().map(|s|s.clip_id.as_str()).collect();
        self.clips.retain(|id,_|active_ids.contains(id.as_str()));
        for c in &p.clips{if active_ids.contains(c.id.as_str())&&c.audio_effects.active()&&!self.clips.contains_key(&c.id){
            self.clips.insert(c.id.clone(),crate::master_audio::Processor::new(&c.audio_effects)?);
        }}
        let mut pcm=mix_tracks(p,start,frames,read,Some(&mut self.tracks),Some(&mut self.clips))?;
        if self.active{self.master.process(&mut pcm)?;}
        self.next=start.checked_add(frames as u64).context("Audio state overflow")?;Ok(pcm)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{Asset,Clip,Edit,Rate};
    #[test]fn clip_effects_are_independent_and_stop_at_outpoint(){
        use crate::master_audio::{Settings,Limiter,Filters};
        let mut p=Project::new(160,90,Rate{num:30,den:1},50000);
        let asset=Asset{path:"a.wav".into(),kind:MediaKind::Audio,duration:50000,has_audio:true,generator:None};
        let settings=Settings{filters:Filters{highpass_hz:80.0,lowpass_hz:0.0},limiter:Limiter{enabled:true,ceiling_db:-12.0,..Default::default()},..Default::default()};
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:Clip::new("processed".into(),"a".into(),0,0,15000,0)},Edit::AddClip{clip:Clip::new("dry".into(),"a".into(),15000,15000,15000,0)},Edit::SetClipAudio{id:"processed".into(),settings:settings.clone()}]).unwrap();
        let read=|s:&Span|Ok(vec![0.75;s.frames as usize*2]);
        let render=|block:usize|{let mut m=TimelineMixer::new(&p).unwrap();let mut out=vec![];let mut at=0;while at<10000{let n=block.min(10000-at);out.extend(m.block(&p,at as u64,n,read).unwrap());at+=n;}out};
        let full=render(4096);assert_eq!(full,render(137));
        assert!(full[..6000].iter().all(|v|v.abs()<=10.0_f64.powf(-12.0/20.0)+1e-10));
        assert!(full[6000..12000].iter().all(|&v|v==0.75));assert!(full[12000..].iter().all(|&v|v==0.0));
        p.apply(&[Edit::SetTrack{track:0,settings:crate::TrackSettings{locked:true,..Default::default()}}]).unwrap();
        assert!(p.apply(&[Edit::SetClipAudio{id:"processed".into(),settings:Default::default()}]).is_err());
        assert_eq!(p.clips[0].audio_effects,settings);
    }
    #[test]fn track_effects_isolate_tracks_and_preserve_history(){
        use crate::master_audio::{Settings,Limiter,EqBand};
        let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
        let asset=|path:&str|Asset{path:path.into(),kind:MediaKind::Audio,duration:240000,has_audio:true,generator:None};
        let settings=Settings{eq:vec![EqBand{hz:440.0,q:1.0,gain_db:6.0}],limiter:Limiter{enabled:true,ceiling_db:-12.0,release_ms:60.0},..Default::default()};
        p.apply(&[
            Edit::AddAsset{id:"voice".into(),asset:asset("voice.wav")},
            Edit::AddAsset{id:"music".into(),asset:asset("music.wav")},
            Edit::AddClip{clip:Clip::new("v".into(),"voice".into(),0,0,10000,1)},
            Edit::AddClip{clip:Clip::new("v2".into(),"voice".into(),20000,20000,10000,1)},
            Edit::AddClip{clip:Clip::new("m".into(),"music".into(),0,0,50000,0)},
            Edit::SetTrackAudio{track:1,settings:settings.clone()}
        ]).unwrap();
        let read=|s:&Span|Ok((0..s.frames).flat_map(|i|{
            if s.asset=="music"{[0.1,-0.1]}else{let x=(std::f64::consts::TAU*(s.source_sample+i) as f64*440.0/48000.0).sin() as f32;[x,x]}
        }).collect());
        let mix=|p:&Project,block:usize|{
            let mut mixer=TimelineMixer::new(p).unwrap();let mut out=vec![];let mut at=0;
            while at<10000{let n=block.min(10000-at);out.extend(mixer.block(p,at as u64,n,read).unwrap());at+=n;}
            out
        };
        let result=mix(&p,4096);assert_eq!(result,mix(&p,127));
        let music=0.1_f32 as f64;
        for pair in result.chunks_exact(2){assert!((pair[0]-pair[1]-2.0*music).abs()<1e-10);assert!((pair[0]-music).abs()<=10.0_f64.powf(-12.0/20.0)+1e-10);}
        // A muted track must not leak residual filter output.
        p.apply(&[Edit::SetTrack{track:1,settings:crate::TrackSettings{muted:true,..Default::default()}}]).unwrap();
        assert!(!effects_active(&p));assert!(mix(&p,4096).chunks_exact(2).all(|x|x==[music,-music]));
        p.apply(&[Edit::SetTrack{track:1,settings:crate::TrackSettings{solo:true,..Default::default()}}]).unwrap();
        assert!(mix(&p,4096).chunks_exact(2).all(|x|(x[0]-x[1]).abs()<1e-12));
        p.apply(&[Edit::SetTrack{track:1,settings:crate::TrackSettings{locked:true,..Default::default()}}]).unwrap();
        assert!(p.apply(&[Edit::SetTrackAudio{track:1,settings:Default::default()}]).is_err());
        assert_eq!(p.track_audio[&1],settings);
    }
    #[test]fn narration_ducking_is_sample_accurate_and_partition_independent(){
        use crate::{DuckSource,DuckingRule,Caption,Word};
        let mut p=Project::new(160,90,Rate{num:30,den:1},200);
        let asset=|path:&str|Asset{path:path.into(),kind:MediaKind::Audio,duration:200,has_audio:true,generator:None};
        let rule=DuckingRule{enabled:true,source_track:1,target_track:0,source:DuckSource::Words,reduction_db:20.0,attack_ticks:20,hold_ticks:10,release_ticks:20};
        p.apply(&[Edit::AddAsset{id:"music".into(),asset:asset("music.wav")},Edit::AddAsset{id:"voice".into(),asset:asset("voice.wav")},
          Edit::AddClip{clip:Clip::new("m".into(),"music".into(),0,0,200,0)},Edit::AddClip{clip:Clip::new("v".into(),"voice".into(),50,0,100,1)},
          Edit::AddLinkedCaption{clip_id:"v".into(),caption:Caption{id:"w".into(),font_id:None,style:Default::default(),words:vec![Word{text:"Hi".into(),start:0,end:20}]}},
          Edit::SetDucking{rules:vec![rule.clone()]}]).unwrap();
        let read=|s:&Span|Ok(vec![if s.asset=="music"{0.5}else{0.1};s.frames as usize*2]);
        let full=mix(&p,0,40,read).unwrap();
        assert_eq!(full[0],0.5);
        assert!((full[16]-0.5*10.0_f32.powf(-0.5)).abs()<1e-6);
        assert!((full[20]-0.15).abs()<1e-6);
        assert!((full[32]-0.15).abs()<1e-6);
        assert!((full[40]-0.6).abs()<1e-6);
        p.apply(&[Edit::SetDucking{rules:vec![DuckingRule{enabled:false,..rule.clone()}]}]).unwrap();
        let bypass=mix(&p,0,40,read).unwrap();assert!((bypass[20]-0.6).abs()<1e-6);
        p.apply(&[Edit::SetDucking{rules:vec![rule.clone()]}]).unwrap();
        let mut split=mix(&p,0,13,read).unwrap();split.extend(mix(&p,13,27,read).unwrap());assert_eq!(full,split);
        p.apply(&[Edit::MoveClip{id:"v".into(),start:100,track:1}]).unwrap();
        let moved=mix(&p,0,40,read).unwrap();assert_eq!(moved[20],0.5);assert!((moved[40]-0.15).abs()<1e-6);
        p.apply(&[Edit::SetTrack{track:1,settings:crate::TrackSettings{muted:true,..Default::default()}}]).unwrap();
        assert!(mix(&p,0,40,read).unwrap().iter().all(|&v|v==0.5));
        assert!(p.apply(&[Edit::SetDucking{rules:vec![rule.clone(),rule]}]).is_err());
    }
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
    #[test]fn float_headroom_survives_gain_and_output(){
        let mut p=Project::new(160,90,Rate{num:30,den:1},100);
        let asset=Asset{path:"a.wav".into(),kind:MediaKind::Audio,duration:100,has_audio:true,generator:None};
        let mut c=Clip::new("c".into(),"a".into(),0,0,100,0);c.gain=0.25;
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:c}]).unwrap();
        let read=|s:&Span|Ok(vec![2.0;s.frames as usize*2]);
        assert_eq!(mix(&p,0,20,read).unwrap(),vec![0.5;40]);
        p.apply(&[Edit::SetGain{id:"c".into(),gain:1.0}]).unwrap();
        assert_eq!(mix_float(&p,0,20,read).unwrap(),vec![2.0;40]);
        assert_eq!(mix(&p,0,20,read).unwrap(),vec![1.0;40]);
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
