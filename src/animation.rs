//! Deterministic, stateless animation sampling. No wall-clock dependency.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    Hold,
    Ease,
    EaseIn,
    EaseOut,
    EaseInOut,
    Steps { count:u32, #[serde(default)] jump_start:bool },
    CubicBezier { x1: f64, y1: f64, x2: f64, y2: f64 },
    Spring { damping: f64, frequency: f64 },
    Smoothstep,
    Smootherstep,
    SineInOut,
    SpringSettle { damping:f64, frequency:f64 },
    PowerIn { exponent:f64 },
    PowerOut { exponent:f64 },
    PowerInOut { exponent:f64 },
    CircularIn,
    CircularOut,
    CircularInOut,
    BackIn { overshoot:f64 },
    BackOut { overshoot:f64 },
    BounceOut,
    BounceIn,
    BounceInOut,
    /// After Effects-style influence (fraction of segment) and normalized endpoint velocity.
    TemporalBezier { outgoing_influence:f64, incoming_influence:f64, outgoing_velocity:f64, incoming_velocity:f64 },
    /// Unit-mass damped oscillator from rest, with an exact smooth endpoint.
    DampedSpring { damping_ratio:f64, cycles:f64 },
}
impl Easing {
    pub fn valid(self) -> bool {
        match self {
            Self::CubicBezier { x1,y1,x2,y2 } => (0.0..=1.0).contains(&x1) && (0.0..=1.0).contains(&x2) && y1.is_finite() && y2.is_finite(),
            Self::Steps {count,..} => count>0 && count<=1000000,
            Self::Spring { damping,frequency } => damping.is_finite() && damping >= 0.0 && frequency.is_finite() && frequency > 0.0,
            Self::SpringSettle {damping,frequency} => (0.0..=60.0).contains(&damping)&&(0.01..=60.0).contains(&frequency),
            Self::PowerIn{exponent}|Self::PowerOut{exponent}|Self::PowerInOut{exponent}=>(1.0..=12.0).contains(&exponent),
            Self::BackIn{overshoot}|Self::BackOut{overshoot}=>(0.0..=6.0).contains(&overshoot),
            Self::TemporalBezier{outgoing_influence,incoming_influence,outgoing_velocity,incoming_velocity}=> (0.001..=1.0).contains(&outgoing_influence)&&(0.001..=1.0).contains(&incoming_influence)&&(-16.0..=16.0).contains(&outgoing_velocity)&&(-16.0..=16.0).contains(&incoming_velocity),
            Self::DampedSpring{damping_ratio,cycles}=>(0.05..=2.0).contains(&damping_ratio)&&(0.25..=8.0).contains(&cycles),
            _ => true,
        }
    }
    /// Interval-average signed speed in units of total displacement per normalized time.
    /// This is a finite-bin speed graph, including discontinuities such as Hold/Steps.
    pub fn speed_samples(self,count:usize)->Vec<f64>{
        if count==0||!self.valid(){return vec![]}
        let n=count as f64;
        (0..count).map(|i|{let t=i as f64/n;let next=(i+1) as f64/n;(self.sample(next)-self.sample(t))*n}).collect()
    }
    pub fn sample(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        if t == 1.0 { return 1.0; }
        if let Self::Steps{count,jump_start}=self {
            if count==0{return t;}
            return ((t*count as f64).floor()+if jump_start{1.0}else{0.0}).min(count as f64)/count as f64;
        }
        if t==0.0{return 0.0;}
        match self {
            Self::Linear => t,
            Self::Hold => 0.0,
            Self::Ease => Self::CubicBezier{x1:0.25,y1:0.1,x2:0.25,y2:1.0}.sample(t),
            Self::EaseIn => Self::CubicBezier{x1:0.42,y1:0.0,x2:1.0,y2:1.0}.sample(t),
            Self::EaseOut => Self::CubicBezier{x1:0.0,y1:0.0,x2:0.58,y2:1.0}.sample(t),
            Self::EaseInOut => Self::CubicBezier{x1:0.42,y1:0.0,x2:0.58,y2:1.0}.sample(t),
            Self::Steps{..}=>unreachable!(),
            Self::CubicBezier { x1,y1,x2,y2 } => {
                fn b(t:f64,a:f64,b:f64)->f64 { 3.0*(1.0-t).powi(2)*t*a + 3.0*(1.0-t)*t*t*b + t.powi(3) }
                let (mut lo,mut hi)=(0.0,1.0);
                for _ in 0..40 { let m=(lo+hi)/2.0; if b(m,x1,x2)<t {lo=m;} else {hi=m;} }
                b((lo+hi)/2.0,y1,y2)
            }
            Self::Spring { damping,frequency } => 1.0-(-damping*t).exp()*(frequency*t).cos(),
            Self::Smoothstep=>t*t*(3.0-2.0*t),
            Self::Smootherstep=>t*t*t*(t*(t*6.0-15.0)+10.0),
            Self::SineInOut=>0.5-0.5*(std::f64::consts::PI*t).cos(),
            Self::PowerIn{exponent}=>t.powf(exponent),
            Self::PowerOut{exponent}=>1.0-(1.0-t).powf(exponent),
            Self::PowerInOut{exponent}=>if t<0.5{0.5*(2.0*t).powf(exponent)}else{1.0-0.5*(2.0*(1.0-t)).powf(exponent)},
            Self::CircularIn=>1.0-(1.0-t*t).max(0.0).sqrt(),
            Self::CircularOut=>(1.0-(t-1.0).powi(2)).max(0.0).sqrt(),
            Self::CircularInOut=>if t<0.5{0.5*Self::CircularIn.sample(2.0*t)}else{0.5+0.5*Self::CircularOut.sample(2.0*t-1.0)},
            Self::BackIn{overshoot}=>t*t*((overshoot+1.0)*t-overshoot),
            Self::BackOut{overshoot}=>{let x=t-1.0;1.0+x*x*((overshoot+1.0)*x+overshoot)},
            Self::BounceOut=>{
                let (a,b)=if t<1.0/2.75{(t,0.0)}else if t<2.0/2.75{(t-1.5/2.75,0.75)}else if t<2.5/2.75{(t-2.25/2.75,0.9375)}else{(t-2.625/2.75,0.984375)};
                7.5625*a*a+b
            },
            Self::BounceIn=>1.0-Self::BounceOut.sample(1.0-t),
            Self::BounceInOut=>if t<0.5{0.5*Self::BounceIn.sample(2.0*t)}else{0.5+0.5*Self::BounceOut.sample(2.0*t-1.0)},
            Self::TemporalBezier{outgoing_influence:a,incoming_influence:b,outgoing_velocity:v0,incoming_velocity:v1}=>{
                Self::CubicBezier{x1:a,y1:a*v0,x2:1.0-b,y2:1.0-b*v1}.sample(t)
            },
            Self::DampedSpring{damping_ratio:z,cycles}=>{
                let u=std::f64::consts::TAU*cycles*t;
                // Solve x''+2*z*w*x'+w^2*(x-1)=0, with x(0)=x'(0)=0.
                let residual=if (z-1.0).abs()<1e-6{(-u).exp()*(1.0+u)}
                else if z<1.0{let q=(1.0-z*z).sqrt();(-z*u).exp()*((q*u).cos()+z/q*(q*u).sin())}
                else{let q=(z*z-1.0).sqrt();let r1=-z+q;let r2=-z-q;((-r2)*(r1*u).exp()+r1*(r2*u).exp())/(r1-r2)};
                // Taper only the final quarter, with zero first/second derivatives at both ends.
                let fade=Self::Smootherstep.sample(((t-0.75)/0.25).clamp(0.0,1.0));
                1.0-residual*(1.0-fade)
            },
            // Damped oscillation, with a smooth endpoint taper (no snap at t=1).
            Self::SpringSettle{damping,frequency}=>1.0-(-damping*t).exp()*(frequency*t).cos()*(1.0-t*t*(3.0-2.0*t)),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Keyframe { pub tick: i64, pub value: f64, #[serde(default)] pub easing: Easing }
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum LayerMode{Add,Multiply,Override}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct LayerSettings{
    pub name:String,pub enabled:bool,pub weight:f64,pub hold_before:bool,pub hold_after:bool,
}
impl Default for LayerSettings{fn default()->Self{Self{name:"Animation".into(),enabled:true,weight:1.0,hold_before:false,hold_after:false}}}
impl LayerSettings{pub fn valid(&self)->bool{!self.name.is_empty()&&self.name.len()<=160&&!self.name.chars().any(char::is_control)&&(0.0..=1.0).contains(&self.weight)}}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
pub struct CurveLayer{pub id:String,#[serde(default)]pub priority:u32,pub settings:LayerSettings,pub mode:LayerMode,pub keys:Vec<Keyframe>}
impl CurveLayer{
    pub fn valid_id(id:&str)->bool{!id.is_empty()&&id.len()<=128&&id.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))}
    pub fn valid(&self)->bool{Self::valid_id(&self.id)&&self.settings.valid()&&(2..=1024).contains(&self.keys.len())&&self.keys.windows(2).all(|w|w[0].tick<w[1].tick)&&self.keys.iter().all(|k|k.value.is_finite()&&k.value.abs()<=1_000_000.0&&k.easing.valid())}
    pub fn bounds(&self)->(i64,i64){(self.keys[0].tick,self.keys[self.keys.len()-1].tick)}
    pub fn value_at(&self,tick:i64)->f64{sample_keys(&self.keys,0.0,tick)}
    pub fn sample(&self,tick:i64)->Option<f64>{
        if !self.settings.enabled||self.settings.weight==0.0||self.keys.is_empty(){return None}
        let (start,end)=self.bounds();
        if (tick<start&&!self.settings.hold_before)||(tick>end&&!self.settings.hold_after){return None}
        Some(self.value_at(tick))
    }
    pub fn retime(&mut self,start:i64,end:i64)->anyhow::Result<()>{
        let (a,b)=self.bounds();let old_len=i128::from(b)-i128::from(a);let len=i128::from(end)-i128::from(start);
        anyhow::ensure!(old_len>0&&len>0,"Invalid animation layer duration");
        let mut next=self.keys.clone();
        for k in &mut next{
            let n=(i128::from(k.tick)-i128::from(a)).checked_mul(len).ok_or_else(||anyhow::anyhow!("Animation layer time overflow"))?;
            let rounded=n.checked_add(old_len/2).ok_or_else(||anyhow::anyhow!("Animation layer time overflow"))?/old_len;
            k.tick=i64::try_from(i128::from(start).checked_add(rounded).ok_or_else(||anyhow::anyhow!("Animation layer time overflow"))?)?;
        }
        anyhow::ensure!(next.windows(2).all(|w|w[0].tick<w[1].tick),"Animation layer is too short for its keys");
        self.keys=next;Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Curve { pub default: f64, #[serde(default)] pub keys: Vec<Keyframe>, #[serde(default,skip_serializing_if="Vec::is_empty")]pub layers:Vec<CurveLayer> }
fn sample_keys(keys:&[Keyframe],default:f64,tick:i64)->f64{
    let i=keys.partition_point(|k|k.tick<=tick);
    match (i,keys.len()){
        (_,0)=>default,(0,_)=>keys[0].value,(i,n) if i==n=>keys[n-1].value,
        (i,_)=>{let (a,b)=(&keys[i-1],&keys[i]);let t=(i128::from(tick)-i128::from(a.tick)) as f64/(i128::from(b.tick)-i128::from(a.tick)) as f64;a.value+(b.value-a.value)*a.easing.sample(t)}
    }
}
impl Curve {
    pub fn constant(value:f64)->Self {Self{default:value,keys:vec![],layers:vec![]}}
    pub fn valid(&self)->bool { self.default.is_finite() && self.keys.iter().all(|k| k.value.is_finite() && k.easing.valid()) && self.keys.windows(2).all(|w|w[0].tick<w[1].tick) && self.layers.len()<=32 && self.layers.windows(2).all(|w|w[0].priority<=w[1].priority) && {let mut ids=std::collections::BTreeSet::new();self.layers.iter().all(|l|l.valid()&&ids.insert(&l.id))} }
    pub fn animated(&self)->bool{!self.keys.is_empty()||!self.layers.is_empty()}
    pub fn base_sample(&self,tick:i64)->f64{sample_keys(&self.keys,self.default,tick)}
    pub fn set_key(&mut self,key:Keyframe){match self.keys.binary_search_by_key(&key.tick,|k|k.tick){Ok(i)=>self.keys[i]=key,Err(i)=>self.keys.insert(i,key)}}
    /// Move the time origin without resampling a curve or changing its interpolation.
    pub fn shifted(&self,delta:i64)->anyhow::Result<Self>{
        let mut c=self.clone();
        for k in c.keys.iter_mut().chain(c.layers.iter_mut().flat_map(|layer|layer.keys.iter_mut())){k.tick=k.tick.checked_add(delta).ok_or_else(||anyhow::anyhow!("Keyframe time overflow"))?;}
        Ok(c)
    }
    pub fn remove_key(&mut self,tick:i64)->bool{if let Ok(i)=self.keys.binary_search_by_key(&tick,|k|k.tick){self.keys.remove(i);true}else{false}}
    pub fn sample(&self,tick:i64)->f64{
        let mut value=self.base_sample(tick);
        for l in &self.layers{
            let Some(v)=l.sample(tick) else{continue};
            let w=l.settings.weight;
            let next=match l.mode{LayerMode::Add=>value+v*w,LayerMode::Multiply=>value*(1.0+(v-1.0)*w),LayerMode::Override=>value*(1.0-w)+v*w};
            // A malformed/extreme composition must not introduce NaN into rendering.
            if next.is_finite(){value=next;}
        }
        value
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn keyframe_boundaries_and_seek() {
        let c=Curve{layers:vec![],default:0.0,keys:vec![Keyframe{tick:0,value:2.0,easing:Easing::Linear},Keyframe{tick:100,value:4.0,easing:Easing::Hold}]};
        assert!(c.valid()); assert_eq!(c.sample(50),3.0); assert_eq!(c.sample(100),4.0); assert_eq!(c.sample(-1),2.0); assert_eq!(c.sample(50),3.0);
    }
    #[test] fn css_steps(){assert_eq!(Easing::Steps{count:4,jump_start:false}.sample(0.4),0.25);assert_eq!(Easing::Steps{count:4,jump_start:true}.sample(0.0),0.25);assert_eq!(Easing::Steps{count:4,jump_start:true}.sample(1.0),1.0);assert!((Easing::EaseInOut.sample(0.5)-0.5).abs()<0.00001);}
    #[test] fn css_curve() { let e=Easing::CubicBezier{x1:0.25,y1:0.1,x2:0.25,y2:1.0}; assert!((e.sample(0.5)-0.8024).abs()<0.001); }
}
