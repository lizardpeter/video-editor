//! Shared raster quality and mask parameters. The GPU implements the same integer math.
//! Coordinates inside a fitted rectangle are Q15; texture coordinates are Q8.
use serde::{Serialize,Deserialize};
use image::RgbaImage;
use crate::animation::Curve;
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
#[repr(u32)]
pub enum Sampling{Nearest=0,#[default]Bilinear=1,Bicubic=2}
impl Sampling{
    pub const ALL:[Self;3]=[Self::Nearest,Self::Bilinear,Self::Bicubic];
    pub fn label(self)->&'static str{match self{Self::Nearest=>"Nearest (pixel art)",Self::Bilinear=>"Bilinear (smooth)",Self::Bicubic=>"Bicubic (sharp)"}}
    pub fn from_code(code:u32)->anyhow::Result<Self>{Self::ALL.get(code as usize).copied().ok_or_else(||anyhow::anyhow!("Invalid sampling mode"))}
}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
#[repr(u32)]
pub enum MaskKind{#[default]Rectangle=0,Ellipse=1}
impl MaskKind{
    pub const ALL:[Self;2]=[Self::Rectangle,Self::Ellipse];
    pub fn label(self)->&'static str{match self{Self::Rectangle=>"Rectangle",Self::Ellipse=>"Ellipse"}}
}
fn zero()->Curve{Curve::constant(0.0)}
fn one()->Curve{Curve::constant(1.0)}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Mask{
    pub kind:MaskKind,pub invert:bool,
    pub left:Curve,pub top:Curve,pub right:Curve,pub bottom:Curve,pub feather:Curve,
}
impl Default for Mask{fn default()->Self{Self{kind:MaskKind::Rectangle,invert:false,left:zero(),top:zero(),right:one(),bottom:one(),feather:zero()}}}
impl Mask{
    pub fn valid(&self)->bool{[&self.left,&self.top,&self.right,&self.bottom,&self.feather].iter().all(|c|c.valid())}
    pub fn neutral(&self)->bool{self.kind==MaskKind::Rectangle&&!self.invert&&[(&self.left,0.0),(&self.top,0.0),(&self.right,1.0),(&self.bottom,1.0),(&self.feather,0.0)].iter().all(|(c,v)|c.default==*v&&!c.animated())}
    pub fn sample(&self,tick:i64)->[u32;8]{
        let q=|c:&Curve,default:f64|{let v=c.sample(tick);((if v.is_finite(){v}else{default}).clamp(0.0,1.0)*32768.0).round() as u32};
        [self.kind as u32,u32::from(self.invert),q(&self.left,0.0),q(&self.top,0.0),q(&self.right,1.0),q(&self.bottom,1.0),q(&self.feather,0.0),0]
    }
}
pub const FULL_MASK:[u32;8]=[0,0,0,0,32768,32768,0,0];
/// Uniform-compatible data, shared by frame planning and both compositors.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct Raster{
    pub sampling_code:u32,pub offset_x_q8:i32,pub offset_y_q8:i32,pub mask:[u32;8],
}
impl Default for Raster{fn default()->Self{Self{sampling_code:1,offset_x_q8:0,offset_y_q8:0,mask:FULL_MASK}}}
impl Raster{
    pub fn valid(self)->bool{self.sampling_code<=2&&self.offset_x_q8.unsigned_abs()<=128&&self.offset_y_q8.unsigned_abs()<=128&&self.mask[0]<=1&&self.mask[1]<=1&&self.mask[2..7].iter().all(|&v|v<=32768)&&self.mask[7]==0}
    pub fn uniform(self)->[u32;12]{let m=self.mask;[self.sampling_code,self.offset_x_q8 as u32,self.offset_y_q8 as u32,0,m[0],m[1],m[2],m[3],m[4],m[5],m[6],0]}
    /// Pixel-center coordinates in normalized Q15, clipped by a rectangular/elliptic mask.
    pub fn coverage(self,u:u32,v:u32,w:u32,h:u32)->u32{
        if self.mask==FULL_MASK{return 255}
        let x=(u/w) as i32;let y=(v/h) as i32;
        let [kind,invert,l,t,r,b,f,_]=self.mask;
        let (l,t,r,b,f)=(l as i32,t as i32,r as i32,b as i32,f as i32);
        let distance=if r<=l||b<=t{-32768}else if kind==0{(x-l).min(r-x).min(y-t).min(b-y)}else{
            // Elliptical radius squared in Q14, evaluated without floating point or overflow.
            let dx=2*x-l-r;let dy=2*y-t-b;
            if dx.abs()>r-l||dy.abs()>b-t{-32768}else{
                let nx=dx*16384/(r-l);let ny=dy*16384/(b-t);
                (16384-(nx*nx+ny*ny)/16384)*(r-l).min(b-t)/32768
            }
        };
        let a=if f==0{if distance>=0{255}else{0}}else{(distance.max(0)*255/f).clamp(0,255) as u32};
        if invert!=0{255-a}else{a}
    }
}
fn coord_q8(u:u32,source:u32,dest:u32)->i32{
    // Split before multiplication to keep intermediates within u32 in WGSL.
    let n=(u/32768)*source;
    let rem=(u%32768)*source;
    ((n/dest)*256+((n%dest)*32768+rem)/(dest*128)) as i32-128
}
// Catmull-Rom weights in Q8. Signed round-to-nearest, ties away from zero.
fn div_round(n:i32,d:i32)->i32{if n<0{-((-n+d/2)/d)}else{(n+d/2)/d}}
fn cubic_weights(t:i32)->[i32;4]{
    let t2=t*t;let t3=t2*t;
    let a=div_round(-65536*t+512*t2-t3,131072);
    let c=div_round(65536*t+1024*t2-3*t3,131072);
    let d=div_round(-256*t2+t3,131072);
    [a,256-a-c-d,c,d]
}
fn bicubic(image:&RgbaImage,x:u32,y:u32)->[u8;4]{
    let wx=cubic_weights((x%256) as i32);let wy=cubic_weights((y%256) as i32);
    let mut alpha=0i32;let mut rgb=[0i32;3];
    for j in 0..4{
        let py=(y as i32/256+j as i32-1).clamp(0,image.height() as i32-1) as u32;
        let mut row_a=0i32;let mut row_rgb=[0i32;3];
        for k in 0..4{
            let px=(x as i32/256+k as i32-1).clamp(0,image.width() as i32-1) as u32;
            let p=image.get_pixel(px,py);let a=i32::from(p[3])*wx[k];row_a+=a;
            for c in 0..3{row_rgb[c]+=i32::from(p[c])*a;}
        }
        alpha+=row_a*wy[j];
        for c in 0..3{rgb[c]+=div_round(row_rgb[c],256)*wy[j];}
    }
    let a=div_round(alpha,65536).clamp(0,255);
    if a==0{return [0;4]}
    let den=div_round(alpha,256).max(1);
    [div_round(rgb[0],den).clamp(0,255) as u8,div_round(rgb[1],den).clamp(0,255) as u8,div_round(rgb[2],den).clamp(0,255) as u8,a as u8]
}
pub fn sample(image:&RgbaImage,u:u32,v:u32,w:u32,h:u32,sampling:u32)->[u8;4]{
    let sw=image.width();let sh=image.height();
    if sampling==0{return image.get_pixel((u/32768)*sw/w,(v/32768)*sh/h).0}
    let x=coord_q8(u,sw,w).clamp(0,(sw as i32-1)*256) as u32;
    let y=coord_q8(v,sh,h).clamp(0,(sh as i32-1)*256) as u32;
    if sampling==2{return bicubic(image,x,y)}
    let (x0,y0)=(x/256,y/256);let (x1,y1)=((x0+1).min(sw-1),(y0+1).min(sh-1));
    let (fx,fy)=(x%256,y%256);
    if fx==0&&fy==0{return image.get_pixel(x0,y0).0}
    let points=[(x0,y0,(256-fx)*(256-fy)),(x1,y0,fx*(256-fy)),(x0,y1,(256-fx)*fy),(x1,y1,fx*fy)];
    let mut alpha=0u32;let mut rgb=[0u32;3];
    for (px,py,weight) in points{let p=image.get_pixel(px,py);let a=u32::from(p[3])*weight;alpha+=a;for i in 0..3{rgb[i]+=u32::from(p[i])*a;}}
    if alpha==0{return [0;4]}
    [( (rgb[0]+alpha/2)/alpha) as u8,((rgb[1]+alpha/2)/alpha) as u8,((rgb[2]+alpha/2)/alpha) as u8,((alpha+32768)/65536) as u8]
}
#[cfg(test)]mod tests{
    use super::*;use image::Rgba;
    #[test]fn premultiplied_filter_avoids_transparent_color_bleed(){
        let img=RgbaImage::from_fn(2,1,|x,_|if x==0{Rgba([255,0,0,255])}else{Rgba([0,255,0,0])});
        assert_eq!(sample(&img,49152,16384,3,1,1),[255,0,0,128]);
        assert_eq!(sample(&img,49152,16384,3,1,0),[255,0,0,255]);
    }
    #[test]fn bicubic_preserves_constants_and_transparent_edges(){
        let constant=RgbaImage::from_pixel(3,3,Rgba([17,199,88,128]));
        for y in 0..7{for x in 0..11{assert_eq!(sample(&constant,x*32768+16384,y*32768+16384,11,7,2),[17,199,88,128]);}}
        let edge=RgbaImage::from_fn(2,1,|x,_|if x==0{Rgba([255,0,0,255])}else{Rgba([0,255,0,0])});
        assert_eq!(sample(&edge,49152,16384,3,1,2),[255,0,0,128]);
        assert_eq!(sample(&edge,81920,16384,3,1,2),[0;4]);
    }
    #[test]fn mask_coverage(){
        let mut r=Raster::default();assert_eq!(r.coverage(16384,16384,1,1),255);
        r.mask=[0,0,0,0,16384,32768,8192,0];assert_eq!(r.coverage(8192,16384,1,1),255);assert_eq!(r.coverage(12288,16384,1,1),127);assert_eq!(r.coverage(24576,16384,1,1),0);
        r.mask=[1,0,0,0,32768,32768,0,0];assert_eq!(r.coverage(16384,16384,1,1),255);assert_eq!(r.coverage(1024,1024,1,1),0);
        r.mask[1]=1;assert_eq!(r.coverage(16384,16384,1,1),0);assert_eq!(r.coverage(1024,1024,1,1),255);
    }
}
