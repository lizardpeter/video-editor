//! Lossless animated WebP writer using the portable image crate's VP8L encoder.
//! Each frame covers the full canvas and replaces the previous frame.
use anyhow::{ensure,Context,Result};
use image::{ImageEncoder,ExtendedColorType,RgbaImage};
pub const MAX_BYTES:usize=128*1024*1024;
fn chunk(out:&mut Vec<u8>,tag:&[u8;4],data:&[u8])->Result<()>{
 let size=u32::try_from(data.len())?;
 ensure!(out.len().checked_add(8+data.len()+(data.len()&1)).is_some_and(|n|n<=MAX_BYTES),"WebP output exceeds 128 MiB");
 out.extend_from_slice(tag);out.extend_from_slice(&size.to_le_bytes());out.extend_from_slice(data);
 if size&1!=0{out.push(0)}Ok(())
}
fn u24(out:&mut Vec<u8>,value:u32){out.extend_from_slice(&value.to_le_bytes()[..3]);}
pub struct Writer{bytes:Vec<u8>,width:u32,height:u32,frames:u32,alpha:bool}
impl Writer{
 pub fn new(width:u32,height:u32)->Result<Self>{
  ensure!(width>0&&height>0&&width<=16384&&height<=16384&&u64::from(width)*u64::from(height)<=16*1024*1024,"Invalid WebP canvas");
  let mut bytes=b"RIFF\0\0\0\0WEBP".to_vec();
  let mut vp8x=vec![0x12,0,0,0];u24(&mut vp8x,width-1);u24(&mut vp8x,height-1);
  chunk(&mut bytes,b"VP8X",&vp8x)?;
  chunk(&mut bytes,b"ANIM",&[0;6])?; // transparent background, infinite loop
  Ok(Self{bytes,width,height,frames:0,alpha:false})
 }
 pub fn add(&mut self,rgba:&[u8],duration_ms:u32)->Result<()>{
  ensure!(self.frames<10000&&duration_ms>0&&duration_ms<=0xffffff,"Invalid WebP frame count/duration");
  ensure!(rgba.len()==self.width as usize*self.height as usize*4,"Invalid WebP frame size");
  let mut still=vec![];
  image::codecs::webp::WebPEncoder::new_lossless(&mut still).write_image(rgba,self.width,self.height,ExtendedColorType::Rgba8)?;
  ensure!(still.len()>=20&&still.starts_with(b"RIFF")&&&still[8..12]==b"WEBP","Invalid VP8L encoder output");
  let mut at=12;let mut encoded=None;
  while at+8<=still.len(){
   let len=u32::from_le_bytes(still[at+4..at+8].try_into()?) as usize;
   let end=at.checked_add(8+len+(len&1)).context("Invalid VP8L chunk")?;
   ensure!(end<=still.len(),"Truncated VP8L chunk");
   if &still[at..at+4]==b"VP8L"{encoded=Some(&still[at..end]);break}at=end;
  }
  let mut frame=vec![0;6];u24(&mut frame,self.width-1);u24(&mut frame,self.height-1);u24(&mut frame,duration_ms);
  frame.push(2); // no blending; replace full canvas
  frame.extend_from_slice(encoded.context("Missing VP8L payload")?);
  chunk(&mut self.bytes,b"ANMF",&frame)?;
  self.alpha|=rgba.chunks_exact(4).any(|p|p[3]!=255);self.frames+=1;Ok(())
 }
 pub fn finish(mut self)->Result<Vec<u8>>{
  ensure!(self.frames>0,"Empty WebP animation");
  if !self.alpha{self.bytes[20]&=!16}
  let size=u32::try_from(self.bytes.len()-8)?;self.bytes[4..8].copy_from_slice(&size.to_le_bytes());Ok(self.bytes)
 }
}
/// Difference between rounded cumulative millisecond boundaries. No frame-by-frame rounding drift.
pub fn frame_ms(frame:u64,num:u32,den:u32)->Result<u32>{
 ensure!(num>0&&den>0&&u64::from(num)<=240*u64::from(den),"Invalid frame rate");
 let boundary=|i:u64|(u128::from(i)*1000*u128::from(den)+u128::from(num)/2)/u128::from(num);
 Ok(u32::try_from(boundary(frame.checked_add(1).context("Frame overflow")?)-boundary(frame))?)
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn lossless_rgba_animation_roundtrip(){
  let a=RgbaImage::from_fn(4,4,|x,_|image::Rgba(if x<2{[255,0,0,128]}else{[0,0,0,0]}));
  let b=RgbaImage::from_fn(4,4,|x,_|image::Rgba(if x<2{[0,0,255,255]}else{[0,0,0,0]}));
  let mut w=Writer::new(4,4).unwrap();w.add(a.as_raw(),100).unwrap();w.add(b.as_raw(),200).unwrap();
  let decoded=crate::animated_image::Animation::decode(&w.finish().unwrap()).unwrap();
  assert_eq!(decoded.duration(),72000);assert_eq!(decoded.frame(0),&a);assert_eq!(decoded.frame(24000),&b);assert_eq!(decoded.frame(0),&a);
  assert_eq!((0..30).map(|i|frame_ms(i,30,1).unwrap()).sum::<u32>(),1000);
  assert_eq!((0..30).map(|i|frame_ms(i,30000,1001).unwrap()).sum::<u32>(),1001);
 }
}
