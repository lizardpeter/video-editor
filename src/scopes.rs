//! Shared SDR display-referred diagnostic scopes. Pixel sampling is bounded independently of canvas size.
use anyhow::{ensure,Result};
use image::{Rgba,RgbaImage};
use serde::{Serialize,Deserialize};
#[derive(Debug,Clone,Copy,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Scope{#[default]Waveform,Histogram,Parade,Vectorscope}
impl Scope{
 pub const ALL:[Self;4]=[Self::Waveform,Self::Histogram,Self::Parade,Self::Vectorscope];
 pub fn label(self)->&'static str{match self{Self::Waveform=>"Luma waveform",Self::Histogram=>"RGB histogram",Self::Parade=>"RGB parade",Self::Vectorscope=>"Vectorscope"}}
}
const H:usize=128;const W:usize=256;const B:usize=128;
fn pixel(img:&mut RgbaImage,x:usize,y:usize,rgb:[u8;3]){
 let p=img.get_pixel_mut(x as u32,y as u32);for c in 0..3{p[c]=p[c].saturating_add(rgb[c]);}
}
fn density(count:u32,max:u32)->u8{if count==0||max==0{0}else{(35.0+220.0*(count as f64/max as f64).sqrt()).round().clamp(0.0,255.0) as u8}}
pub fn render(mode:Scope,width:u32,height:u32,rgba:&[u8])->Result<RgbaImage>{
 ensure!(width>0&&height>0&&width<=16384&&height<=16384,"Invalid scope dimensions");
 ensure!(rgba.len() as u64==u64::from(width)*u64::from(height)*4,"Invalid scope pixel buffer");
 let sx=width.min(320) as usize;let sy=height.min(180) as usize;
 let mut hist=[[0u32;256];3];let mut wave=vec![0u32;W*H];let mut parade=vec![0u32;B*H*3];let mut vector=vec![0u32;W*W];
 for y in 0..sy{let iy=(2*y+1)*height as usize/(2*sy);
  for x in 0..sx{let ix=(2*x+1)*width as usize/(2*sx);let at=(iy*width as usize+ix)*4;let p=&rgba[at..at+4];
   let luma=(54*usize::from(p[0])+183*usize::from(p[1])+19*usize::from(p[2])+128)/256;
   match mode{
    Scope::Histogram=>for c in 0..3{hist[c][p[c] as usize]+=1;},
    Scope::Waveform=>{let col=x*W/sx;let row=(255-luma)*(H-1)/255;wave[row*W+col]+=1;},
    Scope::Parade=>for c in 0..3{let col=x*B/sx+c*B;let row=(255-p[c] as usize)*(H-1)/255;parade[row*B*3+col]+=1;},
    Scope::Vectorscope=>{
     let cb=(f64::from(p[2])-luma as f64)/1.8556;let cr=(f64::from(p[0])-luma as f64)/1.5748;
     let u=(127.5+cb).round().clamp(0.0,255.0) as usize;let v=(127.5-cr).round().clamp(0.0,255.0) as usize;vector[v*W+u]+=1;
    }
   }
  }
 }
 let (w,h)=match mode{Scope::Parade=>(B*3,H),Scope::Vectorscope=>(W,W),_=>(W,H)};
 let mut img=RgbaImage::from_pixel(w as u32,h as u32,Rgba([15,16,18,255]));
 if mode==Scope::Vectorscope{
   for y in 0..h{for x in 0..w{let dx=x as f64-127.5;let dy=y as f64-127.5;let dist=dx.hypot(dy);if dx.abs()<0.6||dy.abs()<0.6||(dist-112.0).abs()<0.6||(dist-56.0).abs()<0.6{pixel(&mut img,x,y,[26,29,29]);}}}
 }else{
   for v in [0usize,32,64,96,127]{for x in 0..w{pixel(&mut img,x,v,[25,26,27]);}}
   if mode==Scope::Parade{for y in 0..h{for x in [B,2*B]{pixel(&mut img,x,y,[38,38,38]);}}}
 }
 match mode{
  Scope::Histogram=>{
    let max=hist.iter().flatten().copied().max().unwrap_or(0).max(1);
    for c in 0..3{for x in 0..W{let n=hist[c][x];if n==0{continue}let height=((n as f64/max as f64).sqrt()*(H-1) as f64).ceil() as usize;let mut rgb=[0;3];rgb[c]=150;for y in H-1-height..H{pixel(&mut img,x,y,rgb);}}}
  },
  Scope::Waveform=>{let max=wave.iter().copied().max().unwrap_or(0);for (i,&n) in wave.iter().enumerate(){let d=density(n,max);if d>0{pixel(&mut img,i%W,i/W,[d/3,d,d/2]);}}},
  Scope::Parade=>{let max=parade.iter().copied().max().unwrap_or(0);for (i,&n) in parade.iter().enumerate(){let d=density(n,max);if d>0{let mut rgb=[d/10;3];rgb[i%(B*3)/B]=d;pixel(&mut img,i%(B*3),i/(B*3),rgb);}}},
  Scope::Vectorscope=>{let max=vector.iter().copied().max().unwrap_or(0);for (i,&n) in vector.iter().enumerate(){let d=density(n,max);if d>0{pixel(&mut img,i%W,i/W,[d/3,d,d/2]);}}}
 }
 Ok(img)
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn black_white_and_primary_scopes(){
  let black=render(Scope::Waveform,1,1,&[0,0,0,255]).unwrap();assert_eq!(black.dimensions(),(256,128));assert!(black.get_pixel(0,127)[1]>200);assert!(black.get_pixel(0,0)[1]<100);
  let white=render(Scope::Waveform,1,1,&[255,255,255,255]).unwrap();assert!(white.get_pixel(0,0)[1]>200);
  let red=render(Scope::Parade,1,1,&[255,0,0,255]).unwrap();assert_eq!(red.dimensions(),(384,128));assert!(red.get_pixel(0,0)[0]>200);assert!(red.get_pixel(128,127)[1]>200);assert!(red.get_pixel(256,127)[2]>200);
  let gray=render(Scope::Vectorscope,1,1,&[128,128,128,255]).unwrap();assert!(gray.get_pixel(128,128)[1]>200);
  assert!(render(Scope::Histogram,2,2,&[0;4]).is_err());
 }
}
