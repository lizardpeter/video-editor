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
    pub fn neutral(&self)->bool{self.exposure.default==0.0&&!self.exposure.animated()&&self.brightness.default==0.0&&!self.brightness.animated()&&self.contrast.default==1.0&&!self.contrast.animated()&&self.saturation.default==1.0&&!self.saturation.animated()&&self.warmth.default==0.0&&!self.warmth.animated()&&self.tint.default==0.0&&!self.tint.animated()}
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
pub enum BlendMode{#[default]Normal=0,Multiply=1,Screen=2,Overlay=3,Add=4,Difference=5,Darken=6,Lighten=7,LinearAdd=8}
impl BlendMode{
    pub const ALL:[Self;9]=[Self::Normal,Self::Multiply,Self::Screen,Self::Overlay,Self::Add,Self::Difference,Self::Darken,Self::Lighten,Self::LinearAdd];
    pub fn from_code(code:u32)->anyhow::Result<Self>{Self::ALL.get(code as usize).copied().ok_or_else(||anyhow::anyhow!("Unknown blend mode"))}
    pub fn label(self)->&'static str{match self{Self::Normal=>"Normal",Self::Multiply=>"Multiply",Self::Screen=>"Screen",Self::Overlay=>"Overlay",Self::Add=>"Add",Self::Difference=>"Difference",Self::Darken=>"Darken",Self::Lighten=>"Lighten",Self::LinearAdd=>"Linear light add"}}
    /// Composite a graded source into an opaque SDR backdrop with coverage.
    pub fn composite(self,s:u32,d:u32,a:u32)->u32{if self==Self::LinearAdd{linear_add(s,d,a)}else{(self.channel(s,d)*a+d*(255-a)+127)/255}}
    /// Composite into an opaque SDR backdrop, after grading and before opacity.
    pub fn channel(self,s:u32,d:u32)->u32{match self{
        Self::Normal=>s,Self::Multiply=>(s*d+127)/255,Self::Screen=>255-((255-s)*(255-d)+127)/255,
        Self::Overlay=>if d<128{(2*s*d+127)/255}else{255-(2*(255-s)*(255-d)+127)/255},
        Self::Add=>(s+d).min(255),Self::Difference=>s.abs_diff(d),Self::Darken=>s.min(d),Self::Lighten=>s.max(d),Self::LinearAdd=>linear_add(s,d,255)
    }}
}
// IEC sRGB transfer sampled in Q16. Identical table in composite.wgsl.
const SRGB_LINEAR:[u32;256]=[
    0,20,40,60,80,99,119,139,159,179,199,219,241,264,288,313,
    340,367,396,427,458,491,526,562,599,637,677,718,761,805,851,898,
    947,997,1048,1101,1156,1212,1270,1330,1391,1453,1517,1583,1651,1720,1790,1863,
    1937,2013,2090,2170,2250,2333,2418,2504,2592,2681,2773,2866,2961,3058,3157,3258,
    3360,3464,3570,3678,3788,3900,4014,4129,4247,4366,4488,4611,4736,4864,4993,5124,
    5257,5392,5530,5669,5810,5953,6099,6246,6395,6547,6700,6856,7014,7174,7335,7500,
    7666,7834,8004,8177,8352,8528,8708,8889,9072,9258,9445,9635,9828,10022,10219,10417,
    10619,10822,11028,11235,11446,11658,11873,12090,12309,12530,12754,12980,13209,13440,13673,13909,
    14146,14387,14629,14874,15122,15371,15623,15878,16135,16394,16656,16920,17187,17456,17727,18001,
    18277,18556,18837,19121,19407,19696,19987,20281,20577,20876,21177,21481,21787,22096,22407,22721,
    23038,23357,23678,24002,24329,24658,24990,25325,25662,26001,26344,26688,27036,27386,27739,28094,
    28452,28813,29176,29542,29911,30282,30656,31033,31412,31794,32179,32567,32957,33350,33745,34143,
    34544,34948,35355,35764,36176,36591,37008,37429,37852,38278,38706,39138,39572,40009,40449,40891,
    41337,41785,42236,42690,43147,43606,44069,44534,45002,45473,45947,46423,46903,47385,47871,48359,
    48850,49344,49841,50341,50844,51349,51858,52369,52884,53401,53921,54445,54971,55500,56032,56567,
    57105,57646,58190,58737,59287,59840,60396,60955,61517,62082,62650,63221,63795,64372,64952,65535
];
fn linear_add(s:u32,d:u32,a:u32)->u32{
    let value=(SRGB_LINEAR[d as usize]+(SRGB_LINEAR[s as usize]*a+127)/255).min(65535);
    let i=SRGB_LINEAR.partition_point(|&v|v<value);
    if i==0{return 0}if i>=256{return 255}
    if value-SRGB_LINEAR[i-1]<=SRGB_LINEAR[i]-value{(i-1) as u32}else{i as u32}
}
#[cfg(test)]mod blend_tests{
 use super::*;
 #[test]fn blend_channels(){let s=128;let d=64;assert_eq!(BlendMode::Multiply.channel(s,d),32);assert_eq!(BlendMode::Screen.channel(s,d),160);assert_eq!(BlendMode::Overlay.channel(s,d),64);assert_eq!(BlendMode::Difference.channel(s,d),64);assert_eq!(BlendMode::Add.channel(220,64),255);assert!(BlendMode::from_code(9).is_err());assert_eq!(BlendMode::LinearAdd.composite(255,0,128),188);assert_eq!(BlendMode::LinearAdd.composite(255,128,0),128);assert_eq!(BlendMode::LinearAdd.composite(255,255,255),255);assert_eq!(BlendMode::LinearAdd.composite(128,128,255),176);}
}
