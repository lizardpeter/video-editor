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
