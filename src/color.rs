//! Shared clip color-grade parameters and quantized RGB affine matrix.
//! Evaluates in encoded SDR RGB, not scene-linear light. Alpha is unchanged.
use serde::{Serialize,Deserialize};
use crate::animation::Curve;
fn zero()->Curve{Curve::constant(0.0)}
fn one()->Curve{Curve::constant(1.0)}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Grade{
    pub exposure:Curve,
    pub brightness:Curve,
    pub contrast:Curve,
    pub saturation:Curve,
    pub warmth:Curve,
    pub tint:Curve,
}
impl Default for Grade{fn default()->Self{Self{exposure:zero(),brightness:zero(),contrast:one(),saturation:one(),warmth:zero(),tint:zero()}}}
impl Grade{
    pub fn valid(&self)->bool{[&self.exposure,&self.brightness,&self.contrast,&self.saturation,&self.warmth,&self.tint].iter().all(|c|c.valid())}
    pub fn neutral(&self)->bool{self.exposure.default==0.0&&self.exposure.keys.is_empty()&&self.brightness.default==0.0&&self.brightness.keys.is_empty()&&self.contrast.default==1.0&&self.contrast.keys.is_empty()&&self.saturation.default==1.0&&self.saturation.keys.is_empty()&&self.warmth.default==0.0&&self.warmth.keys.is_empty()&&self.tint.default==0.0&&self.tint.keys.is_empty()}
    pub fn matrix(&self,tick:i64)->Matrix{
        let finite=|v:f64,default:f64,min:f64,max:f64|if v.is_finite(){v.clamp(min,max)}else{default};
        let exposure=finite(self.exposure.sample(tick),0.0,-4.0,4.0).exp2();
        let brightness=finite(self.brightness.sample(tick),0.0,-1.0,1.0);
        let contrast=finite(self.contrast.sample(tick),1.0,0.0,3.0);
        let saturation=finite(self.saturation.sample(tick),1.0,0.0,3.0);
        let warmth=finite(self.warmth.sample(tick),0.0,-1.0,1.0);
        let tint=finite(self.tint.sample(tick),0.0,-1.0,1.0);
        // Rec.709 luma weights, then contrast about mid-gray, gain and color bias.
        let luma=[0.2126,0.7152,0.0722];let bias=[warmth*0.12+tint*0.06,-tint*0.12,-warmth*0.12+tint*0.06];
        let mut m=[0;12];
        for row in 0..3{
            for col in 0..3{
                let v=if row==col{saturation}else{0.0}+(1.0-saturation)*luma[col];
                m[row*4+col]=(v*contrast*exposure*1024.0).round().clamp(-131072.0,131072.0) as i32;
            }
            m[row*4+3]=((0.5*(1.0-contrast)+brightness+bias[row])*255.0*1024.0).round().clamp(-1048576.0,1048576.0) as i32;
        }
        Matrix(m)
    }
}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(transparent)]
pub struct Matrix(pub [i32;12]);
impl Default for Matrix{fn default()->Self{Self([1024,0,0,0,0,1024,0,0,0,0,1024,0])}}
impl Matrix{
    pub fn valid(self)->bool{self.0.iter().enumerate().all(|(i,&v)|v.unsigned_abs()<=if i%4==3{1048576}else{131072})}
    pub fn apply(self,rgb:[u8;3])->[u8;3]{
        if self==Self::default(){return rgb}
        let mut out=[0;3];for i in 0..3{let j=i*4;let q=self.0[j]*i32::from(rgb[0])+self.0[j+1]*i32::from(rgb[1])+self.0[j+2]*i32::from(rgb[2])+self.0[j+3];out[i]=((q+512)/1024).clamp(0,255) as u8;}out
    }
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn identity_and_desaturation(){
  let mut g=Grade::default();assert_eq!(g.matrix(0),Matrix::default());
  g.saturation=Curve::constant(0.0);let p=g.matrix(0).apply([255,0,0]);assert_eq!(p,[54,54,54]);
  g.saturation=one();g.exposure=Curve::constant(1.0);assert_eq!(g.matrix(0).apply([20,80,200]),[40,160,255]);
 }
}

/// Stable numeric IDs shared with the WGSL compositor. The project stores names.
#[repr(u32)]
#[derive(Debug,Default,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum BlendMode{#[default]Normal=0,Multiply=1,Screen=2,Overlay=3,Add=4,Difference=5,Darken=6,Lighten=7}
impl BlendMode{
    pub const ALL:[Self;8]=[Self::Normal,Self::Multiply,Self::Screen,Self::Overlay,Self::Add,Self::Difference,Self::Darken,Self::Lighten];
    pub fn from_code(code:u32)->anyhow::Result<Self>{Self::ALL.get(code as usize).copied().ok_or_else(||anyhow::anyhow!("Unknown blend mode"))}
    pub fn label(self)->&'static str{match self{Self::Normal=>"Normal",Self::Multiply=>"Multiply",Self::Screen=>"Screen",Self::Overlay=>"Overlay",Self::Add=>"Add",Self::Difference=>"Difference",Self::Darken=>"Darken",Self::Lighten=>"Lighten"}}
    /// Composite into an opaque SDR backdrop, after grading and before opacity.
    pub fn channel(self,s:u32,d:u32)->u32{match self{
        Self::Normal=>s,Self::Multiply=>(s*d+127)/255,Self::Screen=>255-((255-s)*(255-d)+127)/255,
        Self::Overlay=>if d<128{(2*s*d+127)/255}else{255-(2*(255-s)*(255-d)+127)/255},
        Self::Add=>(s+d).min(255),Self::Difference=>s.abs_diff(d),Self::Darken=>s.min(d),Self::Lighten=>s.max(d)
    }}
}
#[cfg(test)]mod blend_tests{
 use super::*;
 #[test]fn blend_channels(){let s=128;let d=64;assert_eq!(BlendMode::Multiply.channel(s,d),32);assert_eq!(BlendMode::Screen.channel(s,d),160);assert_eq!(BlendMode::Overlay.channel(s,d),64);assert_eq!(BlendMode::Difference.channel(s,d),64);assert_eq!(BlendMode::Add.channel(220,64),255);assert!(BlendMode::from_code(8).is_err());}
}
