//! Explicit source-audio silence analysis. Never modifies a project.
use anyhow::{ensure,Context,Result};
use serde::{Serialize,Deserialize};
use crate::{Project,Edit,MediaKind,audio};
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Options{pub threshold_db:f64,pub minimum_ms:u32,pub padding_ms:u32,pub compact:bool,pub protect_words:bool}
impl Default for Options{fn default()->Self{Self{threshold_db:-42.0,minimum_ms:450,padding_ms:100,compact:false,protect_words:true}}}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
pub struct Range{pub start:i64,pub end:i64}
#[derive(Debug,Serialize)]
pub struct Plan{pub clip_id:String,pub ranges:Vec<Range>,pub removed_ticks:i64,pub compact:bool,pub edits:Vec<Edit>}
/// Exact 48 kHz source range lying wholly inside the clip's source window.
pub fn source_range(p:&Project,id:&str)->Result<(u64,u64)>{
 let c=p.clips.iter().find(|c|c.id==id).context("Unknown analysis clip")?;
 let a=p.assets.get(&c.asset).context("Unknown analysis asset")?;
 ensure!(c.includes_audio()&&(a.kind==MediaKind::Audio||(a.kind==MediaKind::Video&&a.has_audio)),"Clip has no audio");
 let start=audio::sample_ceil(c.source_in)?;let end=audio::sample_floor(c.source_in.checked_add(c.duration).context("Source range overflow")?)?;
 ensure!(end>start,"Clip is too short to analyze");Ok((start,end))
}
/// Peak test on both channels, in 10 ms windows. Nonfinite samples are treated as
/// unknown/non-silent. The callback must return all requested stereo frames.
pub fn analyze<F>(p:&Project,id:&str,opts:&Options,mut read:F)->Result<Plan>
where F:FnMut(u64,usize)->Result<Vec<f32>>{
 ensure!((-100.0..=-6.0).contains(&opts.threshold_db)&&(50..=60000).contains(&opts.minimum_ms)&&opts.padding_ms<=5000,"Invalid silence options");
 let (first,last)=source_range(p,id)?;
 let c=p.clips.iter().find(|c|c.id==id).unwrap();
 let threshold=10.0_f64.powf(opts.threshold_db/20.0) as f32;
 let min=u64::from(opts.minimum_ms)*48;let pad=u64::from(opts.padding_ms)*48;
 let mut words:Vec<(i64,i64)>=if opts.protect_words{p.captions.iter().filter(|cap|p.caption_links.get(&cap.id).is_some_and(|l|l.clip_id==id)).flat_map(|cap|cap.words.iter().map(|w|(w.start,w.end))).collect()}else{vec![]};
 words.sort_unstable();
 let mut merged:Vec<(i64,i64)>=vec![];
 for (start,end) in words{if let Some(last)=merged.last_mut(){if start<=last.1{last.1=last.1.max(end);continue}}merged.push((start,end));}
 let map=|s:u64|->Result<i64>{let source=i64::try_from(i128::from(s)*5)?;c.start.checked_add(source-c.source_in).context("Silence timeline overflow")};
 let mut ranges=Vec::new();let mut run=None;
 let finish=|start:u64,end:u64,ranges:&mut Vec<Range>|->Result<()>{
   if end-start>=min&&end-start>2*pad{
     ranges.push(Range{start:map(start+pad)?,end:map(end-pad)?});
   }
   ensure!(ranges.len()<=1000,"Too many candidate cuts; increase minimum duration");Ok(())
 };
 let mut at=first;
 while at<last{
   let n=(last-at).min(480) as usize;
   let pcm=read(at,n)?;ensure!(pcm.len()==n*2,"Incomplete decoded audio; cannot reliably analyze this clip");
   let start=map(at)?;let end=map(at+n as u64)?;
   let i=merged.partition_point(|&(_,b)|b<=start);
   let protected=merged.get(i).is_some_and(|&(a,_)|a<end);
   let quiet=!protected&&pcm.iter().all(|v|v.is_finite()&&v.abs()<=threshold);
   if quiet{if run.is_none(){run=Some(at);}}else if let Some(a)=run.take(){finish(a,at,&mut ranges)?;}
   at+=n as u64;
 }
 if let Some(a)=run{finish(a,last,&mut ranges)?;}
 build_plan(p,id,ranges,opts.compact)
}
/// Assemble ordinary atomic edits. The default leaves gaps and never changes
/// other clips or project duration. Compact mode only closes gaps in this clip.
pub fn build_plan(p:&Project,id:&str,ranges:Vec<Range>,compact:bool)->Result<Plan>{
 let c=p.clips.iter().find(|c|c.id==id).context("Unknown analysis clip")?;
 ensure!(ranges.len()<=1000,"Too many candidate cuts");
 let end=c.end().context("Clip range overflow")?;
 let mut cursor=c.start;let mut keep=Vec::new();let mut removed=0;
 for r in &ranges{
   ensure!(r.start>=cursor&&r.end>r.start&&r.end<=end,"Invalid proposed cut range");
   if cursor<r.start{keep.push((cursor,r.start));}removed+=r.end-r.start;cursor=r.end;
 }
 if cursor<end{keep.push((cursor,end));}
 // An entirely silent clip is reported but cannot be deleted by this helper.
 ensure!(!keep.is_empty(),"Entire clip is silent; delete it explicitly if desired");
 if ranges.is_empty(){return Ok(Plan{clip_id:id.into(),ranges,removed_ticks:0,compact,edits:vec![]})}
 ensure!(!p.track_locked(c.track),"Unlock the track before generating cut edits");
 let mut edits=vec![Edit::AssertClipWindow{id:id.into(),asset:c.asset.clone(),start:c.start,source_in:c.source_in,duration:c.duration,track:c.track}];
 // Work right-to-left: the original ID continues to identify the left piece.
 let mut current_end=end;let mut seq=0usize;let mut segments=Vec::new();
 let mut used:std::collections::BTreeSet<String>=p.clips.iter().map(|c|c.id.clone()).chain(p.captions.iter().map(|c|c.id.clone())).chain(p.caption_links.keys().cloned()).collect();
 let mut next=||{loop{seq+=1;let name=format!("{id}-silence-{seq}");if used.insert(name.clone()){break name}}};
 for r in ranges.iter().rev(){
   if r.end<current_end{
     let right=next();edits.push(Edit::SplitClip{id:id.into(),new_id:right.clone(),tick:r.end});segments.push((right,r.end,current_end-r.end));
   }
   if r.start>c.start{
     let cut=next();edits.push(Edit::SplitClip{id:id.into(),new_id:cut.clone(),tick:r.start});edits.push(Edit::RemoveClip{id:cut});
   }else{edits.push(Edit::RemoveClip{id:id.into()});}
   current_end=r.start;
 }
 if current_end>c.start{segments.push((id.into(),c.start,current_end-c.start));}
 if compact{
   segments.sort_by_key(|s|s.1);let mut at=c.start;
   for (id,start,duration) in segments{if start!=at{edits.push(Edit::MoveClip{id,start:at,track:c.track});}at+=duration;}
 }
 let mut check=p.clone();check.apply(&edits)?;
 Ok(Plan{clip_id:id.into(),ranges,removed_ticks:removed,compact,edits})
}
#[cfg(test)]mod tests{
 use super::*;use crate::{Asset,Clip,Rate};
 fn p()->Project{let mut p=Project::new(160,90,Rate{num:30,den:1},720000);p.assets.insert("a".into(),Asset{path:"voice.wav".into(),kind:MediaKind::Audio,duration:720000,has_audio:true,generator:None});p.clips.push(Clip::new("voice".into(),"a".into(),240000,48000,480000,0));p}
 #[test]fn analyze_is_read_only_and_compaction_is_explicit(){
   let mut p=p();let before=serde_json::to_string(&p).unwrap();
   let reader=|at:u64,n:usize|Ok((at..at+n as u64).flat_map(|s|{let a=if (33600..62400).contains(&s){0.0}else{0.3};[a,a]}).collect());
   let opts=Options{minimum_ms:400,padding_ms:100,..Default::default()};
   let plan=analyze(&p,"voice",&opts,reader).unwrap();assert_eq!(serde_json::to_string(&p).unwrap(),before);
   assert_eq!(plan.ranges,vec![Range{start:384000,end:480000}]);assert_eq!(plan.removed_ticks,96000);
   let compact=build_plan(&p,"voice",plan.ranges.clone(),true).unwrap();
   p.apply(&compact.edits).unwrap();assert_eq!(p.clips.len(),2);assert_eq!(p.clips[0].end(),Some(p.clips[1].start));assert_eq!(p.clips[1].source_in,288000);
   assert!(p.apply(&plan.edits).is_err());
 }
 #[test]fn silence_does_not_remove_protected_words(){
   let mut p=p();p.apply(&[Edit::AddLinkedCaption{clip_id:"voice".into(),caption:crate::Caption{id:"w".into(),font_id:None,style:Default::default(),words:vec![crate::Word{text:"quiet".into(),start:144000,end:336000}]}}]).unwrap();
   let plan=analyze(&p,"voice",&Options::default(),|_,n|Ok(vec![0.0;n*2])).unwrap();
   assert!(plan.ranges.iter().all(|r|r.end<=336000||r.start>=528000));
   assert!(analyze(&p,"voice",&Options::default(),|_,n|Ok(vec![0.0;n*2-1])).is_err());
 }
}
