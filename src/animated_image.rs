//! Bounded portable animated-image decoder. Decode one loop and retain
//! composited RGBA frames with an exact tick index; independent of wall clock.
use anyhow::{ensure,Context,Result};
use image::{AnimationDecoder,ImageDecoder,RgbaImage};
use std::io::Cursor;
pub const LIMIT:usize=128*1024*1024;
pub const MAX_FRAMES:usize=10000;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Kind{Gif,Webp,Jxl}
pub fn detect(bytes:&[u8])->Option<Kind>{
 if bytes.starts_with(b"GIF87a")||bytes.starts_with(b"GIF89a"){Some(Kind::Gif)}
 else if bytes.get(..4)==Some(b"RIFF")&&bytes.get(8..12)==Some(b"WEBP")&&bytes.get(12..16)==Some(b"VP8X")&&bytes.get(20).is_some_and(|v|v&2!=0){Some(Kind::Webp)}
 else if bytes.starts_with(&[0xff,0x0a])||bytes.starts_with(b"\x00\x00\x00\x0cJXL \x0d\x0a\x87\x0a"){Some(Kind::Jxl)}
 else{None}
}
pub struct Animation{frames:Vec<RgbaImage>,ends:Vec<i64>}
impl Animation{
 pub fn decode(bytes:&[u8])->Result<Self>{
  ensure!(bytes.len()<=LIMIT,"Animated image input exceeds 128 MiB");
  let kind=detect(bytes).context("Not a portable GIF/WebP/JPEG XL image")?;
  let limits=||{let mut l=image::Limits::default();l.max_image_width=Some(16384);l.max_image_height=Some(16384);l.max_alloc=Some(LIMIT as u64);l};
  if kind==Kind::Jxl{
   let mut d=jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes))?;
   d.set_limits(limits())?;let (w,h)=d.dimensions();
   ensure!(w>0&&h>0&&w<=16384&&h<=16384&&u64::from(w)*u64::from(h)*16<=LIMIT as u64,"JPEG XL exceeds decoded image limit");
   let frame=image::DynamicImage::from_decoder(d)?.to_rgba8();
   return Ok(Self{frames:vec![frame],ends:vec![5*crate::TICKS_PER_SECOND]})
  }
  let (dimensions,frames)=match kind{
   Kind::Gif=>{let mut d=image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;d.set_limits(limits())?;(d.dimensions(),d.into_frames())},
   Kind::Jxl=>unreachable!(),
   Kind::Webp=>{let mut d=image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))?;d.set_limits(limits())?;ensure!(d.has_animation(),"WebP is not animated");(d.dimensions(),d.into_frames())}
  };
  let size=u64::from(dimensions.0)*u64::from(dimensions.1)*4;
  ensure!(size>0&&size<=LIMIT as u64,"Animated image frame exceeds limit");
  let mut out=Self{frames:vec![],ends:vec![]};
  let mut end=0i64;
  for f in frames{
   ensure!(out.frames.len()<MAX_FRAMES&&size*(out.frames.len() as u64+1)<=LIMIT as u64,"Decoded animated image exceeds 128 MiB or frame limit");
   let f=f?;let (num,den)=f.delay().numer_denom_ms();
   ensure!(den>0,"Invalid image delay");
   let tick=if num==0{24000}else{((u64::from(num)*240+u64::from(den)/2)/u64::from(den)).max(1) as i64};
   end=end.checked_add(tick).context("Animated image duration overflow")?;
   let frame=f.into_buffer();ensure!(frame.dimensions()==dimensions,"Mismatched animated image frame dimensions");
   out.frames.push(frame);out.ends.push(end);
  }
  ensure!(!out.frames.is_empty(),"Empty animated image");
  Ok(out)
 }
 pub fn frame_count(&self)->usize{self.frames.len()}
 pub fn duration(&self)->i64{*self.ends.last().unwrap()}
 pub fn dimensions(&self)->(u32,u32){self.frames[0].dimensions()}
 pub fn frame(&self,tick:i64)->&RgbaImage{&self.frames[self.ends.partition_point(|&end|end<=tick).min(self.frames.len()-1)]}
}
#[cfg(not(target_arch="wasm32"))]
pub fn open(path:&std::path::Path)->Result<Option<Animation>>{
 use std::io::Read;
 let mut f=std::fs::File::open(path)?;
 let mut header=[0;32];let n=f.read(&mut header)?;
 if detect(&header[..n]).is_none(){return Ok(None)}
 ensure!(f.metadata()?.len()<=LIMIT as u64,"Animated image input exceeds 128 MiB");
 let mut bytes=header[..n].to_vec();f.take((LIMIT+1-n) as u64).read_to_end(&mut bytes)?;
 Ok(Some(Animation::decode(&bytes)?))
}
