//! Bounded portable animated-image decoder. Decode one loop and retain
//! composited RGBA frames with an exact tick index; independent of wall clock.
use anyhow::{ensure,Context,Result};
use image::{AnimationDecoder,ImageDecoder,RgbaImage};
use std::io::Cursor;
pub const LIMIT:usize=128*1024*1024;
pub const MAX_FRAMES:usize=10000;
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Kind{Gif,Webp,Jxl,Png}
pub fn detect(bytes:&[u8])->Option<Kind>{
 if bytes.starts_with(b"\x89PNG\r\n\x1a\n"){Some(Kind::Png)}
 else if bytes.starts_with(b"GIF87a")||bytes.starts_with(b"GIF89a"){Some(Kind::Gif)}
 else if bytes.get(..4)==Some(b"RIFF")&&bytes.get(8..12)==Some(b"WEBP")&&bytes.get(12..16)==Some(b"VP8X")&&bytes.get(20).is_some_and(|v|v&2!=0){Some(Kind::Webp)}
 else if bytes.starts_with(&[0xff,0x0a])||bytes.starts_with(b"\x00\x00\x00\x0cJXL \x0d\x0a\x87\x0a"){Some(Kind::Jxl)}
 else{None}
}
pub struct Animation{frames:Vec<RgbaImage>,ends:Vec<i64>}
impl Animation{
 pub fn decode(bytes:&[u8])->Result<Self>{
  ensure!(bytes.len()<=LIMIT,"Animated image input exceeds 128 MiB");
  let kind=detect(bytes).context("Not a portable PNG/GIF/WebP/JPEG XL image")?;
  let limits=||{let mut l=image::Limits::default();l.max_image_width=Some(16384);l.max_image_height=Some(16384);l.max_alloc=Some(LIMIT as u64);l};
  // The minimal FFmpeg SDK can lack zlib. Preserve straight PNG alpha in Rust.
  if kind==Kind::Png{
   let d=image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes),limits())?;
   let (w,h)=d.dimensions();
   ensure!(w>0&&h>0&&u64::from(w)*u64::from(h)*4<=LIMIT as u64,"PNG exceeds decoded image limit");
   if d.is_apng()? {anyhow::bail!("Animated PNG requires conversion to WebP")}
   let frame=image::DynamicImage::from_decoder(d)?.to_rgba8();
   return Ok(Self{frames:vec![frame],ends:vec![5*crate::TICKS_PER_SECOND]})
  }
  if kind==Kind::Jxl{
   let mut d=jxl_oxide::integration::JxlDecoder::new(Cursor::new(bytes))?;
   d.set_limits(limits())?;let (w,h)=d.dimensions();
   ensure!(w>0&&h>0&&w<=16384&&h<=16384&&u64::from(w)*u64::from(h)*16<=LIMIT as u64,"JPEG XL exceeds decoded image limit");
   let frame=image::DynamicImage::from_decoder(d)?.to_rgba8();
   return Ok(Self{frames:vec![frame],ends:vec![5*crate::TICKS_PER_SECOND]})
  }
  // Animated WebP may have opaque cropped frames but transparent canvas
  // regions. Request RGBA output even if VP8X omits the alpha feature bit.
  // Only adjust the decoder's in-memory view; never modify source bytes.
  let normalized=if kind==Kind::Webp&&bytes[20]&16==0{let mut copy=bytes.to_vec();copy[20]|=16;Some(copy)}else{None};
  let bytes=normalized.as_deref().unwrap_or(bytes);
  let (dimensions,frames)=match kind{
   Kind::Gif=>{let mut d=image::codecs::gif::GifDecoder::new(Cursor::new(bytes))?;d.set_limits(limits())?;(d.dimensions(),d.into_frames())},
   Kind::Jxl|Kind::Png=>unreachable!(),
   Kind::Webp=>{let mut d=image::codecs::webp::WebPDecoder::new(Cursor::new(bytes))?;d.set_limits(limits())?;ensure!(d.has_animation(),"WebP is not animated");d.set_background_color(image::Rgba([0,0,0,0]))?;(d.dimensions(),d.into_frames())}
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
 pub fn memory_bytes(&self)->usize{self.frames.iter().map(|f|f.as_raw().len()).sum()}
 pub fn duration(&self)->i64{*self.ends.last().unwrap()}
 pub fn dimensions(&self)->(u32,u32){self.frames[0].dimensions()}
 pub fn frame(&self,tick:i64)->&RgbaImage{&self.frames[self.ends.partition_point(|&end|end<=tick).min(self.frames.len()-1)]}
}
#[cfg(not(target_arch="wasm32"))]
pub fn open(path:&std::path::Path)->Result<Option<Animation>>{
 use std::io::Read;
 let mut f=std::fs::File::open(path)?;
 let mut header=[0;32];let mut n=0;while n<header.len(){let read=f.read(&mut header[n..])?;if read==0{break}n+=read;}
 if detect(&header[..n]).is_none(){return Ok(None)}
 ensure!(f.metadata()?.len()<=LIMIT as u64,"Animated image input exceeds 128 MiB");
 let mut bytes=header[..n].to_vec();f.take((LIMIT+1-n) as u64).read_to_end(&mut bytes)?;
 Ok(Some(Animation::decode(&bytes)?))
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn png_preserves_straight_alpha(){
  let mut data=Cursor::new(Vec::new());
  let img=RgbaImage::from_pixel(8,4,image::Rgba([17,89,213,101]));
  img.write_to(&mut data,image::ImageFormat::Png).unwrap();
  let a=Animation::decode(data.get_ref()).unwrap();
  assert_eq!(a.frame(0),&img);
 }
 #[test]fn jpeg_xl_signature_and_alpha(){
  // Generated 4x4 lossless RGBA fixture. First pixel red at half opacity,
  // second pixel opaque blue, remaining pixels transparent.
  let bytes=[255,10,24,16,176,18,8,16,16,0,120,0,75,24,139,21,194,17,226,109,168,184,11,200,0,64,252,221,54,161,30,73,86,110,30,159,5,135,42,29,13,0];
  assert_eq!(detect(&bytes),Some(Kind::Jxl));
  let a=Animation::decode(&bytes).unwrap();
  assert_eq!(a.dimensions(),(4,4));assert_eq!(a.frame_count(),1);
  assert_eq!(a.duration(),1200000);
  let px=a.frame(0);assert_eq!(px.get_pixel(0,0).0,[255,0,0,128]);assert_eq!(px.get_pixel(1,0).0,[0,0,255,255]);assert_eq!(px.get_pixel(2,0).0[3],0);
 }
}
