//! Native and WASM share procedural media generation. Nothing is written to source files.
use anyhow::{ensure,Result};
use image::{Rgba,RgbaImage};
use serde::{Serialize,Deserialize};
use crate::animation::Curve;
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Shape{#[default]Rectangle,RoundedRectangle,Ellipse,Ring}
impl Shape{pub const ALL:[Self;4]=[Self::Rectangle,Self::RoundedRectangle,Self::Ellipse,Self::Ring];pub fn label(self)->&'static str{match self{Self::Rectangle=>"Rectangle",Self::RoundedRectangle=>"Rounded rectangle",Self::Ellipse=>"Ellipse",Self::Ring=>"Ring"}}}
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum FillKind{#[default]Solid,LinearGradient,RadialGradient,Checkerboard}
impl FillKind{pub const ALL:[Self;4]=[Self::Solid,Self::LinearGradient,Self::RadialGradient,Self::Checkerboard];pub fn label(self)->&'static str{match self{Self::Solid=>"Solid",Self::LinearGradient=>"Linear gradient",Self::RadialGradient=>"Radial gradient",Self::Checkerboard=>"Checkerboard"}}}
fn constant(v:f64)->Curve{Curve::constant(v)}
/// Generator time is source-local ticks. All fields are serializable and independent of the UI.
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Generator{
 pub width:u32,pub height:u32,pub shape:Shape,pub fill:FillKind,pub color_a:[u8;4],pub color_b:[u8;4],
 pub angle:Curve,pub radius:Curve,pub ring_width:Curve,pub gradient_shift:Curve,pub checker_size:u32,
 #[serde(skip_serializing_if="Option::is_none")]pub title:Option<crate::title::Title>,
}
impl Default for Generator{fn default()->Self{Self{width:640,height:360,shape:Shape::Rectangle,fill:FillKind::Solid,color_a:[66,140,250,255],color_b:[140,80,240,255],angle:constant(0.0),radius:constant(0.15),ring_width:constant(0.15),gradient_shift:constant(0.0),checker_size:32,title:None}}}
impl Generator{
 pub fn validate(&self)->Result<()>{
  ensure!((1..=4096).contains(&self.width)&&(1..=4096).contains(&self.height),"Generated image dimensions must be 1..4096");
  if let Some(t)=&self.title{t.validate(self.width,self.height)?;}
  ensure!((1..=4096).contains(&self.checker_size),"Invalid checker size");
  ensure!([&self.angle,&self.radius,&self.ring_width,&self.gradient_shift].iter().all(|c|c.valid()),"Invalid generator curves");Ok(())
 }
 /// Rerasterize generated media at a larger delivery size, preserving its
 /// aspect ratio and source-space design. Honor existing raster/style limits.
 pub fn for_delivery_scale(&self,requested:f64)->Result<Self>{
  self.validate()?;ensure!(requested.is_finite()&&requested>0.0,"Invalid delivery scale");
  let mut scale=requested.max(1.0).min(4.0).min(4096.0/f64::from(self.width)).min(4096.0/f64::from(self.height));
  if self.fill==FillKind::Checkerboard{scale=scale.min(4096.0/f64::from(self.checker_size));}
  if let Some(t)=&self.title{
   for (value,limit) in [(t.font_px,512.0),(f64::from(t.padding),256.0),(f64::from(t.outline_px),96.0),(f64::from(t.shadow_x).abs(),64.0),(f64::from(t.shadow_y).abs(),64.0),(f64::from(t.shadow_blur),32.0),(f64::from(t.glow_blur),32.0),(t.reveal.offset_x.abs(),512.0),(t.reveal.offset_y.abs(),512.0)]{
    if value>0.0{scale=scale.min(limit/value);}
   }
  }
  if scale<=1.0{return Ok(self.clone())}
  let mut g=self.clone();let u=|v:u32|(f64::from(v)*scale).round() as u32;let i=|v:i32|(f64::from(v)*scale).round() as i32;
  g.width=u(g.width);g.height=u(g.height);
  g.checker_size=if g.fill==FillKind::Checkerboard{u(g.checker_size)}else{g.checker_size};
  if let Some(t)=&mut g.title{
   t.font_px*=scale;t.padding=u(t.padding).min((g.width.min(g.height)-1)/2);t.outline_px=u(t.outline_px);
   t.shadow_x=i(t.shadow_x);t.shadow_y=i(t.shadow_y);t.shadow_blur=u(t.shadow_blur);t.glow_blur=u(t.glow_blur);
   t.reveal.offset_x*=scale;t.reveal.offset_y*=scale;
  }
  g.validate()?;Ok(g)
 }
 pub fn animated(&self)->bool{if let Some(t)=&self.title{return t.reveal.mode!=crate::title::RevealMode::None;}[&self.angle,&self.radius,&self.ring_width,&self.gradient_shift].iter().any(|c|c.animated())}
 pub fn render(&self,tick:i64)->Result<RgbaImage>{
  self.validate()?;ensure!(tick>=0,"Invalid generator time");
  ensure!(self.title.is_none(),"Title rendering requires explicit font bytes");
  let w=f64::from(self.width);let h=f64::from(self.height);let half=w.min(h)*0.5;
  let finite=|v:f64,d:f64,lo:f64,hi:f64|if v.is_finite(){v.clamp(lo,hi)}else{d};
  let angle=finite(self.angle.sample(tick),0.0,-36000.0,36000.0).to_radians();let (sin,cos)=angle.sin_cos();
  let radius=finite(self.radius.sample(tick),0.15,0.0,0.5)*2.0*half;
  let ring=finite(self.ring_width.sample(tick),0.15,0.0,0.5)*2.0*half;
  let shift=finite(self.gradient_shift.sample(tick),0.0,-1.0,1.0);
  let extent=(cos.abs()*w+sin.abs()*h).max(1.0);
  let mut img=RgbaImage::new(self.width,self.height);
  let render_row=|(y,row):(usize,&mut [u8])|{
   let py=y as f64+0.5-h*0.5;
   for (x,out) in row.chunks_exact_mut(4).enumerate(){
    let px=x as f64+0.5-w*0.5;
    let coverage=match self.shape{
     Shape::Rectangle=>1.0,
     Shape::RoundedRectangle=>{let dx=px.abs()-w*0.5+radius;let dy=py.abs()-h*0.5+radius;let d=dx.max(0.0).hypot(dy.max(0.0))+dx.max(dy).min(0.0)-radius;(0.5-d).clamp(0.0,1.0)},
     Shape::Ellipse|Shape::Ring=>{
       let dist=(px/(w*0.5)).hypot(py/(h*0.5));let d=(dist-1.0)*half;let outer=(0.5-d).clamp(0.0,1.0);
       if self.shape==Shape::Ring{outer*(0.5+d+ring).clamp(0.0,1.0)}else{outer}
     }
    };
    let mix=match self.fill{
      FillKind::Solid=>0.0,
      FillKind::LinearGradient=>(0.5+(px*cos+py*sin)/extent+shift).clamp(0.0,1.0),
      FillKind::RadialGradient=>((px/(w*0.5)).hypot(py/(h*0.5))+shift).clamp(0.0,1.0),
      FillKind::Checkerboard=>if (x as u32/self.checker_size+y as u32/self.checker_size)%2==0{0.0}else{1.0},
    };
    let a=f64::from(self.color_a[3])*(1.0-mix);let b=f64::from(self.color_b[3])*mix;let alpha=a+b;
    if alpha>0.0&&coverage>0.0{for i in 0..3{out[i]=((f64::from(self.color_a[i])*a+f64::from(self.color_b[i])*b)/alpha).round() as u8;}out[3]=(alpha*coverage).round() as u8;}
   }
  };
  #[cfg(not(target_arch="wasm32"))]{use rayon::prelude::*;img.as_mut().par_chunks_mut(self.width as usize*4).enumerate().for_each(render_row);}
  #[cfg(target_arch="wasm32")]img.as_mut().chunks_mut(self.width as usize*4).enumerate().for_each(render_row);
  Ok(img)
 }
}
#[cfg(test)]mod tests{
 use super::*;use crate::animation::{Keyframe,Easing};
 #[test]fn shape_alpha_and_gradient(){
  let mut g=Generator{width:32,height:32,shape:Shape::Ellipse,color_a:[255,0,0,255],..Default::default()};let img=g.render(0).unwrap();assert_eq!(img.get_pixel(0,0).0,[0;4]);assert_eq!(img.get_pixel(16,16).0,[255,0,0,255]);
  g.shape=Shape::Ring;assert_eq!(g.render(0).unwrap().get_pixel(16,16)[3],0);
  g.shape=Shape::Rectangle;g.fill=FillKind::LinearGradient;g.color_b=[0,0,255,0];let img=g.render(0).unwrap();assert_eq!(img.get_pixel(16,16)[0],255);assert_eq!(img.get_pixel(16,16)[2],0);assert!(img.get_pixel(0,16)[3]>img.get_pixel(31,16)[3]);
  g.color_b=[0,0,255,255];g.angle=Curve{layers:vec![],default:0.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:180.0,easing:Easing::Linear}]};
  assert!(g.animated());let first=g.render(0).unwrap();let last=g.render(240000).unwrap();assert!(first.get_pixel(0,16)[0]>last.get_pixel(0,16)[0]);assert_eq!(first,g.render(0).unwrap());
 }
}

#[cfg(test)]
mod delivery_scale_tests{
 use super::*;
 #[test]fn scales_shapes_and_titles_without_mutating_original(){
  let g=Generator{width:320,height:180,fill:FillKind::Checkerboard,checker_size:10,..Default::default()};
  let v=g.for_delivery_scale(2.0).unwrap();assert_eq!((v.width,v.height,v.checker_size),(640,360,20));assert_eq!(g.width,320);
  let title=crate::title::Title{font_id:"a".repeat(64),font_px:40.0,outline_px:2,shadow_x:-3,shadow_y:4,..Default::default()};
  let g=Generator{width:320,height:180,title:Some(title),..Default::default()};
  let v=g.for_delivery_scale(2.0).unwrap();let t=v.title.unwrap();assert_eq!((v.width,v.height),(640,360));assert_eq!(t.font_px,80.0);assert_eq!(t.outline_px,4);assert_eq!(t.shadow_x,-6);assert_eq!(t.reveal.offset_y,48.0);
  assert!(g.for_delivery_scale(100.0).unwrap().validate().is_ok());
  assert_eq!(g.for_delivery_scale(0.5).unwrap().width,320);
 }
}
