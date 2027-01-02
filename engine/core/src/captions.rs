//! Turn a transcript on the edited timeline into ordinary editable caption transactions.
use anyhow::{ensure,Result};
use serde::{Serialize,Deserialize};
use crate::{Caption,CaptionStyle,Edit,Project,Word,TICKS_PER_SECOND};
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct GroupOptions{
 pub prefix:String,pub max_words:usize,pub gap_ticks:i64,pub max_ticks:i64,
 pub break_on_punctuation:bool,pub font_id:Option<String>,pub style:CaptionStyle,
}
impl Default for GroupOptions{
 fn default()->Self{Self{prefix:"speech".into(),max_words:3,gap_ticks:TICKS_PER_SECOND/2,max_ticks:3*TICKS_PER_SECOND,break_on_punctuation:false,font_id:None,style:CaptionStyle{word_pop:0.12,shadow_opacity:160,..Default::default()}}}
}
/// TTS Render v1 interchange. Sample indices, not the redundant decimal seconds,
/// are authoritative. Both forced-alignment and experimental attention output
/// use this shape; the latter must be explicitly permitted.
#[derive(Debug,Deserialize)]
struct Timing{
 schema_version:u32,alignment_method:String,sample_rate:u32,
 duration_samples:Option<u64>,transcript_coverage_matches:Option<bool>,
 words:Vec<SampleWord>,
}
#[derive(Debug,Deserialize)]
struct SampleWord{text:String,start_sample:u64,end_sample:u64}
#[derive(Debug,Deserialize)]
#[serde(untagged)]
enum Transcript{Timeline(Vec<Word>),Tts(Timing)}
/// Parse timeline words or map TTS sample indices through a specific audio clip.
/// Partial words at trim edges are intentionally clipped, not retimed.
pub fn import_words(project:&Project,json:&str,clip_id:Option<&str>,allow_experimental:bool)->Result<Vec<Word>>{
 match serde_json::from_str::<Transcript>(json)?{
   Transcript::Timeline(words)=>{ensure!(clip_id.is_none(),"Timeline words already use project ticks; do not specify a narration clip");Ok(words)}
   Transcript::Tts(t)=>{
     ensure!(t.schema_version==1&&(8000..=384000).contains(&t.sample_rate),"Unsupported TTS timing schema or sample rate");
     ensure!(!t.alignment_method.trim().is_empty()&&t.transcript_coverage_matches!=Some(false),"TTS alignment failed transcript coverage");
     ensure!(allow_experimental||(!t.alignment_method.contains("experimental")&&t.transcript_coverage_matches==Some(true)),"Unverified TTS alignment; explicitly allow experimental timing after review");
     let id=clip_id.ok_or_else(||anyhow::anyhow!("TTS timing requires a narration clip ID"))?;
     let clip=project.clips.iter().find(|c|c.id==id).ok_or_else(||anyhow::anyhow!("Unknown narration clip {id}"))?;
     let asset=project.assets.get(&clip.asset).ok_or_else(||anyhow::anyhow!("Narration asset missing"))?;
     ensure!(clip.includes_audio()&&(asset.kind==crate::MediaKind::Audio||asset.has_audio),"Narration clip has no audio");
     ensure!(!t.words.is_empty()&&t.words.len()<=100_000,"Invalid TTS word count");
     // Exact rational rounding prevents cumulative drift at 44.1 kHz.
     let ticks=|sample:u64|->Result<i64>{Ok(i64::try_from((i128::from(sample)*i128::from(TICKS_PER_SECOND)+i128::from(t.sample_rate)/2)/i128::from(t.sample_rate))?)};
     if let Some(duration)=t.duration_samples{
       // Media probing may round container duration. Reject a materially different take.
       ensure!(ticks(duration)?.abs_diff(asset.duration)<=TICKS_PER_SECOND as u64/100,"Narration duration differs from TTS timing (over 10 ms)");
     }
     let source_end=clip.source_in.checked_add(clip.duration).ok_or_else(||anyhow::anyhow!("Narration clip range overflow"))?;
     let mut previous=0;let mut words=Vec::new();
     for w in t.words{
       ensure!(w.start_sample>=previous&&w.end_sample>w.start_sample&&t.duration_samples.is_none_or(|d|w.end_sample<=d),"Invalid TTS sample interval for {}",w.text);
       previous=w.end_sample;
       let start=ticks(w.start_sample)?;let end=ticks(w.end_sample)?;
       ensure!(end>start&&end<=asset.duration.saturating_add(TICKS_PER_SECOND/100),"TTS word outside narration media");
       let start=start.max(clip.source_in);let end=end.min(source_end);
       if end<=start{continue}
       let map=|tick:i64|clip.start.checked_add(tick-clip.source_in).ok_or_else(||anyhow::anyhow!("Narration timeline overflow"));
       words.push(Word{text:w.text,start:map(start)?,end:map(end)?});
     }
     ensure!(!words.is_empty(),"Narration clip contains no timed words");Ok(words)
   }
 }
}
/// For TTS, group the entire source take and preserve all groups even outside the
/// current trim. Timeline transcripts remain independent ordinary captions.
pub fn import_edits(project:&Project,json:&str,clip_id:Option<&str>,allow_experimental:bool,opts:&GroupOptions)->Result<Vec<Edit>>{
 let Some(id)=clip_id else{return group(project,&import_words(project,json,None,allow_experimental)?,opts)};
 let clip=project.clips.iter().find(|c|c.id==id).ok_or_else(||anyhow::anyhow!("Unknown narration clip"))?;
 let asset=project.assets.get(&clip.asset).ok_or_else(||anyhow::anyhow!("Missing narration asset"))?;
 let mut full=Project::new(project.width,project.height,project.fps,asset.duration);
 full.assets.insert(clip.asset.clone(),asset.clone());
 full.clips.push(crate::Clip::new(id.into(),clip.asset.clone(),0,0,asset.duration,clip.track));
 let words=import_words(&full,json,Some(id),allow_experimental)?;
 let scratch=Project::new(project.width,project.height,project.fps,asset.duration);
 let ops=group(&scratch,&words,opts)?.into_iter().map(|op|match op{
   Edit::AddCaption{caption}=>Edit::AddLinkedCaption{clip_id:id.into(),caption},
   _=>unreachable!("group only produces add_caption"),
 }).collect::<Vec<_>>();
 let mut check=project.clone();check.apply(&ops)?;
 // Avoid unintentionally creating a second subtitle layer on the same range.
 for op in &ops{if let Edit::AddLinkedCaption{caption,..}=op{
   if let Some(c)=check.captions.iter().find(|c|c.id==caption.id){
     let start=c.words[0].start;let end=c.words.last().unwrap().end;
     ensure!(!project.captions.iter().any(|old|old.words[0].start<end&&old.words.last().unwrap().end>start),"Transcript overlaps an existing caption");
   }
 }}
 Ok(ops)
}
/// Input is ordered, non-overlapping and in project ticks, never source-local seconds.
pub fn group(project:&Project,words:&[Word],opts:&GroupOptions)->Result<Vec<Edit>>{
 ensure!(!opts.prefix.is_empty()&&opts.prefix.len()<=80&&opts.prefix.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_'||c=='.'),"Invalid caption prefix");
 ensure!((1..=32).contains(&opts.max_words)&&opts.gap_ticks>=0&&opts.max_ticks>0&&opts.style.valid(),"Invalid caption grouping options");
 ensure!(!words.is_empty()&&words.len()<=100_000,"Transcript must contain 1..100000 words");
 let mut groups:Vec<Vec<Word>>=vec![];let mut current:Vec<Word>=vec![];let mut previous_end=0;
 for word in words{
   let text=word.text.trim();
   ensure!(!text.is_empty()&&text.len()<=512&&!text.chars().any(char::is_control),"Invalid transcript word");
   ensure!(word.start>=previous_end&&word.end>word.start&&word.end<=project.duration,"Invalid or overlapping transcript word timing at {text}");
   let split=current.first().is_some_and(|first|{
     let prev=current.last().unwrap();
     current.len()>=opts.max_words||word.start-prev.end>opts.gap_ticks||word.end-first.start>opts.max_ticks||
       (opts.break_on_punctuation&&prev.text.ends_with(['.','!','?']))
   });
   if split{groups.push(std::mem::take(&mut current));}
   current.push(Word{text:text.into(),start:word.start,end:word.end});previous_end=word.end;
 }
 if !current.is_empty(){groups.push(current);}
 let mut ops=Vec::with_capacity(groups.len());
 for (index,words) in groups.into_iter().enumerate(){
   let start=words[0].start;let end=words.last().unwrap().end;
   ensure!(!project.captions.iter().any(|c|c.words.first().is_some_and(|w|w.start<end)&&c.words.last().is_some_and(|w|w.end>start)),"Transcript overlaps an existing caption; remove or use a different timeline range");
   ops.push(Edit::AddCaption{caption:Caption{id:format!("{}-{:05}",opts.prefix,index+1),words,font_id:opts.font_id.clone(),style:opts.style.clone()}});
 }
 // Apply on a copy first: collisions and any project invariant fail before caller mutates.
 let mut check=project.clone();check.apply(&ops)?;Ok(ops)
}
#[cfg(test)]mod tests{
 use super::*;use crate::Rate;
 fn w(t:&str,start:i64,end:i64)->Word{Word{text:t.into(),start,end}}
 fn p()->Project{Project::new(720,1280,Rate{num:30,den:1},10*TICKS_PER_SECOND)}
 #[test]fn tts_sample_times_map_through_trim_and_clip_offset(){
   let mut p=p();
   p.assets.insert("voice".into(),crate::Asset{path:"voice.wav".into(),kind:crate::MediaKind::Audio,duration:240000,has_audio:true,generator:None});
   p.clips.push(crate::Clip::new("narration".into(),"voice".into(),480000,60000,120000,1));
   let json=r#"{"schema_version":1,"alignment_method":"qwen3-forced-aligner-0.6b-q8","sample_rate":44100,"duration_samples":44100,"transcript_coverage_matches":true,"words":[{"text":"A","start_sample":0,"end_sample":22050},{"text":"B","start_sample":22050,"end_sample":44100}]}"#;
   let w=import_words(&p,json,Some("narration"),false).unwrap();
   assert_eq!((w[0].start,w[0].end,w[1].start,w[1].end),(480000,540000,540000,600000));
   assert!(import_words(&p,json,None,false).is_err());
   assert!(import_words(&p,&json.replace("44100,\"transcript","22050,\"transcript"),Some("narration"),false).is_err());
   assert!(import_words(&p,&json.replace("true","false"),Some("narration"),true).is_err());
   let experimental=json.replace("qwen3-forced-aligner-0.6b-q8","drama3_attention_experimental");
   assert!(import_words(&p,&experimental,Some("narration"),false).is_err());
   assert!(import_words(&p,&experimental,Some("narration"),true).is_ok());
 }
 #[test]fn linked_caption_moves_trims_restores_splits_and_duplicates(){
   let mut p=p();
   p.assets.insert("voice".into(),crate::Asset{path:"voice.wav".into(),kind:crate::MediaKind::Audio,duration:240000,has_audio:true,generator:None});
   p.clips.push(crate::Clip::new("narration".into(),"voice".into(),480000,60000,120000,1));
   let json=r#"{"schema_version":1,"alignment_method":"qwen3-forced-aligner-0.6b-q8","sample_rate":44100,"duration_samples":44100,"transcript_coverage_matches":true,"words":[{"text":"A","start_sample":0,"end_sample":22050},{"text":"B","start_sample":22050,"end_sample":44100}]}"#;
   let opts=GroupOptions{max_words:1,..Default::default()};
   let edits=import_edits(&p,json,Some("narration"),false,&opts).unwrap();p.apply(&edits).unwrap();
   assert_eq!(p.caption_links.len(),2);
   p.apply(&[Edit::MoveClip{id:"narration".into(),start:720000,track:1}]).unwrap();
   assert_eq!(p.captions[0].words[0].start,720000);
   p.apply(&[Edit::TrimClip{id:"narration".into(),source_in:120000,duration:120000}]).unwrap();
   assert_eq!(p.captions.len(),1);assert_eq!(p.captions[0].words[0].text,"B");
   p.apply(&[Edit::TrimClip{id:"narration".into(),source_in:0,duration:240000}]).unwrap();
   assert_eq!(p.captions.len(),2);assert_eq!(p.captions[0].words[0].start,720000);
   p.apply(&[Edit::SplitClip{id:"narration".into(),new_id:"right".into(),tick:840000}]).unwrap();
   assert_eq!(p.caption_links.len(),4);assert_eq!(p.captions.len(),2);
   p.apply(&[Edit::MoveClip{id:"right".into(),start:1200000,track:2},Edit::DuplicateClip{id:"right".into(),new_id:"copy".into(),start:1440000,track:2}]).unwrap();
   assert_eq!(p.captions.len(),3);
   assert!(p.captions.iter().any(|c|c.words[0].start==1200000&&c.words[0].text=="B"));
   assert!(p.captions.iter().any(|c|c.words[0].start==1440000&&c.words[0].text=="B"));
   p.apply(&[Edit::RemoveClip{id:"right".into()}]).unwrap();assert_eq!(p.captions.len(),2);
   let style=CaptionStyle{word_pop:0.3,..Default::default()};
   p.apply(&[Edit::SetAllCaptionStyles{style:style.clone()}]).unwrap();
   assert!(p.caption_links.values().all(|l|l.source.style==style));
   let restored:Project=serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();restored.validate().unwrap();
 }
 #[test]fn grouping_preserves_every_word_and_tick(){
   let mut p=p();let words=vec![w("One",0,100),w("two",100,200),w("three.",200,300),w("four",300,400),w("five",200000,210000)];
   let opts=GroupOptions{max_words:2,gap_ticks:1000,..Default::default()};
   let edits=group(&p,&words,&opts).unwrap();p.apply(&edits).unwrap();
   assert_eq!(p.captions.iter().map(|c|c.words.len()).collect::<Vec<_>>(),vec![2,2,1]);
   for (a,b) in p.captions.iter().flat_map(|c|c.words.iter()).zip(&words){assert_eq!((&a.text,a.start,a.end),(&b.text,b.start,b.end));}
   assert!(group(&p,&words,&opts).is_err());
 }
 #[test]fn punctuation_and_duration_are_optional_boundaries(){
   let p=p();let words=vec![w("Yes.",0,10),w("Then",10,30),w("go",30,100)];
   let opts=GroupOptions{max_words:8,break_on_punctuation:true,max_ticks:50,..Default::default()};
   assert_eq!(group(&p,&words,&opts).unwrap().len(),3);
   assert!(group(&p,&[w("bad",4,10),w("overlap",8,12)],&opts).is_err());
   assert!(p.captions.is_empty());
 }
}
