use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap,BTreeSet}, fs, io::Write, path::{Path,PathBuf}};
use crate::animation::{Curve,Keyframe,CurveLayer,LayerSettings,LayerMode};

/// Exact timeline clock: supports 48 kHz audio and common integer/NTSC frame rates.
pub const TICKS_PER_SECOND:i64=240_000;
pub fn seconds(t:i64)->f64 {t as f64/TICKS_PER_SECOND as f64}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
pub struct Rate {pub num:u32,pub den:u32}
impl Rate {
    pub const STANDARD: Self = Self { num: 60, den: 1 };
    pub const HIGH: Self = Self { num: 120, den: 1 };

    pub const PRESETS: &'static [(&'static str, Self)] = &[
        ("12", Self::whole(12)), ("15", Self::whole(15)), ("20", Self::whole(20)),
        ("23.976", Self{num:24000, den:1001}), ("24", Self::whole(24)), ("25", Self::whole(25)),
        ("29.97", Self{num:30000, den:1001}), ("30", Self::whole(30)),
        ("47.952", Self{num:48000, den:1001}), ("48", Self::whole(48)), ("50", Self::whole(50)),
        ("59.94", Self{num:60000, den:1001}), ("60", Self::STANDARD),
        ("72", Self::whole(72)), ("90", Self::whole(90)), ("96", Self::whole(96)),
        ("100", Self::whole(100)), ("119.88", Self{num:120000, den:1001}), ("120", Self::HIGH),
        ("144", Self::whole(144)), ("165", Self::whole(165)), ("180", Self::whole(180)),
        ("200", Self::whole(200)), ("240", Self::whole(240)),
    ];
    const fn whole(num:u32) -> Self { Self{num,den:1} }

    pub fn parse(value:&str) -> Result<Self> {
        if let Some((_,rate)) = Self::PRESETS.iter().find(|(label,_)|*label==value) { return Ok(*rate); }
        let (n,d)=value.split_once('/').unwrap_or((value,"1"));
        let rate=Self{num:n.parse().context("Expected fps or an exact ratio such as 24000/1001")?,den:d.parse()?};
        if rate.num==0 || rate.den==0 || u64::from(rate.num)>240*u64::from(rate.den) { bail!("Frame rate must be positive and at most 240 fps") }
        Ok(rate)
    }

    /// Preserve program time when a project switches frame rates, including undo and redo.
    pub fn convert_frame(self, frame:u64, target:Self) -> u64 {
        let n = u128::from(frame) * u128::from(self.den) * u128::from(target.num);
        let d = u128::from(self.num) * u128::from(target.den);
        ((n + d / 2) / d.max(1)).min(u128::from(u64::MAX)) as u64
    }
    pub fn frame_tick(self,frame:u64)->Result<i64> {
        if self.num==0 || self.den==0 {bail!("Invalid frame rate")}
        i64::try_from(i128::from(frame)*i128::from(self.den)*i128::from(TICKS_PER_SECOND)/i128::from(self.num)).context("Frame time overflow")
    }
}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum MediaKind { Video, Audio, Image }
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Asset {pub path:PathBuf,pub kind:MediaKind,pub duration:i64,#[serde(default)]pub has_audio:bool,#[serde(default,skip_serializing_if="Option::is_none")]pub generator:Option<crate::generator::Generator>}
impl Asset{
    pub fn generated(name:String,duration:i64,generator:crate::generator::Generator)->Self{Self{path:name.into(),kind:MediaKind::Image,duration,has_audio:false,generator:Some(generator)}}
}
/// Stream selection belongs to the timeline instance, never the source asset.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="snake_case")]
pub enum Streams {
    #[default]
    All,
    Video,
    Audio,
}
impl Streams {
    fn all(&self)->bool { *self == Self::All }
}
/// A split clip retains the parent envelope's original time domain.
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
pub struct FadeWindow{pub offset:i64,pub duration:i64}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Clip {
    pub id:String,pub asset:String,pub start:i64,pub source_in:i64,pub duration:i64,pub track:i32,
    #[serde(default,skip_serializing_if="Streams::all")]pub streams:Streams,
    #[serde(default="one")]pub gain:f64,
    #[serde(default,skip_serializing_if="crate::master_audio::Settings::is_default")]pub audio_effects:crate::master_audio::Settings,
    #[serde(default="unit_curve")]pub volume:Curve,
    #[serde(default="zero")]pub pan:Curve,
    #[serde(default)]pub fade_in:i64,
    #[serde(default)]pub fade_out:i64,
    #[serde(default,skip_serializing_if="Option::is_none")]pub fade_window:Option<FadeWindow>,
    #[serde(default="half")]pub anchor_x:f64,
    #[serde(default="half")]pub anchor_y:f64,
    #[serde(default="zero")]pub x:Curve,
    #[serde(default="zero")]pub y:Curve,
    #[serde(default="unit_curve")]pub scale_x:Curve,
    #[serde(default="unit_curve")]pub scale_y:Curve,
    #[serde(default="unit_curve")]pub opacity:Curve,
    #[serde(default="zero")]pub rotation:Curve,
    #[serde(flatten)]pub grade:crate::color::Grade,
    #[serde(default)]pub blend:crate::color::BlendMode,
    #[serde(default)]pub sampling:crate::raster::Sampling,
    #[serde(default)]pub mask:crate::raster::Mask,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub surface:Option<crate::surface::SurfacePin>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub roto:Option<crate::roto::Matte>,
    #[serde(default,skip_serializing_if="Vec::is_empty")] pub effects:Vec<crate::effects::Effect>,
    #[serde(default,skip_serializing_if="Option::is_none")] pub ramp:Option<crate::effects::Ramp>,
}
fn one()->f64{1.0}
fn half()->f64{0.5}
fn zero()->Curve{Curve::constant(0.0)}
fn unit_curve()->Curve{Curve::constant(1.0)}
impl Clip {
    pub fn includes_video(&self)->bool { self.streams != Streams::Audio }
    pub fn includes_audio(&self)->bool { self.streams != Streams::Video }
    pub fn new(id:String,asset:String,start:i64,source_in:i64,duration:i64,track:i32)->Self{Self{id,asset,start,source_in,duration,track,streams:Streams::All,gain:1.0,audio_effects:Default::default(),volume:unit_curve(),pan:zero(),fade_in:0,fade_out:0,fade_window:None,anchor_x:0.5,anchor_y:0.5,x:zero(),y:zero(),scale_x:unit_curve(),scale_y:unit_curve(),opacity:unit_curve(),rotation:zero(),grade:Default::default(),blend:Default::default(),sampling:Default::default(),mask:Default::default(),surface:None,roto:None,effects:vec![],ramp:None}}
    pub fn envelope(&self)->FadeWindow{self.fade_window.unwrap_or(FadeWindow{offset:0,duration:self.duration})}
    pub fn end(&self)->Option<i64>{self.start.checked_add(self.duration)}
    /// Stable group order (first occurrence by property, then layer stack).
    pub fn motion_layers(&self)->Vec<MotionLayerSummary>{
        let mut groups:Vec<MotionLayerSummary>=vec![];
        for property in Property::ALL{for l in &property.get(self).layers{
            if let Some(g)=groups.iter_mut().find(|g|g.id==l.id){g.properties.push(property);}
            else if !l.keys.is_empty(){let (start,end)=l.bounds();groups.push(MotionLayerSummary{id:l.id.clone(),priority:l.priority,settings:l.settings.clone(),start,end,properties:vec![property]});}
        }}groups.sort_by_key(|g|g.priority);groups
    }
    fn validate_motion_layers(&self)->Result<()>{
        let mut seen:BTreeMap<&str,(&LayerSettings,(i64,i64),u32)>=BTreeMap::new();
        for property in Property::ALL{for l in &property.get(self).layers{
            if !l.valid(){bail!("Invalid motion layer {}",l.id)}
            let entry=(&l.settings,l.bounds(),l.priority);
            if let Some(prior)=seen.insert(&l.id,entry){if prior!=entry{bail!("Inconsistent motion layer group {}",l.id)}}
        }}
        if seen.len()>64{bail!("Too many animation layers")}
        Ok(())
    }
}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
pub struct Word {pub text:String,pub start:i64,pub end:i64}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
pub struct Caption {pub id:String,pub words:Vec<Word>,#[serde(default,skip_serializing_if="Option::is_none")]pub font_id:Option<String>,#[serde(default)]pub style:CaptionStyle}
/// Canonical source-domain caption. The ordinary captions vector contains its
/// visible timeline projection; keeping source words here makes trims reversible.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct CaptionLink{pub clip_id:String,pub source:Caption}
/// Active-word animation envelope; exact unit scale at both endpoints.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum CaptionPop{#[default]Sine,Punch,Spring}
impl CaptionPop{
    pub const ALL:[Self;3]=[Self::Sine,Self::Punch,Self::Spring];
    pub fn label(self)->&'static str{match self{Self::Sine=>"Smooth pulse",Self::Punch=>"Fast punch",Self::Spring=>"Spring settle"}}
    pub fn sample(self,t:f64)->f64{
        let t=t.clamp(0.0,1.0);if t==0.0||t==1.0{return 0.0}
        match self{
            Self::Sine=>(std::f64::consts::PI*t).sin(),
            Self::Punch=>if t<0.22{crate::animation::Easing::PowerOut{exponent:3.0}.sample(t/0.22)}else{1.0-crate::animation::Easing::PowerOut{exponent:2.5}.sample((t-0.22)/0.78)},
            Self::Spring=>((t*std::f64::consts::TAU*1.75).sin()*(-4.5*t).exp()*2.1*(1.0-t)).clamp(-0.18,1.0),
        }
    }
}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum CaptionPreset{#[default]Classic,Creator,Impact,HighlightPill,GamingRed,NeonCyan,NeonMagenta,NeonRed,SynthwavePurple,ToxicGreen}
impl CaptionPreset{
    pub const ALL:[Self;10]=[Self::Classic,Self::Creator,Self::Impact,Self::HighlightPill,Self::GamingRed,Self::NeonCyan,Self::NeonMagenta,Self::NeonRed,Self::SynthwavePurple,Self::ToxicGreen];
    pub fn label(self)->&'static str{match self{Self::Classic=>"Classic",Self::Creator=>"Creator pop",Self::Impact=>"Impact punch",Self::HighlightPill=>"Highlight pill",Self::GamingRed=>"Gaming red",Self::NeonCyan=>"Neon cyan",Self::NeonMagenta=>"Neon magenta",Self::NeonRed=>"Neon red",Self::SynthwavePurple=>"Synthwave purple",Self::ToxicGreen=>"Toxic green"}}
    pub fn style(self)->CaptionStyle{
        let mut s=CaptionStyle::default();
        match self{
            Self::Classic=>{},
            Self::Creator=>{s.size_ratio=0.075;s.word_pop=0.16;s.pop_mode=CaptionPop::Spring;s.shadow_opacity=180;s.auto_fit=true;s.max_lines=2;s.center_lines=true;s.enter_ticks=19200;s.exit_ticks=14400;s.transition_slide_em=0.18;},
            Self::Impact=>{s.size_ratio=0.09;s.word_pop=0.25;s.pop_mode=CaptionPop::Punch;s.outline_em=0.085;s.shadow_opacity=200;s.auto_fit=true;s.max_lines=2;s.center_lines=true;},
            Self::GamingRed=>{s.size_ratio=0.115;s.fill=[255,0,0];s.highlight=[255,0,0];s.outline=[0,0,0];s.outline_em=0.12;s.auto_fit=true;s.max_lines=1;s.center_lines=true;},
            Self::NeonCyan|Self::NeonMagenta|Self::NeonRed|Self::SynthwavePurple|Self::ToxicGreen=>{
                let (fill,highlight,outline,outer,tight,tracking)=match self{
                    Self::NeonCyan=>([210,249,255],[255,255,255],[4,27,43],[0,177,255,230],[70,240,255,240],0.05),
                    Self::NeonMagenta=>([255,211,242],[255,255,255],[42,3,36],[255,0,154,230],[255,100,219,240],0.05),
                    Self::NeonRed=>([255,90,80],[255,230,218],[37,2,2],[255,20,5,235],[255,116,63,240],0.04),
                    Self::SynthwavePurple=>([234,211,255],[255,245,255],[30,9,65],[110,32,255,230],[245,91,255,240],0.07),
                    Self::ToxicGreen=>([210,255,166],[248,255,231],[4,30,8],[31,255,16,230],[157,255,67,240],0.06),
                    _=>unreachable!(),
                };
                s.size_ratio=0.075;s.fill=fill;s.highlight=highlight;s.outline=outline;s.outline_em=0.025;
                s.glow=outer;s.glow_blur_em=0.20;s.glow_strength=245;
                s.core_glow=tight;s.core_glow_blur_em=0.055;s.core_glow_strength=190;
                s.active_glow_boost=65;s.spill_strength=35;s.tracking_em=tracking;s.word_spacing_em=0.40;
                s.shadow_opacity=100;s.shadow_blur_em=0.04;s.shadow_x_em=0.0;s.shadow_y_em=0.035;
                s.word_pop=0.10;s.pop_mode=CaptionPop::Spring;s.auto_fit=true;s.max_lines=2;s.center_lines=true;
            },
            Self::HighlightPill=>{s.size_ratio=0.065;s.highlight=[18,20,24];s.active_background=[255,224,0,255];s.background_pad_em=0.13;s.background_radius_em=0.12;s.outline_em=0.0;s.word_pop=0.10;s.pop_mode=CaptionPop::Punch;s.auto_fit=true;s.max_lines=2;s.center_lines=true;},
        }
        s
    }
}
/// Canvas-relative typography; distances except font size are measured in em.
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct CaptionStyle{
    pub size_ratio:f64,pub fill:[u8;3],pub highlight:[u8;3],pub outline:[u8;3],pub outline_em:f64,
    /// Exact transcript token colors (override both ordinary and active fill).
    pub word_colors:BTreeMap<String,[u8;3]>,
    /// Extra spacing between shaped clusters, and total spacing between words, in em.
    pub tracking_em:f64,pub word_spacing_em:f64,
    pub shadow:[u8;3],pub shadow_opacity:u8,pub shadow_x_em:f64,pub shadow_y_em:f64,
    pub shadow_blur_em:f64,pub glow:[u8;4],pub glow_blur_em:f64,pub glow_strength:u32,
    /// Tight halo and additional gain on the currently spoken word. Zero alpha/boost disables each.
    pub core_glow:[u8;4],pub core_glow_blur_em:f64,pub core_glow_strength:u32,
    pub active_glow_boost:u32,pub glow_flicker:f64,
    /// Separate emission composited in linear light onto the underlying video.
    pub spill_strength:u32,pub spill_blur_em:f64,
    pub word_pop:f64,pub pop_ticks:i64,
    /// Canvas-relative offsets from the legacy bottom-center position.
    pub offset_x:f64,pub offset_y:f64,
    pub pop_mode:CaptionPop,pub auto_fit:bool,pub max_lines:u32,pub center_lines:bool,
    pub active_background:[u8;4],pub background_pad_em:f64,pub background_radius_em:f64,
    /// Independent group entry and exit durations; zero disables the transition.
    pub enter_ticks:i64,pub exit_ticks:i64,pub transition_slide_em:f64,
}
impl Default for CaptionStyle{
    fn default()->Self{Self{size_ratio:0.0625,fill:[255,255,255],highlight:[255,224,0],outline:[0,0,0],outline_em:1.0/18.0,word_colors:BTreeMap::new(),tracking_em:0.0,word_spacing_em:0.30,shadow:[0,0,0],shadow_opacity:0,shadow_x_em:0.04,shadow_y_em:0.08,shadow_blur_em:0.0,glow:[255,64,32,0],glow_blur_em:0.12,glow_strength:150,core_glow:[255,255,255,0],core_glow_blur_em:0.05,core_glow_strength:150,active_glow_boost:0,glow_flicker:0.0,spill_strength:0,spill_blur_em:0.30,word_pop:0.0,pop_ticks:48000,offset_x:0.0,offset_y:0.0,pop_mode:CaptionPop::Sine,auto_fit:false,max_lines:0,center_lines:false,active_background:[255,224,0,0],background_pad_em:0.12,background_radius_em:0.10,enter_ticks:0,exit_ticks:0,transition_slide_em:0.0}}
}
impl CaptionStyle{
    pub fn valid(&self)->bool{
        (0.01..=0.15).contains(&self.size_ratio)&&(0.0..=0.30).contains(&self.outline_em)&&(-0.1..=0.5).contains(&self.tracking_em)&&(0.0..=1.0).contains(&self.word_spacing_em)&&self.word_colors.len()<=256&&self.word_colors.keys().all(|w|!w.trim().is_empty()&&w.len()<=512&&!w.chars().any(char::is_control))
        &&(-0.5..=0.5).contains(&self.shadow_x_em)&&(-0.5..=0.5).contains(&self.shadow_y_em)&&(0.0..=0.5).contains(&self.shadow_blur_em)&&(0.0..=0.5).contains(&self.glow_blur_em)&&self.glow_strength<=400&&(0.0..=0.25).contains(&self.core_glow_blur_em)&&self.core_glow_strength<=400&&self.active_glow_boost<=200&&(0.0..=0.5).contains(&self.glow_flicker)&&self.spill_strength<=200&&(0.0..=0.5).contains(&self.spill_blur_em)
        &&(0.0..=0.5).contains(&self.word_pop)&&(1..=240000).contains(&self.pop_ticks)&&(-1.0..=1.0).contains(&self.offset_x)&&(-1.0..=1.0).contains(&self.offset_y)&&self.max_lines<=8&&(0.0..=0.5).contains(&self.background_pad_em)&&(0.0..=0.5).contains(&self.background_radius_em)&&(0..=240000).contains(&self.enter_ticks)&&(0..=240000).contains(&self.exit_ticks)&&(-1.0..=1.0).contains(&self.transition_slide_em)
    }
    /// A smooth, deterministic modulation; no random state or wall clock.
    pub fn glow_modulation(&self,tick:i64)->f64{
        if self.glow_flicker==0.0{return 1.0}
        let t=tick.rem_euclid(TICKS_PER_SECOND) as f64/TICKS_PER_SECOND as f64;
        let wave=0.5+0.3*(std::f64::consts::TAU*3.0*t).sin()+0.2*(std::f64::consts::TAU*7.0*t+0.7).sin();
        1.0-self.glow_flicker*wave.clamp(0.0,1.0)
    }
    pub fn word_color(&self,text:&str,active:bool)->[u8;3]{self.word_colors.get(text).copied().unwrap_or(if active{self.highlight}else{self.fill})}
    /// Shared placement for all render paths. Clamp the whole caption to the canvas.
    pub fn position(&self,canvas_w:u32,canvas_h:u32,w:u32,h:u32)->(i32,i32){
        let max_x=canvas_w.saturating_sub(w) as i32;let max_y=canvas_h.saturating_sub(h) as i32;
        let x=max_x/2+(self.offset_x*f64::from(canvas_w)).round() as i32;
        let y=max_y-canvas_h as i32/12+(self.offset_y*f64::from(canvas_h)).round() as i32;
        (x.clamp(0,max_x),y.clamp(0,max_y))
    }
    pub fn group_transition(&self,start:i64,end:i64,tick:i64)->(f64,f64){
        if self.enter_ticks==0&&self.exit_ticks==0{return (1.0,0.0)}
        if tick<start||tick>=end{return (0.0,0.0)}
        let span=(end-start).max(1);
        let enter=self.enter_ticks.min(span/2);let exit=self.exit_ticks.min(span/2);
        let incoming=if enter>0{crate::animation::Easing::PowerOut{exponent:3.0}.sample((tick-start) as f64/enter as f64)}else{1.0};
        let outgoing=if exit>0{crate::animation::Easing::PowerOut{exponent:2.0}.sample((end-tick) as f64/exit as f64)}else{1.0};
        (incoming*outgoing,self.transition_slide_em*(outgoing-incoming))
    }
    pub fn scale_at(&self,word:&Word,tick:i64)->f64{
        if tick<word.start||tick>=word.end{return 1.0}
        let duration=self.pop_ticks.min(word.end-word.start).max(1);
        let t=((tick-word.start) as f64/duration as f64).clamp(0.0,1.0);
        1.0+self.word_pop*self.pop_mode.sample(t)
    }
}
#[derive(Debug,Clone,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct TrackSettings{pub name:String,pub visible:bool,pub muted:bool,pub solo:bool,pub locked:bool}
impl Default for TrackSettings{fn default()->Self{Self{name:String::new(),visible:true,muted:false,solo:false,locked:false}}}
/// A deterministic speech-driven gain envelope on another audio track.
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum DuckSource{#[default]Words,Clips}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(default)]
pub struct DuckingRule{
    pub enabled:bool,pub source_track:i32,pub target_track:i32,pub source:DuckSource,
    pub reduction_db:f64,pub attack_ticks:i64,pub hold_ticks:i64,pub release_ticks:i64,
}
impl Default for DuckingRule{
    fn default()->Self{Self{enabled:true,source_track:1,target_track:0,source:DuckSource::Words,reduction_db:12.0,attack_ticks:19200,hold_ticks:48000,release_ticks:72000}}
}
impl DuckingRule{
    pub fn valid(&self)->bool{
        self.source_track!=self.target_track&&(0.0..=60.0).contains(&self.reduction_db)
        &&(0..=5*TICKS_PER_SECOND).contains(&self.attack_ticks)
        &&(0..=5*TICKS_PER_SECOND).contains(&self.hold_ticks)
        &&(0..=5*TICKS_PER_SECOND).contains(&self.release_ticks)
    }
}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize)]
pub struct TimelineRange{pub start:i64,pub end:i64}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Project {
    #[serde(default,skip_serializing_if="Vec::is_empty")]pub markers:Vec<crate::rhythm::Cue>,
    pub version:u32,pub width:u32,pub height:u32,pub fps:Rate,pub duration:i64,
    #[serde(default,skip_serializing_if="Option::is_none")]pub timeline_range:Option<TimelineRange>,
    #[serde(default,skip_serializing_if="is_false")]pub transparent:bool,
    #[serde(default)]pub motion_blur:crate::temporal::MotionBlur,
    #[serde(default)]pub assets:BTreeMap<String,Asset>,
    #[serde(default)]pub clips:Vec<Clip>,
    #[serde(default)]pub tracks:BTreeMap<i32,TrackSettings>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]pub ducking:Vec<DuckingRule>,
    #[serde(default,skip_serializing_if="crate::master_audio::Settings::is_default")]pub master_audio:crate::master_audio::Settings,
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")]pub track_audio:BTreeMap<i32,crate::master_audio::Settings>,
    #[serde(default)]pub captions:Vec<Caption>,
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")]pub caption_links:BTreeMap<String,CaptionLink>,
}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="snake_case")]
pub enum Property { X,Y,ScaleX,ScaleY,Opacity,Rotation,Exposure,Brightness,Contrast,Saturation,Warmth,Tint,MaskLeft,MaskTop,MaskRight,MaskBottom,MaskFeather,Volume,Pan }
impl Property{
    pub fn path(self)->Vec<&'static str>{match self{Self::MaskLeft=>vec!["mask","left"],Self::MaskTop=>vec!["mask","top"],Self::MaskRight=>vec!["mask","right"],Self::MaskBottom=>vec!["mask","bottom"],Self::MaskFeather=>vec!["mask","feather"],_=>vec![]}}
    pub fn label(self)->&'static str{match self{Self::X=>"Position X",Self::Y=>"Position Y",Self::ScaleX=>"Scale X",Self::ScaleY=>"Scale Y",Self::Opacity=>"Opacity",Self::Rotation=>"Rotation",Self::Exposure=>"Exposure (stops)",Self::Brightness=>"Brightness",Self::Contrast=>"Contrast",Self::Saturation=>"Saturation",Self::Warmth=>"Warmth",Self::Tint=>"Tint",Self::MaskLeft=>"Mask left",Self::MaskTop=>"Mask top",Self::MaskRight=>"Mask right",Self::MaskBottom=>"Mask bottom",Self::MaskFeather=>"Mask feather",Self::Volume=>"Audio volume multiplier",Self::Pan=>"Stereo balance"}}
    pub fn range(self)->(f64,f64){match self{Self::X|Self::Y=>(-500000.0,500000.0),Self::ScaleX|Self::ScaleY=>(0.0,16.0),Self::Opacity=>(0.0,1.0),Self::Rotation=>(-36000.0,36000.0),Self::Exposure=>(-4.0,4.0),Self::Brightness=>(-1.0,1.0),Self::Contrast=>(0.0,3.0),Self::Saturation=>(0.0,3.0),Self::Warmth=>(-1.0,1.0),Self::Tint=>(-1.0,1.0),Self::MaskLeft|Self::MaskTop|Self::MaskRight|Self::MaskBottom|Self::MaskFeather=>(0.0,1.0),Self::Volume=>(0.0,4.0),Self::Pan=>(-1.0,1.0)}}
    pub const ALL:[Self;19]=[Self::X,Self::Y,Self::ScaleX,Self::ScaleY,Self::Opacity,Self::Rotation,Self::Exposure,Self::Brightness,Self::Contrast,Self::Saturation,Self::Warmth,Self::Tint,Self::MaskLeft,Self::MaskTop,Self::MaskRight,Self::MaskBottom,Self::MaskFeather,Self::Volume,Self::Pan];
    pub fn get(self,clip:&Clip)->&Curve{match self{Self::X=>&clip.x,Self::Y=>&clip.y,Self::ScaleX=>&clip.scale_x,Self::ScaleY=>&clip.scale_y,Self::Opacity=>&clip.opacity,Self::Rotation=>&clip.rotation,Self::Exposure=>&clip.grade.exposure,Self::Brightness=>&clip.grade.brightness,Self::Contrast=>&clip.grade.contrast,Self::Saturation=>&clip.grade.saturation,Self::Warmth=>&clip.grade.warmth,Self::Tint=>&clip.grade.tint,Self::MaskLeft=>&clip.mask.left,Self::MaskTop=>&clip.mask.top,Self::MaskRight=>&clip.mask.right,Self::MaskBottom=>&clip.mask.bottom,Self::MaskFeather=>&clip.mask.feather,Self::Volume=>&clip.volume,Self::Pan=>&clip.pan}}
    pub fn curve(self,clip:&mut Clip)->&mut Curve{match self{Self::X=>&mut clip.x,Self::Y=>&mut clip.y,Self::ScaleX=>&mut clip.scale_x,Self::ScaleY=>&mut clip.scale_y,Self::Opacity=>&mut clip.opacity,Self::Rotation=>&mut clip.rotation,Self::Exposure=>&mut clip.grade.exposure,Self::Brightness=>&mut clip.grade.brightness,Self::Contrast=>&mut clip.grade.contrast,Self::Saturation=>&mut clip.grade.saturation,Self::Warmth=>&mut clip.grade.warmth,Self::Tint=>&mut clip.grade.tint,Self::MaskLeft=>&mut clip.mask.left,Self::MaskTop=>&mut clip.mask.top,Self::MaskRight=>&mut clip.mask.right,Self::MaskBottom=>&mut clip.mask.bottom,Self::MaskFeather=>&mut clip.mask.feather,Self::Volume=>&mut clip.volume,Self::Pan=>&mut clip.pan}}
}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct MotionLayerTrack{pub property:Property,pub mode:LayerMode,pub keys:Vec<Keyframe>}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct MotionLayerSummary{pub id:String,pub priority:u32,pub settings:LayerSettings,pub start:i64,pub end:i64,pub properties:Vec<Property>}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case")]
pub enum Edit {
    CutTransition{left:String,right:String,style:Option<crate::cuts::Style>,#[serde(default)]ticks:i64,#[serde(default="one")]strength:f64},
    ReplaceShot{id:String,asset:String,#[serde(default)]source_in:i64},
    AddEffect{id:String,kind:crate::effects::Kind},
    SetEffects{id:String,effects:Vec<crate::effects::Effect>},
    SetRamp{id:String,bias:Option<f64>},
    SetMarkers{markers:Vec<crate::rhythm::Cue>},
    AccentMarkers{id:String,effect:crate::rhythm::Accent,strength:f64,layer_id:String},
    AddAsset {id:String,asset:Asset},
    SetGenerator {id:String,generator:crate::generator::Generator},
    RelinkAsset {id:String,asset:Asset},
    AddClip {clip:Clip},
    DetachAudio {id:String,new_id:String,track:i32},
    PlaceShot {clip:Clip,mode:crate::assembly::Placement},
    PrecisionTrim {id:String,kind:crate::assembly::Trim,delta:i64},
    AssertClipWindow {id:String,asset:String,start:i64,source_in:i64,duration:i64,track:i32},
    MoveClip {id:String,start:i64,track:i32},
    TrimClip {id:String,source_in:i64,duration:i64},
    TrimWindow {id:String,start:i64,end:i64},
    RemoveClip {id:String},
    SplitClip {id:String,new_id:String,tick:i64},
    DuplicateClip {id:String,new_id:String,start:i64,track:i32},
    SetDuration {duration:i64},
    FitDurationToContent,
    SetTimelineRange {range:Option<TimelineRange>},
    SetTransparent {transparent:bool},
    SetCanvas {width:u32,height:u32,fps:Rate},
    SetMotionBlur {settings:crate::temporal::MotionBlur},
    SetTrack {track:i32,settings:TrackSettings},
    SetDucking {rules:Vec<DuckingRule>},
    SetMasterAudio {settings:crate::master_audio::Settings},
    SetTrackAudio {track:i32,settings:crate::master_audio::Settings},
    SetClipAudio {id:String,settings:crate::master_audio::Settings},
    SetGain {id:String,gain:f64},
    SetAudioFades {id:String,fade_in:i64,fade_out:i64},
    SetAnchor {id:String,x:f64,y:f64},
    SetBlend {id:String,blend:crate::color::BlendMode},
    SetSampling {id:String,sampling:crate::raster::Sampling},
    FlyToFullFrame {id:String},
    SetRoto {id:String,roto:Option<crate::roto::Matte>},
    SetSurface {id:String,surface:Option<crate::surface::SurfacePin>},
    SetMask {id:String,kind:crate::raster::MaskKind,invert:bool},
    SetPosition {id:String,x:Curve,y:Curve},
    SetRotation {id:String,rotation:Curve},
    SetTransform {id:String,scale_x:Curve,scale_y:Curve,opacity:Curve},
    SetCurve {id:String,property:Property,curve:Curve},
    AddMotionLayer{id:String,layer_id:String,settings:LayerSettings,tracks:Vec<MotionLayerTrack>},
    SetMotionLayer{id:String,layer_id:String,settings:LayerSettings},
    RetimeMotionLayer{id:String,layer_id:String,start:i64,end:i64},
    RemoveMotionLayer{id:String,layer_id:String},
    ReorderMotionLayers{id:String,order:Vec<String>},
    SetMotionLayerTrack{id:String,layer_id:String,track:MotionLayerTrack},
    SetKeyframe {id:String,property:Property,key:Keyframe},
    RemoveKeyframe {id:String,property:Property,tick:i64},
    MoveKeyframe {id:String,property:Property,from:i64,to:i64,value:f64},
    AddCaption {caption:Caption},
    AddLinkedCaption {clip_id:String,caption:Caption},
    SetLinkedCaptionWords {id:String,words:Vec<Word>},
    SetAllCaptionStyles {style:CaptionStyle},
    ApplyCaptionPreset {preset:CaptionPreset,#[serde(default)]id:Option<String>},
    SetCaptionFont {id:String,font_id:String},
    SetCaptionStyle {id:String,style:CaptionStyle},
    SetCaptionWords {id:String,words:Vec<Word>},
    RemoveCaption {id:String},
}
impl Project {
    pub fn new(width:u32,height:u32,fps:Rate,duration:i64)->Self {Self{markers:vec![],version:1,width,height,fps,duration,timeline_range:None,transparent:false,motion_blur:Default::default(),assets:BTreeMap::new(),clips:vec![],tracks:BTreeMap::new(),ducking:vec![],master_audio:Default::default(),track_audio:BTreeMap::new(),captions:vec![],caption_links:BTreeMap::new()}}
    pub fn validate(&self)->Result<()> {
        crate::rhythm::validate(&self.markers,self.duration)?;
        if !(1..=4).contains(&self.version) {bail!("Unsupported project version {}",self.version)}
        if self.width==0 || self.height==0 || self.width%2!=0 || self.height%2!=0 || self.width>16384 || self.height>16384 {bail!("Canvas must have positive even dimensions at most 16384")}
        if self.fps.num==0 || self.fps.den==0 || self.fps.num as f64/self.fps.den as f64>240.0 || self.duration<=0 {bail!("Invalid frame rate or duration")}
        if let Some(r)=self.timeline_range{if r.start<0||r.end<=r.start||r.end>self.duration{bail!("Invalid timeline in/out range")}}
        self.motion_blur.validate(self.width,self.height)?;
        if self.transparent&&self.motion_blur.enabled()&&u64::from(self.width)*u64::from(self.height)>8*1024*1024{bail!("Transparent motion blur exceeds 8 Mi pixels")}
        self.master_audio.validate()?;
        if self.track_audio.len()>32{bail!("Too many track audio chains")}
        for settings in self.track_audio.values(){settings.validate()?;}
        if self.ducking.len()>32||self.ducking.iter().any(|r|!r.valid()){bail!("Invalid audio ducking rules")}
        let targets:BTreeSet<_>=self.ducking.iter().map(|r|r.target_track).collect();
        if targets.len()!=self.ducking.len(){bail!("Only one ducking rule per target track")}
        if self.tracks.len()>4096||self.tracks.values().any(|s|s.name.len()>256||s.name.chars().any(char::is_control)){bail!("Invalid track settings")}
        for (id,a) in &self.assets {if id.is_empty()||a.path.as_os_str().is_empty()||a.duration<=0 {bail!("Invalid asset {id}")}if let Some(g)=&a.generator{if a.kind!=MediaKind::Image||a.has_audio{bail!("Generated asset must be a silent image")};g.validate().with_context(||format!("Invalid generator {id}"))?;}}
        let mut ids=BTreeSet::new();
        for c in &self.clips {
            c.audio_effects.validate()?;
            let a=self.assets.get(&c.asset).ok_or_else(||anyhow!("Unknown asset {}",c.asset))?;
            match c.streams {
                Streams::Video if a.kind!=MediaKind::Video => bail!("No video stream on {}",c.id),
                Streams::Audio if a.kind!=MediaKind::Audio && !(a.kind==MediaKind::Video && a.has_audio) => bail!("No audio stream on {}",c.id),
                _=>{}
            }
            let env=c.envelope();
            if env.offset<0||env.duration<=0||env.offset.checked_add(c.duration).is_none_or(|t|t>env.duration){bail!("Invalid audio envelope {}",c.id)}
            if c.id.is_empty()||!ids.insert(&c.id)||c.start<0||c.source_in<0||c.duration<=0||c.end().filter(|e|*e<=self.duration).is_none()||c.source_in.checked_add(c.duration).filter(|e|a.kind==MediaKind::Image||*e<=a.duration).is_none()||!c.gain.is_finite()||c.gain<0.0||c.gain>64.0||c.fade_in<0||c.fade_out<0||c.fade_in>env.duration||c.fade_out>env.duration||!(0.0..=1.0).contains(&c.anchor_x)||!(0.0..=1.0).contains(&c.anchor_y)||!c.x.valid()||!c.y.valid()||!c.scale_x.valid()||!c.scale_y.valid()||!c.opacity.valid()||!c.rotation.valid()||!c.grade.valid()||!c.mask.valid()||!c.volume.valid()||!c.pan.valid(){bail!("Invalid clip {}",c.id)}
            if let Some(m)=&c.roto {
                if self.version<4 || a.kind==MediaKind::Audio {bail!("Rotoscoping requires a visual clip and project version 4")}
                m.validate()?;
            }
            if c.ramp.is_some()||!c.effects.is_empty(){
                if self.version<3 {bail!("Source effects require project version 3")}
                c.validate_fx(a.kind,a.has_audio)?;
                if let Some(r)=&c.ramp{if c.source_in-r.offset+r.length>a.duration||self.caption_links.values().any(|l|l.clip_id==c.id){bail!("Invalid ramp source or linked narration")}}
            }
            if let Some(pin)=&c.surface {
                if self.version<2 || a.kind==MediaKind::Audio {bail!("Surface pin needs a visual clip and project version 2")}
                if u64::from(self.width)*u64::from(self.height)>16_777_216 {bail!("Surface canvas exceeds 16 Mi pixels")}
                pin.validate().with_context(||format!("Invalid surface on {}",c.id))?;
            }
            c.validate_motion_layers()?;
        }
        // Stored projections must agree exactly with the canonical source groups.
        let visible_captions:BTreeMap<_,_>=self.captions.iter().map(|c|(&c.id,c)).collect();
        for (id,link) in &self.caption_links{
            if id!=&link.source.id||id.is_empty()||link.source.words.is_empty()||!link.source.style.valid(){bail!("Invalid linked caption {id}")}
            if self.clips.iter().any(|c|&c.id==id){bail!("Linked caption ID collides with a clip")}
            if link.source.font_id.as_ref().is_some_and(|id|id.len()!=64||!id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))){bail!("Invalid linked caption font")}
            let clip=self.clips.iter().find(|c|c.id==link.clip_id).context("Missing narration clip")?;
            let asset=self.assets.get(&clip.asset).context("Missing narration asset")?;
            if !clip.includes_audio()||(asset.kind!=MediaKind::Audio&&!asset.has_audio){bail!("Linked narration has no audio")}
            let mut end=0;for w in &link.source.words{if w.text.trim().is_empty()||w.start<end||w.end<=w.start||w.end>asset.duration{bail!("Invalid source word timing in {id}")}end=w.end;}
            let projected=Self::project_caption(link,clip)?;
            if visible_captions.get(id).copied()!=projected.as_ref(){bail!("Stale linked caption projection {id}")}
        }
        for c in &self.captions {
            if c.font_id.as_ref().is_some_and(|id|id.len()!=64||!id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))) {bail!("Invalid caption font ID")}
            if c.id.is_empty()||!ids.insert(&c.id)||c.words.is_empty()||!c.style.valid(){bail!("Invalid caption {}",c.id)}
            let mut end=0;
            for w in &c.words {if w.text.is_empty()||w.start<end||w.end<=w.start||w.end>self.duration{bail!("Invalid word timing in {}",c.id)} end=w.end;}
        }
        Ok(())
    }
    /// End of all clips and displayed captions, rounded up to a frame boundary.
    pub fn content_end(&self)->Result<i64>{
        let mut end=1i64;
        for c in &self.clips{end=end.max(c.end().context("Clip end overflow")?);}
        for c in &self.captions{for w in &c.words{end=end.max(w.end);}}
        // Rate::frame_tick floors rational boundaries. Find the first one >= end.
        if self.fps.num==0||self.fps.den==0{bail!("Invalid frame rate")}
        let den=i128::from(TICKS_PER_SECOND)*i128::from(self.fps.den);
        let frames=(i128::from(end)*i128::from(self.fps.num)+den-1)/den;
        self.fps.frame_tick(u64::try_from(frames.max(1))?)
    }
    fn clamp_timeline_range(&mut self){
        self.markers.retain(|m|m.tick<self.duration);
        if let Some(mut r)=self.timeline_range{r.end=r.end.min(self.duration);self.timeline_range=if r.start<r.end{Some(r)}else{None};}
    }
    pub fn track(&self,track:i32)->TrackSettings{self.tracks.get(&track).cloned().unwrap_or_default()}
    pub fn track_visible(&self,track:i32)->bool{self.tracks.get(&track).is_none_or(|s|s.visible)}
    pub fn track_locked(&self,track:i32)->bool{self.tracks.get(&track).is_some_and(|s|s.locked)}
    pub fn track_audible(&self,track:i32)->bool{
        let any_solo=self.clips.iter().any(|c|self.tracks.get(&c.track).is_some_and(|s|s.solo));
        self.tracks.get(&track).map_or(!any_solo,|s|!s.muted&&(!any_solo||s.solo))
    }
    fn require_unlocked(&self,track:i32)->Result<()>{if self.track_locked(track){bail!("Track {track} is locked")}Ok(())}
    fn require_clip_unlocked(&self,id:&str)->Result<()>{let c=self.clips.iter().find(|c|c.id==id).ok_or_else(||anyhow!("Unknown clip {id}"))?;self.require_unlocked(c.track)}
    fn project_caption(link:&CaptionLink,clip:&Clip)->Result<Option<Caption>>{
        let source_end=clip.source_in.checked_add(clip.duration).context("Narration range overflow")?;
        let mut out=link.source.clone();out.words.clear();
        for w in &link.source.words{
            let start=w.start.max(clip.source_in);let end=w.end.min(source_end);
            if start>=end{continue}
            let map=|t:i64|clip.start.checked_add(t-clip.source_in).context("Caption time overflow");
            out.words.push(Word{text:w.text.clone(),start:map(start)?,end:map(end)?});
        }
        Ok((!out.words.is_empty()).then_some(out))
    }
    fn sync_captions(&mut self)->Result<()>{
        self.captions.retain(|c|!self.caption_links.contains_key(&c.id));
        let clips:BTreeMap<_,_>=self.clips.iter().map(|c|(&c.id,c)).collect();
        for link in self.caption_links.values(){
            let clip=clips.get(&link.clip_id).context("Missing linked narration clip")?;
            if let Some(cap)=Self::project_caption(link,clip)?{self.captions.push(cap);}
        }
        Ok(())
    }
    pub(crate) fn copy_caption_links(&mut self,id:&str,new_id:&str)->Result<()>{
        let links:Vec<_>=self.caption_links.values().filter(|l|l.clip_id==id).cloned().collect();
        for mut link in links{
            // Length prefix makes concatenation unambiguous; reject any user-ID collision.
            let key=format!("linked:{}:{}:{}",link.source.id.len(),link.source.id,new_id);
            if self.caption_links.contains_key(&key)||self.captions.iter().any(|c|c.id==key)||self.clips.iter().any(|c|c.id==key){bail!("Duplicate linked caption {key}")}
            link.clip_id=new_id.into();link.source.id=key.clone();self.caption_links.insert(key,link);
        }
        Ok(())
    }
    pub fn apply(&mut self,edits:&[Edit])->Result<()> {
        self.apply_with_history(edits).map(drop)
    }

    /// Return the prior project without cloning a second time for undo.
    pub fn apply_with_history(&mut self,edits:&[Edit])->Result<Self> {
        let mut p=self.clone();
        for edit in edits {
            match edit {
                Edit::CutTransition{left,right,style,ticks,strength}=>crate::cuts::transition(&mut p,left,right,*style,*ticks,*strength)?,
                Edit::ReplaceShot{id,asset,source_in}=>crate::cuts::replace(&mut p,id,asset,*source_in)?,
                Edit::SetRamp{id,bias}=>{let c=p.clip_mut(id)?;c.ramp=bias.map(|bias|crate::effects::Ramp{bias,length:c.duration,offset:0});},
                Edit::AddEffect{id,kind}=>{let c=p.clip_mut(id)?;c.effects.push(crate::effects::pulse(*kind,c.duration));},
                Edit::SetEffects{id,effects}=>p.clip_mut(id)?.effects=effects.clone(),
                Edit::SetMarkers{markers}=>p.markers=markers.clone(),
                Edit::AccentMarkers{id,effect,strength,layer_id}=>{
                    crate::rhythm::validate(&p.markers,p.duration)?;
                    let c=p.clips.iter().find(|c|&c.id==id).context("Missing clip")?;
                    if !c.includes_video() || p.assets.get(&c.asset).is_none_or(|a|a.kind==MediaKind::Audio){bail!("Select a visual clip")}
                    let op=crate::rhythm::accent(c,&p.markers,*effect,*strength,layer_id)?;
                    p.apply(&[op])?;
                },
                Edit::AddAsset{id,asset}=>{if p.assets.insert(id.clone(),asset.clone()).is_some(){bail!("Duplicate asset {id}")}},
                Edit::SetGenerator{id,generator}=>{let a=p.assets.get_mut(id).ok_or_else(||anyhow!("Unknown asset {id}"))?;if a.generator.is_none(){bail!("Cannot replace file-backed asset with a generator")};a.generator=Some(generator.clone());},
                Edit::RelinkAsset{id,asset}=>{
                    let original=p.assets.get_mut(id).ok_or_else(||anyhow!("Unknown asset {id}"))?;
                    if original.generator.is_some()||asset.generator.is_some(){bail!("Cannot relink a generated asset")}
                    if original.kind!=asset.kind{bail!("Relink cannot change media kind")}
                    *original=asset.clone();
                },
                Edit::DetachAudio{id,new_id,track}=>p.detach_audio(id,new_id,*track)?,
                Edit::PlaceShot{clip,mode}=>p.place_shot(clip,*mode)?,
                Edit::PrecisionTrim{id,kind,delta}=>p.precision_trim(id,*kind,*delta)?,
                Edit::AddClip{clip}=>{p.require_unlocked(clip.track)?;p.clips.push(clip.clone());},
                Edit::AssertClipWindow{id,asset,start,source_in,duration,track}=>{
                    let c=p.clips.iter().find(|c|&c.id==id).context("Analysis clip no longer exists")?;
                    if &c.asset!=asset||c.start!=*start||c.source_in!=*source_in||c.duration!=*duration||c.track!=*track{bail!("Clip changed since analysis; regenerate the plan")}
                },
                Edit::MoveClip{id,start,track}=>{p.require_unlocked(*track)?;let c=p.clip_mut(id)?;c.start=*start;c.track=*track;},
                Edit::TrimClip{id,source_in,duration}=>{let c=p.clip_mut(id)?;c.source_in=*source_in;c.duration=*duration;c.fade_in=c.fade_in.min(*duration);c.fade_out=c.fade_out.min(*duration);c.fade_window=None;},
                Edit::TrimWindow{id,start,end}=>{let c=p.clip_mut(id)?;*c=crate::timeline::trim_window(c,*start,*end)?;},
                Edit::SplitClip{id,new_id,tick}=>{p.split_clip(id,new_id,*tick)?;p.copy_caption_links(id,new_id)?;},
                Edit::DuplicateClip{id,new_id,start,track}=>{p.require_unlocked(*track)?;let mut c=p.clip_mut(id)?.clone();c.id=new_id.clone();c.start=*start;c.track=*track;p.clips.push(c);p.copy_caption_links(id,new_id)?;},
                Edit::RemoveClip{id}=>{p.require_clip_unlocked(id)?;let n=p.clips.len();p.clips.retain(|c|&c.id!=id);if n==p.clips.len(){bail!("Unknown clip {id}")};let removed:Vec<_>=p.caption_links.iter().filter(|(_,l)|&l.clip_id==id).map(|(k,_)|k.clone()).collect();for key in removed{p.caption_links.remove(&key);p.captions.retain(|c|c.id!=key);}},
                Edit::SetDuration{duration}=>{p.duration=*duration;p.clamp_timeline_range();},
                Edit::FitDurationToContent=>{p.duration=p.content_end()?;p.clamp_timeline_range();},
                Edit::SetTimelineRange{range}=>p.timeline_range=*range,
                Edit::SetTransparent{transparent}=>p.transparent=*transparent,
                Edit::SetCanvas{width,height,fps}=>{p.width=*width;p.height=*height;p.fps=*fps;},
                Edit::SetMotionBlur{settings}=>p.motion_blur=*settings,
                Edit::SetDucking{rules}=>p.ducking=rules.clone(),
                Edit::SetMasterAudio{settings}=>p.master_audio=settings.clone(),
                Edit::SetTrackAudio{track,settings}=>{p.require_unlocked(*track)?;if settings.is_default(){p.track_audio.remove(track);}else{p.track_audio.insert(*track,settings.clone());}},
                Edit::SetTrack{track,settings}=>{if *settings==TrackSettings::default(){p.tracks.remove(track);}else{p.tracks.insert(*track,settings.clone());}},
                Edit::SetClipAudio{id,settings}=>p.clip_mut(id)?.audio_effects=settings.clone(),
                Edit::SetGain{id,gain}=>p.clip_mut(id)?.gain=*gain,
                Edit::SetAudioFades{id,fade_in,fade_out}=>{let c=p.clip_mut(id)?;c.fade_in=*fade_in;c.fade_out=*fade_out;c.fade_window=None;},
                Edit::SetBlend{id,blend}=>p.clip_mut(id)?.blend=*blend,
                Edit::SetSampling{id,sampling}=>p.clip_mut(id)?.sampling=*sampling,
                Edit::FlyToFullFrame{id}=>{
                    let c=p.clip_mut(id)?;
                    if c.surface.is_some(){bail!("Remove the existing corner pin before applying this preset")}
                    c.surface=Some(crate::surface::SurfacePin::fly(c.duration)?);
                },
                Edit::SetRoto{id,roto}=>p.clip_mut(id)?.roto=roto.clone(),
                Edit::SetSurface{id,surface}=>p.clip_mut(id)?.surface=surface.clone(),
                Edit::SetMask{id,kind,invert}=>{let c=p.clip_mut(id)?;c.mask.kind=*kind;c.mask.invert=*invert;},
                Edit::SetAnchor{id,x,y}=>{let c=p.clip_mut(id)?;c.anchor_x=*x;c.anchor_y=*y;},
                Edit::SetPosition{id,x,y}=>{let c=p.clip_mut(id)?;c.x=x.clone();c.y=y.clone();},
                Edit::SetRotation{id,rotation}=>p.clip_mut(id)?.rotation=rotation.clone(),
                Edit::SetTransform{id,scale_x,scale_y,opacity}=>{let c=p.clip_mut(id)?;c.scale_x=scale_x.clone();c.scale_y=scale_y.clone();c.opacity=opacity.clone();},
                Edit::SetCurve{id,property,curve}=>*property.curve(p.clip_mut(id)?)=curve.clone(),
                Edit::AddMotionLayer{id,layer_id,settings,tracks}=>{
                    let c=p.clip_mut(id)?;
                    if !CurveLayer::valid_id(layer_id)||!settings.valid()||tracks.is_empty()||tracks.len()>Property::ALL.len()||c.motion_layers().iter().any(|g|&g.id==layer_id){bail!("Invalid or duplicate motion layer {layer_id}")}
                    let duration=c.duration;let mut properties=vec![];
                    let priority=c.motion_layers().iter().map(|g|g.priority).max().unwrap_or(0).checked_add(1).context("Motion layer priority overflow; reorder the stack")?;
                    for track in tracks{
                        if properties.contains(&track.property){bail!("Duplicate motion layer property")}
                        properties.push(track.property);
                        let layer=CurveLayer{id:layer_id.clone(),priority,settings:settings.clone(),mode:track.mode,keys:track.keys.clone()};
                        if !layer.valid(){bail!("Invalid motion layer keys")}
                        let (start,end)=layer.bounds();if start<0||end>duration{bail!("Motion layer outside clip")}
                        track.property.curve(c).layers.push(layer);
                    }
                },
                Edit::SetMotionLayer{id,layer_id,settings}=>{
                    let c=p.clip_mut(id)?;if !settings.valid(){bail!("Invalid motion layer settings")}
                    let mut found=false;for property in Property::ALL{for l in &mut property.curve(c).layers{if &l.id==layer_id{l.settings=settings.clone();found=true;}}}
                    if !found{bail!("Unknown motion layer {layer_id}")}
                },
                Edit::RetimeMotionLayer{id,layer_id,start,end}=>{
                    let c=p.clip_mut(id)?;if *start<0||*end<=*start||*end>c.duration{bail!("Invalid motion layer window")}
                    let mut found=false;for property in Property::ALL{for l in &mut property.curve(c).layers{if &l.id==layer_id{l.retime(*start,*end)?;found=true;}}}
                    if !found{bail!("Unknown motion layer {layer_id}")}
                },
                Edit::RemoveMotionLayer{id,layer_id}=>{
                    let c=p.clip_mut(id)?;let mut found=false;for property in Property::ALL{let layers=&mut property.curve(c).layers;let n=layers.len();layers.retain(|l|&l.id!=layer_id);found|=n!=layers.len();}
                    if !found{bail!("Unknown motion layer {layer_id}")}
                },
                Edit::ReorderMotionLayers{id,order}=>{
                    let c=p.clip_mut(id)?;let groups=c.motion_layers();let actual:BTreeSet<&str>=groups.iter().map(|g|g.id.as_str()).collect();let requested:BTreeSet<&str>=order.iter().map(String::as_str).collect();
                    if order.len()!=actual.len()||requested!=actual{bail!("Motion layer order must contain each existing ID exactly once")}
                    let priorities:BTreeMap<&str,u32>=order.iter().enumerate().map(|(i,id)|(id.as_str(),i as u32+1)).collect();
                    for property in Property::ALL{let layers=&mut property.curve(c).layers;for l in layers.iter_mut(){l.priority=priorities[l.id.as_str()];}layers.sort_by_key(|l|l.priority);}
                },
                Edit::SetMotionLayerTrack{id,layer_id,track}=>{
                    let c=p.clip_mut(id)?;
                    let l=track.property.curve(c).layers.iter_mut().find(|l|&l.id==layer_id).with_context(||format!("Unknown motion layer track {layer_id}"))?;
                    let bounds=l.bounds();let mut next=l.clone();next.mode=track.mode;next.keys=track.keys.clone();
                    if !next.valid()||next.bounds()!=bounds{bail!("Invalid motion layer track; use retime_motion_layer to change endpoints")}
                    *l=next;
                },
                Edit::SetKeyframe{id,property,key}=>{if key.tick<0{bail!("New keyframes require nonnegative clip-local time")};property.curve(p.clip_mut(id)?).set_key(key.clone())},
                Edit::MoveKeyframe{id,property,from,to,value}=>{
                    let c=p.clip_mut(id)?;if *to<0||*to>c.duration||!value.is_finite(){bail!("Invalid keyframe destination")}
                    let curve=property.curve(c);let index=curve.keys.binary_search_by_key(from,|k|k.tick).map_err(|_|anyhow!("No keyframe at tick {from}"))?;
                    if from!=to&&curve.keys.binary_search_by_key(to,|k|k.tick).is_ok(){bail!("Keyframe destination is occupied")}
                    let mut key=curve.keys.remove(index);key.tick=*to;key.value=*value;curve.set_key(key);
                },
                Edit::RemoveKeyframe{id,property,tick}=>{if !property.curve(p.clip_mut(id)?).remove_key(*tick){bail!("No keyframe at tick {tick}")}},
                Edit::AddCaption{caption}=>{if p.caption_links.contains_key(&caption.id){bail!("Duplicate caption {}",caption.id)}p.captions.push(caption.clone());},
                Edit::AddLinkedCaption{clip_id,caption}=>{
                    if p.caption_links.contains_key(&caption.id)||p.captions.iter().any(|c|c.id==caption.id){bail!("Duplicate caption {}",caption.id)}
                    p.caption_links.insert(caption.id.clone(),CaptionLink{clip_id:clip_id.clone(),source:caption.clone()});
                },
                Edit::SetLinkedCaptionWords{id,words}=>p.caption_links.get_mut(id).context("Unknown linked caption")?.source.words=words.clone(),
                Edit::SetAllCaptionStyles{style}=>{for c in &mut p.captions{c.style=style.clone();}for link in p.caption_links.values_mut(){link.source.style=style.clone();}},
                Edit::ApplyCaptionPreset{preset,id}=>{
                    // Preserve user positioning when switching a visual preset.
                    let mut found=false;let apply=|s:&mut CaptionStyle|{let (x,y)=(s.offset_x,s.offset_y);*s=preset.style();s.offset_x=x;s.offset_y=y;};
                    for c in &mut p.captions{if id.as_ref().is_none_or(|id|id==&c.id){apply(&mut c.style);found=true;}}
                    for l in p.caption_links.values_mut(){if id.as_ref().is_none_or(|id|id==&l.source.id){apply(&mut l.source.style);found=true;}}
                    if !found{bail!("No matching captions")}
                },
                Edit::SetCaptionWords{id,words}=>{if p.caption_links.contains_key(id){bail!("Use set_linked_caption_words with source ticks for linked captions")}p.captions.iter_mut().find(|c|&c.id==id).ok_or_else(||anyhow!("Unknown caption {id}"))?.words=words.clone();},
                Edit::RemoveCaption{id}=>{let linked=p.caption_links.remove(id).is_some();let n=p.captions.len();p.captions.retain(|c|&c.id!=id);if !linked&&n==p.captions.len(){bail!("Unknown caption {id}")}},
                Edit::SetCaptionStyle{id,style}=>{if let Some(l)=p.caption_links.get_mut(id){l.source.style=style.clone();}else{p.captions.iter_mut().find(|c|&c.id==id).ok_or_else(||anyhow!("Unknown caption {id}"))?.style=style.clone();}},
                Edit::SetCaptionFont{id,font_id}=>{if let Some(l)=p.caption_links.get_mut(id){l.source.font_id=Some(font_id.clone());}else{p.captions.iter_mut().find(|c|&c.id==id).ok_or_else(||anyhow!("Unknown caption {id}"))?.font_id=Some(font_id.clone());}},
            }
        }
        if (1..=4).contains(&p.version){
            p.version=if p.clips.iter().any(|c|c.roto.is_some()){4}
                else if p.clips.iter().any(|c|!c.effects.is_empty()||c.ramp.is_some()){3}
                else if p.clips.iter().any(|c|c.surface.is_some()){2}else{1};
        }
        p.sync_captions()?;
        p.validate()?; Ok(std::mem::replace(self,p))
    }
    pub(crate) fn split_clip(&mut self,id:&str,new_id:&str,tick:i64)->Result<()>{
        self.require_clip_unlocked(id)?;let idx=self.clips.iter().position(|c|c.id==id).ok_or_else(||anyhow!("Unknown clip {id}"))?;
        let original=&self.clips[idx];let end=original.end().context("Clip end overflow")?;
        if tick<=original.start||tick>=end{bail!("Split must be strictly inside the clip")}
        let left=crate::timeline::trim_window(original,original.start,tick)?;
        let mut right=crate::timeline::trim_window(original,tick,end)?;right.id=new_id.into();
        self.clips[idx]=left;self.clips.insert(idx+1,right);Ok(())
    }
    fn clip_mut(&mut self,id:&str)->Result<&mut Clip>{self.require_clip_unlocked(id)?;self.clips.iter_mut().find(|c|c.id==id).ok_or_else(||anyhow!("Unknown clip {id}"))}
    pub fn active_clips(&self,tick:i64)->Vec<&Clip>{let mut v:Vec<_>=self.clips.iter().filter(|c|c.start<=tick&&c.end().is_some_and(|e|tick<e)).collect();v.sort_by_key(|c|c.track);v}
    #[cfg(not(target_arch="wasm32"))]
    pub fn load(path:&Path)->Result<Self>{let p:Self=serde_json::from_slice(&fs::read(path)?)?;p.validate()?;Ok(p)}
    #[cfg(not(target_arch="wasm32"))]
    pub fn save(&self,path:&Path)->Result<()>{
        self.validate()?;
        let root=project_root(path);
        if let Ok(out)=path.canonicalize(){for a in self.assets.values(){if a.generator.is_none()&&root.join(&a.path).canonicalize().ok().as_ref()==Some(&out){bail!("Project path aliases a source asset")}}}
        let mut f=tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut f,self)?;f.write_all(b"\n")?;f.as_file().sync_all()?;f.persist(path).map_err(|e|e.error)?;Ok(())
    }
}
pub fn project_root(path:&Path)->&Path{path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new("."))}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_high_frame_rates() {
        for (rate, step) in [(Rate::STANDARD, 4000), (Rate::HIGH, 2000)] {
            assert_eq!(rate.frame_tick(1).unwrap(), step);
            assert_eq!(rate.frame_tick(u64::from(rate.num) * 3600).unwrap(), 3600 * TICKS_PER_SECOND);
        }
        assert_eq!(Rate::STANDARD.convert_frame(61, Rate::HIGH), 122);
        assert_eq!(Rate::HIGH.convert_frame(122, Rate::STANDARD), 61);
        assert_eq!(Rate {num:30,den:1}.convert_frame(15, Rate::STANDARD), 30);
    }
    #[test]
    fn project_rate_choices() {
        for &(label,rate) in Rate::PRESETS {
            assert_eq!(Rate::parse(label).unwrap(),rate);
            assert_eq!(Rate::parse(&format!("{}/{}",rate.num,rate.den)).unwrap(),rate);
        }
        assert_eq!(Rate::parse("59.94").unwrap(),Rate{num:60000,den:1001});
        assert_eq!(Rate::parse("55/2").unwrap(),Rate{num:55,den:2});
        for bad in ["0","1/0","241","invalid","30/1/1"] {assert!(Rate::parse(bad).is_err());}
    }
    #[test]fn ntsc(){assert_eq!(Rate{num:30000,den:1001}.frame_tick(1).unwrap(),8008)}
    #[test]fn timeline_range_and_fit_are_nondestructive(){
        let mut p=Project::new(1280,720,Rate{num:30,den:1},2400000);
        let asset=Asset{path:"x.mp4".into(),kind:MediaKind::Video,duration:2400000,has_audio:false,generator:None};
        p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240001,0)},Edit::SetTimelineRange{range:Some(TimelineRange{start:8000,end:400000})}]).unwrap();
        let clip=serde_json::to_string(&p.clips).unwrap();
        p.apply(&[Edit::FitDurationToContent]).unwrap();
        assert_eq!(p.duration,248000);assert_eq!(p.timeline_range,Some(TimelineRange{start:8000,end:248000}));assert_eq!(serde_json::to_string(&p.clips).unwrap(),clip);
        let before=serde_json::to_string(&p).unwrap();assert!(p.apply(&[Edit::SetDuration{duration:240000}]).is_err());assert_eq!(serde_json::to_string(&p).unwrap(),before);
        assert!(p.apply(&[Edit::SetTimelineRange{range:Some(TimelineRange{start:40000,end:8000})}]).is_err());
        p.apply(&[Edit::SetTimelineRange{range:None}]).unwrap();assert!(p.timeline_range.is_none());
        let mut empty=Project::new(1280,720,Rate{num:30000,den:1001},2400000);empty.apply(&[Edit::FitDurationToContent]).unwrap();assert_eq!(empty.duration,8008);
    }
    #[test]fn transactions(){let mut p=Project::new(1920,1080,Rate{num:30,den:1},240000);let asset=Asset{path:"x.mp4".into(),kind:MediaKind::Video,duration:240000,has_audio:false,generator:None};assert!(p.apply(&[Edit::AddAsset{id:"a".into(),asset:asset.clone()},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240001,0)}]).is_err());assert!(p.assets.is_empty());p.apply(&[Edit::AddAsset{id:"a".into(),asset},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();assert_eq!(p.active_clips(239999).len(),1);assert!(p.active_clips(240000).is_empty());}
}

fn is_false(v:&bool)->bool{!*v}
