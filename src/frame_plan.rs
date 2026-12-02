//! Pure shared timeline sampling and fit geometry for desktop and browser.
use anyhow::{bail,Result};
use serde::Serialize;
use crate::{Project,MediaKind,Clip};
#[derive(Debug,Clone,Serialize)]
pub struct Sample {pub clip:String,pub asset:String,pub source_tick:i64,pub x:f64,pub y:f64,pub scale_x:f64,pub scale_y:f64,pub opacity:u8,pub rotation:f64,pub anchor_x:f64,pub anchor_y:f64,pub color:crate::color::Matrix,pub blend:crate::color::BlendMode}
#[derive(Debug,Clone,Serialize)]
pub struct Geometry{pub x:i32,pub y:i32,pub width:u32,pub height:u32,pub opacity:u8,pub cos_q:i32,pub sin_q:i32,pub color:crate::color::Matrix,pub blend_code:u32}
impl Sample {
    pub fn from_clip(c:&Clip,tick:i64)->Self{let local=tick-c.start;Self{clip:c.id.clone(),asset:c.asset.clone(),source_tick:c.source_in+local,x:c.x.sample(local),y:c.y.sample(local),scale_x:c.scale_x.sample(local).clamp(0.0,16.0),scale_y:c.scale_y.sample(local).clamp(0.0,16.0),opacity:(c.opacity.sample(local).clamp(0.0,1.0)*255.0).round() as u8,rotation:c.rotation.sample(local),anchor_x:c.anchor_x,anchor_y:c.anchor_y,color:c.grade.matrix(local),blend:c.blend}}
    pub fn geometry(&self,cw:u32,ch:u32,sw:u32,sh:u32)->Result<Option<Geometry>>{
        if cw==0||ch==0||sw==0||sh==0{bail!("Invalid image dimensions")}
        if self.scale_x==0.0||self.scale_y==0.0||self.opacity==0{return Ok(None)}
        let scale=(cw as f64/sw as f64).min(ch as f64/sh as f64);
        let w=(sw as f64*scale*self.scale_x).round().clamp(1.0,16384.0) as u32;
        let h=(sh as f64*scale*self.scale_y).round().clamp(1.0,16384.0) as u32;
        let (cos_q,sin_q)=crate::compositor::rotation_coefficients(self.rotation);
        // Keep the selected source-relative anchor fixed in the original fitted rectangle.
        // Compose a shifted rectangle, using the same quantized rotation as the renderer.
        let base_w=(sw as f64*scale).round().clamp(1.0,16384.0);
        let base_h=(sh as f64*scale).round().clamp(1.0,16384.0);
        let ax=self.anchor_x-0.5;let ay=self.anchor_y-0.5;
        let cos=f64::from(cos_q)/f64::from(crate::compositor::ROT_Q);
        let sin=f64::from(sin_q)/f64::from(crate::compositor::ROT_Q);
        let shift_x=ax*base_w-(cos*ax*f64::from(w)-sin*ay*f64::from(h));
        let shift_y=ay*base_h-(sin*ax*f64::from(w)+cos*ay*f64::from(h));
        Ok(Some(Geometry{x:(cw as i32-w as i32)/2+self.x.round().clamp(-500_000.0,500_000.0) as i32+shift_x.round() as i32,y:(ch as i32-h as i32)/2+self.y.round().clamp(-500_000.0,500_000.0) as i32+shift_y.round() as i32,width:w,height:h,opacity:self.opacity,cos_q,sin_q,color:self.color,blend_code:self.blend as u32}))
    }
}
pub fn samples(p:&Project,frame:u64)->Result<Vec<Sample>>{
    let tick=p.fps.frame_tick(frame)?;
    if tick>=p.duration{bail!("Frame outside project")}
    Ok(p.active_clips(tick).into_iter().filter(|c|p.assets[&c.asset].kind!=MediaKind::Audio).map(|c|Sample::from_clip(c,tick)).collect())
}
