//! Pure shared timeline sampling and fit geometry for desktop and browser.
use anyhow::{bail,Result};
use serde::Serialize;
use crate::{Project,MediaKind,Clip};
#[derive(Debug,Clone,Serialize)]
pub struct Sample {pub clip:String,#[serde(skip_serializing_if="std::ops::Not::not")]pub pinned:bool,#[serde(skip_serializing_if="std::ops::Not::not")]pub filtered:bool,pub asset:String,pub source_tick:i64,pub x:f64,pub y:f64,pub scale_x:f64,pub scale_y:f64,pub opacity:u8,pub rotation:f64,pub anchor_x:f64,pub anchor_y:f64,pub color:crate::color::Matrix,pub blend:crate::color::BlendMode,pub raster:crate::raster::Raster}
#[derive(Debug,Clone,Serialize)]
pub struct Geometry{pub x:i32,pub y:i32,pub width:u32,pub height:u32,pub opacity:u8,pub cos_q:i32,pub sin_q:i32,pub color:crate::color::Matrix,pub blend_code:u32,pub raster:crate::raster::Raster}
impl Sample {
    pub fn from_clip(c:&Clip,tick:i64)->Self{let local=tick-c.start;Self{clip:c.id.clone(),pinned:c.surface.is_some(),asset:c.asset.clone(),source_tick:c.visual_tick(local),filtered:c.roto.is_some()||!c.effects.is_empty(),x:c.x.sample(local),y:c.y.sample(local),scale_x:c.scale_x.sample(local).clamp(0.0,16.0),scale_y:c.scale_y.sample(local).clamp(0.0,16.0),opacity:(c.opacity.sample(local).clamp(0.0,1.0)*255.0).round() as u8,rotation:c.rotation.sample(local),anchor_x:c.anchor_x,anchor_y:c.anchor_y,color:c.grade.matrix(local),blend:c.blend,raster:crate::raster::Raster{sampling_code:c.sampling as u32,mask:c.mask.sample(local),..Default::default()}}}
    pub fn geometry(&self,cw:u32,ch:u32,sw:u32,sh:u32)->Result<Option<Geometry>>{
        if cw==0||ch==0||sw==0||sh==0{bail!("Invalid image dimensions")}
        if self.scale_x==0.0||self.scale_y==0.0||self.opacity==0{return Ok(None)}
        let scale=(cw as f64/sw as f64).min(ch as f64/sh as f64);
        let w=(sw as f64*scale*self.scale_x).round().clamp(1.0,16384.0) as u32;
        let h=(sh as f64*scale*self.scale_y).round().clamp(1.0,16384.0) as u32;
        let (cos_q,sin_q)=crate::rotation::rotation_coefficients(self.rotation);
        // Keep the selected source-relative anchor fixed in the original fitted rectangle.
        // Compose a shifted rectangle, using the same quantized rotation as the renderer.
        let base_w=(sw as f64*scale).round().clamp(1.0,16384.0);
        let base_h=(sh as f64*scale).round().clamp(1.0,16384.0);
        let ax=self.anchor_x-0.5;let ay=self.anchor_y-0.5;
        let cos=f64::from(cos_q)/f64::from(crate::rotation::ROT_Q);
        let sin=f64::from(sin_q)/f64::from(crate::rotation::ROT_Q);
        let shift_x=ax*base_w-(cos*ax*f64::from(w)-sin*ay*f64::from(h));
        let shift_y=ay*base_h-(sin*ax*f64::from(w)+cos*ay*f64::from(h));
        let finite=|v:f64|if v.is_finite(){v.clamp(-500000.0,500000.0)}else{0.0};
        let px=finite(self.x)+shift_x;let py=finite(self.y)+shift_y;
        let ix=px.round() as i32;let iy=py.round() as i32;
        let raster=crate::raster::Raster{offset_x_q8:((px-f64::from(ix))*256.0).round() as i32,offset_y_q8:((py-f64::from(iy))*256.0).round() as i32,..self.raster};
        Ok(Some(Geometry{x:(cw as i32-w as i32)/2+ix,y:(ch as i32-h as i32)/2+iy,width:w,height:h,opacity:self.opacity,cos_q,sin_q,color:self.color,blend_code:self.blend as u32,raster}))
    }
}
pub fn samples(p:&Project,frame:u64)->Result<Vec<Sample>>{
    samples_at(p,p.fps.frame_tick(frame)?)
}
pub fn samples_at(p:&Project,tick:i64)->Result<Vec<Sample>>{
    if tick<0||tick>=p.duration{bail!("Time outside project")}
    Ok(p.active_clips(tick).into_iter().filter(|c|c.includes_video()&&p.track_visible(c.track)&&p.assets[&c.asset].kind!=MediaKind::Audio).map(|c|Sample::from_clip(c,tick)).collect())
}
