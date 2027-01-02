//! Shared nondestructive timeline editing and snapping. UI previews return ordinary edits.
use anyhow::{ensure,Context,Result};
use serde::{Serialize,Deserialize};
use crate::{Clip,Edit,FadeWindow,Project,Property,Rate,TICKS_PER_SECOND};
pub fn trim_window(c:&Clip,start:i64,end:i64)->Result<Clip>{
    ensure!(start>=c.start&&end<=c.end().context("Clip end overflow")?&&end>start,"Trim window must be inside the clip");
    resize_window(c,start,end)
}
// Roll and slide may recover source handles beyond an earlier trim. Keep the
// clocks of retained animation, fades and effects fixed relative to source.
pub(crate) fn resize_window(c:&Clip,start:i64,end:i64)->Result<Clip>{
    ensure!(start>=0 && end>start && c.start>=0,"Trim would remove a clip");
    let old_end=c.end().context("Clip end overflow")?;
    ensure!(start<old_end && end>c.start,"Trim would cross a neighboring cut");
    let cut=start-c.start;
    ensure!(c.source_in.checked_add(cut).is_some_and(|v|v>=0),"Not enough source media before this cut");
    if start<c.start || end>old_end {
        ensure!(!c.effects.iter().any(|fx|fx.edge.is_some()),"Remove the cut transition before extending this edge");
    }
    let mut out=c.clone();out.start=start;out.duration=end-start;
    out.source_in=c.source_in.checked_add(cut).context("Source time overflow")?;
    if let Some(r)=&mut out.ramp{r.offset=r.offset.checked_add(cut).context("Ramp offset overflow")?;}
    for fx in &mut out.effects{fx.amount=fx.amount.shifted(-cut)?;fx.phase=fx.phase.checked_add(cut).context("Effect clock overflow")?;}
    // A trimmed edge is no longer a complete preset. Preserve the sampled
    // motion on the retained interval and release its association with the cut.
    out.effects.retain_mut(|fx|{
        if let Some(edge)=fx.edge{
            let incoming=edge.side==crate::cuts::Side::In;
            if (incoming && cut>=edge.ticks)||(!incoming && end-c.start<=c.duration-edge.ticks){return false}
            if (incoming && cut>0)||(!incoming && end-c.start<c.duration)||edge.ticks>out.duration{fx.edge=None;}
        }
        true
    });
    if let Some(pin)=&mut out.surface {
        for key in &mut pin.keys { key.tick=key.tick.checked_sub(cut).context("Surface time overflow")?; }
    }
    for p in Property::ALL{let shifted=p.get(c).shifted(-cut)?;*p.curve(&mut out)=shifted;}
    if c.fade_in!=0||c.fade_out!=0||c.fade_window.is_some(){let env=c.envelope();out.fade_window=Some(FadeWindow{offset:env.offset.checked_add(cut).context("Fade offset overflow")?,duration:env.duration});}
    Ok(out)
}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum DragKind{Move,TrimStart,TrimEnd}
#[derive(Debug,Clone,Serialize)]
pub struct DragPreview{pub start:i64,pub duration:i64,pub track:i32,pub snapped:bool,pub edit:Edit}
pub fn nearest_frame(rate:Rate,tick:i64)->Result<i64>{
    ensure!(tick>=0&&rate.num>0&&rate.den>0,"Invalid frame time");
    let den=i128::from(TICKS_PER_SECOND)*i128::from(rate.den);
    let n=i128::from(tick)*i128::from(rate.num);
    let frame=u64::try_from((n+den/2)/den)?;
    rate.frame_tick(frame)
}
pub fn drag(p:&Project,id:&str,kind:DragKind,desired:i64,track:i32,threshold:i64,playhead:i64,snap:bool)->Result<DragPreview>{
    let c=p.clips.iter().find(|c|c.id==id).context("Unknown clip")?;
    ensure!(threshold>=0,"Invalid snap threshold");
    ensure!(!p.track_locked(c.track),"Source track is locked");if kind==DragKind::Move{ensure!(!p.track_locked(track),"Destination track is locked");}
    let end=c.end().context("Clip end overflow")?;
    let (min,max)=match kind{DragKind::Move=>(0,p.duration-c.duration),DragKind::TrimStart=>(c.start,end-1),DragKind::TrimEnd=>(c.start+1,end)};
    let raw=desired.clamp(min,max);let mut result=raw;let mut snapped=false;
    if snap{
        let frame=nearest_frame(p.fps,raw)?.clamp(min,max);
        let mut best:Option<(u64,i64)>=None;
        let mut consider=|candidate:i64|{
            if candidate<min||candidate>max{return}
            let distance=candidate.abs_diff(raw);
            if distance<=threshold as u64&&best.is_none_or(|(d,t)|(distance,candidate)<(d,t)){best=Some((distance,candidate));}
        };
        // Align either edge of a moving clip with project/clip/playhead edges.
        for edge in std::iter::once(0).chain(std::iter::once(p.duration)).chain(std::iter::once(playhead)).chain(p.markers.iter().map(|m|m.tick)).chain(p.timeline_range.into_iter().flat_map(|r|[r.start,r.end])).chain(p.clips.iter().filter(|v|v.id!=id).flat_map(|v|[v.start,v.end().unwrap_or(v.start)])){
            consider(edge);if kind==DragKind::Move{if let Some(v)=edge.checked_sub(c.duration){consider(v);}}
        }
        result=best.map(|(_,t)|t).unwrap_or(frame);snapped=result!=raw;
    }
    let (start,duration,track,edit)=match kind{
      DragKind::Move=>(result,c.duration,track,Edit::MoveClip{id:id.into(),start:result,track}),
      DragKind::TrimStart=>(result,end-result,c.track,Edit::TrimWindow{id:id.into(),start:result,end}),
      DragKind::TrimEnd=>(c.start,result-c.start,c.track,Edit::TrimWindow{id:id.into(),start:c.start,end:result})
    };
    Ok(DragPreview{start,duration,track,snapped,edit})
}
#[cfg(test)]mod tests{
 use super::*;use crate::{Asset,MediaKind};
 #[test]fn move_snaps_either_edge_and_trims_in_bounds(){
  let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
  let a=Asset{path:"a.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None};
  p.apply(&[Edit::AddAsset{id:"a".into(),asset:a},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,100,40000,0)},Edit::AddClip{clip:Clip::new("b".into(),"a".into(),100000,0,40000,1)}]).unwrap();
  let d=drag(&p,"c",DragKind::Move,60500,1,1000,0,true).unwrap();assert_eq!(d.start,60000);assert_eq!(d.track,1);assert!(d.snapped);p.apply(&[d.edit]).unwrap();
  let d=drag(&p,"c",DragKind::TrimStart,69000,1,0,0,false).unwrap();assert_eq!(d.duration,31000);p.apply(&[d.edit]).unwrap();assert_eq!(p.clips[0].source_in,9100);
  assert_eq!(nearest_frame(Rate{num:30000,den:1001},8100).unwrap(),8008);
  assert_eq!(drag(&p,"c",DragKind::TrimEnd,0,1,0,0,false).unwrap().duration,1);
 }
}
