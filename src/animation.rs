//! Deterministic, stateless animation sampling. No wall-clock dependency.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    Hold,
    CubicBezier { x1: f64, y1: f64, x2: f64, y2: f64 },
    Spring { damping: f64, frequency: f64 },
}
impl Easing {
    pub fn valid(self) -> bool {
        match self {
            Self::CubicBezier { x1,y1,x2,y2 } => (0.0..=1.0).contains(&x1) && (0.0..=1.0).contains(&x2) && y1.is_finite() && y2.is_finite(),
            Self::Spring { damping,frequency } => damping.is_finite() && damping >= 0.0 && frequency.is_finite() && frequency > 0.0,
            _ => true,
        }
    }
    pub fn sample(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 || t == 1.0 { return t; }
        match self {
            Self::Linear => t,
            Self::Hold => 0.0,
            Self::CubicBezier { x1,y1,x2,y2 } => {
                fn b(t:f64,a:f64,b:f64)->f64 { 3.0*(1.0-t).powi(2)*t*a + 3.0*(1.0-t)*t*t*b + t.powi(3) }
                let (mut lo,mut hi)=(0.0,1.0);
                for _ in 0..40 { let m=(lo+hi)/2.0; if b(m,x1,x2)<t {lo=m;} else {hi=m;} }
                b((lo+hi)/2.0,y1,y2)
            }
            Self::Spring { damping,frequency } => 1.0-(-damping*t).exp()*(frequency*t).cos(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keyframe { pub tick: i64, pub value: f64, #[serde(default)] pub easing: Easing }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Curve { pub default: f64, #[serde(default)] pub keys: Vec<Keyframe> }
impl Curve {
    pub fn constant(value:f64)->Self {Self{default:value,keys:vec![]}}
    pub fn valid(&self)->bool { self.default.is_finite() && self.keys.iter().all(|k| k.tick>=0 && k.value.is_finite() && k.easing.valid()) && self.keys.windows(2).all(|w|w[0].tick<w[1].tick) }
    pub fn sample(&self, tick:i64)->f64 {
        let i=self.keys.partition_point(|k| k.tick<=tick);
        match (i,self.keys.len()) {
            (_,0)=>self.default,
            (0,_)=>self.keys[0].value,
            (i,n) if i==n=>self.keys[n-1].value,
            (i,_)=>{let (a,b)=(&self.keys[i-1],&self.keys[i]); let t=(tick-a.tick) as f64/(b.tick-a.tick) as f64; a.value+(b.value-a.value)*a.easing.sample(t)}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn keyframe_boundaries_and_seek() {
        let c=Curve{default:0.0,keys:vec![Keyframe{tick:0,value:2.0,easing:Easing::Linear},Keyframe{tick:100,value:4.0,easing:Easing::Hold}]};
        assert!(c.valid()); assert_eq!(c.sample(50),3.0); assert_eq!(c.sample(100),4.0); assert_eq!(c.sample(-1),2.0); assert_eq!(c.sample(50),3.0);
    }
    #[test] fn css_curve() { let e=Easing::CubicBezier{x1:0.25,y1:0.1,x2:0.25,y2:1.0}; assert!((e.sample(0.5)-0.8024).abs()<0.001); }
}
