//! Platform-neutral animation recipes. Presets compile to ordinary project transactions.
use anyhow::{bail,ensure,Context,Result};
use serde::{Serialize,Deserialize};
use std::collections::BTreeMap;
use crate::{Project,Edit,Property,project::MotionLayerTrack,animation::{Easing,Curve,Keyframe,LayerMode,LayerSettings}};
include!(concat!(env!("OUT_DIR"),"/bundled_presets.rs"));
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(untagged)]
pub enum EaseRef{Named(String),Inline(Easing)}
impl Default for EaseRef{fn default()->Self{Self::Inline(Easing::Linear)}}
#[derive(Debug,Clone,Copy,Serialize,Deserialize,Default)]
#[serde(rename_all="snake_case")]
pub enum ValueMode{#[default]Absolute,Add,Multiply,CanvasFraction,CanvasAbsolute}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct PresetKey{pub at:f64,pub value:f64,#[serde(default)]pub easing:EaseRef}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Track{pub property:Property,#[serde(default)]pub mode:ValueMode,pub keys:Vec<PresetKey>}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Preset{pub name:String,pub category:String,pub duration_ms:u32,pub tracks:Vec<Track>}
/// Ordered, non-destructive groups on a normalized clip timeline.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct StackLayer{pub at:f64,pub end:f64,pub settings:LayerSettings,pub tracks:Vec<Track>}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct MotionStack{pub name:String,pub category:String,pub duration_ms:u32,pub layers:Vec<StackLayer>}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct NamedEase{pub name:String,pub easing:Easing}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Catalog{pub version:u32,#[serde(default)]pub easings:BTreeMap<String,NamedEase>,#[serde(default)]pub animations:BTreeMap<String,Preset>,#[serde(default,skip_serializing_if="BTreeMap::is_empty")]pub stacks:BTreeMap<String,MotionStack>}
impl Default for Catalog{fn default()->Self{Self{version:1,easings:BTreeMap::new(),animations:BTreeMap::new(),stacks:BTreeMap::new()}}}
impl Catalog{
    pub fn bundled()->Result<Self>{
        let mut c=Self::default();
        for (path,bytes) in BUNDLED_PRESETS{c.merge(serde_json::from_slice(bytes).with_context(||format!("Preset pack {path}"))?)?;}
        Ok(c)
    }
    pub fn merge(&mut self,other:Self)->Result<()>{
        ensure!(other.version==1,"Unsupported preset pack version");
        let mut next=self.clone();
        // Same IDs may be present in bundled and external copies of the same pack.
        // Identical definitions are fine; conflicting definitions require a new ID.
        for (id,ease) in other.easings{
            if let Some(prev)=next.easings.get(&id){ensure!(serde_json::to_vec(prev)?==serde_json::to_vec(&ease)?,"Conflicting easing ID {id}");}
            next.easings.insert(id,ease);
        }
        for (id,preset) in other.animations{
            if let Some(prev)=next.animations.get(&id){ensure!(serde_json::to_vec(prev)?==serde_json::to_vec(&preset)?,"Conflicting animation ID {id}");}
            next.animations.insert(id,preset);
        }
        for (id,stack) in other.stacks{
            if let Some(prev)=next.stacks.get(&id){ensure!(serde_json::to_vec(prev)?==serde_json::to_vec(&stack)?,"Conflicting motion stack ID {id}");}
            next.stacks.insert(id,stack);
        }
        next.validate()?;*self=next;Ok(())
    }
    pub fn resolve(&self,e:&EaseRef)->Result<Easing>{
        let e=match e{EaseRef::Inline(e)=>*e,EaseRef::Named(id)=>self.easings.get(id).with_context(||format!("Unknown easing {id}"))?.easing};
        ensure!(e.valid(),"Invalid easing");Ok(e)
    }
    pub fn validate(&self)->Result<()>{
        ensure!(self.version==1,"Unsupported preset pack version");
        ensure!(self.easings.len()<=4096&&self.animations.len()<=4096&&self.stacks.len()<=1024,"Preset catalog too large");
        let valid_id=|id:&str|!id.is_empty()&&id.len()<=128&&id.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.".contains(&c));
        for (id,e) in &self.easings{ensure!(valid_id(id)&&!e.name.is_empty()&&e.name.len()<=160&&e.easing.valid(),"Invalid easing {id}");}
        for (id,p) in &self.animations{
            ensure!(valid_id(id)&&!p.name.is_empty()&&p.name.len()<=160&&!p.category.is_empty()&&p.category.len()<=80&&(1..=600000).contains(&p.duration_ms),"Invalid preset {id}");
            self.validate_tracks(&p.tracks,id)?;
        }
        for (id,s) in &self.stacks{
            ensure!(valid_id(id)&&!s.name.is_empty()&&s.name.len()<=160&&!s.category.is_empty()&&s.category.len()<=80&&(1..=600000).contains(&s.duration_ms),"Invalid motion stack {id}");
            ensure!((1..=64).contains(&s.layers.len()),"Invalid stack layer count");
            for l in &s.layers{
                ensure!((0.0..=1.0).contains(&l.at)&&(0.0..=1.0).contains(&l.end)&&l.at<l.end,"Invalid stack layer window");
                ensure!(l.settings.valid(),"Invalid stack layer settings");
                self.validate_tracks(&l.tracks,id)?;
            }
        }
        Ok(())
    }
    fn validate_tracks(&self,tracks:&[Track],id:&str)->Result<()>{
            ensure!(!tracks.is_empty()&&tracks.len()<=Property::ALL.len(),"Invalid track count for {id}");
            let mut seen=vec![];
            for t in &tracks{
                ensure!(!seen.contains(&t.property),"Duplicate property in {id}");seen.push(t.property);
                if matches!(t.mode,ValueMode::CanvasFraction|ValueMode::CanvasAbsolute){ensure!(matches!(t.property,Property::X|Property::Y),"Canvas fraction is for position");}
                ensure!((2..=1024).contains(&t.keys.len()),"Invalid key count");
                ensure!(t.keys.first().unwrap().at==0.0&&t.keys.last().unwrap().at==1.0,"Keys must span normalized 0..1");
                ensure!(t.keys.windows(2).all(|w|w[0].at<w[1].at),"Keys must strictly increase");
                for k in &t.keys{ensure!((0.0..=1.0).contains(&k.at)&&k.value.is_finite()&&k.value.abs()<=1_000_000.0,"Invalid preset key");self.resolve(&k.easing)?;}
            }
        Ok(())
    }
    #[cfg(not(target_arch="wasm32"))]
    pub fn portable()->Result<Self>{
        let mut catalog=Self::bundled()?;
        let exe=std::env::current_exe()?;
        let dir=exe.parent().context("No executable directory")?.join("presets");
        if dir.exists(){catalog.load_dir(&dir)?;}Ok(catalog)
    }
    #[cfg(not(target_arch="wasm32"))]
    pub fn load_dir(&mut self,dir:&std::path::Path)->Result<()>{
        fn collect(dir:&std::path::Path,out:&mut Vec<std::path::PathBuf>)->Result<()>{
            for entry in std::fs::read_dir(dir)?{let e=entry?;let ty=e.file_type()?;let p=e.path();if ty.is_dir(){collect(&p,out)?;}else if ty.is_file()&&p.extension().and_then(|s|s.to_str())==Some("json"){out.push(p);}}Ok(())
        }
        let mut paths=vec![];collect(dir,&mut paths)?;paths.sort();
        let mut next=self.clone();
        for p in paths{
            ensure!(std::fs::metadata(&p)?.len()<=2*1024*1024,"Preset pack too large");
            next.merge(serde_json::from_slice(&std::fs::read(&p)?).with_context(||format!("Read {}",p.display()))?)?;
        }
        *self=next;Ok(())
    }
    /// Capture existing keyed tracks, retaining exact easing and normalized times.
    pub fn capture(p:&Project,clip_id:&str,id:&str,name:&str)->Result<Self>{
        let c=p.clips.iter().find(|c|c.id==clip_id).context("Unknown clip")?;
        let mut tracks=vec![];
        for property in Property::ALL{
            let curve=property.get(c);
            ensure!(curve.layers.is_empty(),"Exact keyframe preset capture does not flatten motion layers; capture the base before layering or reuse the layer recipe");
            if curve.keys.is_empty(){continue}
            ensure!(curve.keys[0].tick>=0&&curve.keys.last().unwrap().tick<=c.duration,"Clip has inherited keys outside its bounds; move or replace them before exact preset capture");
            let (mode,divisor)=match property{Property::X=>(ValueMode::CanvasAbsolute,p.width as f64),Property::Y=>(ValueMode::CanvasAbsolute,p.height as f64),_=>(ValueMode::Absolute,1.0)};
            let mut keys=vec![];
            if curve.keys[0].tick>0{keys.push(PresetKey{at:0.0,value:curve.sample(0)/divisor,easing:EaseRef::Inline(Easing::Hold)});}
            for k in &curve.keys{keys.push(PresetKey{at:k.tick as f64/c.duration as f64,value:k.value/divisor,easing:EaseRef::Inline(k.easing)});}
            if curve.keys.last().unwrap().tick<c.duration{keys.push(PresetKey{at:1.0,value:curve.sample(c.duration)/divisor,easing:EaseRef::Inline(Easing::Linear)});}
            tracks.push(Track{property,mode,keys});
        }
        let mut pack=Self::default();
        pack.animations.insert(id.into(),Preset{name:name.into(),category:"Custom".into(),duration_ms:((c.duration/240).clamp(1,600000)) as u32,tracks});
        pack.validate()?;Ok(pack)
    }
    /// Offset and length are clip-local ticks. Only explicitly named properties are replaced.
    /// Non-animated properties are preserved; existing keyframes require explicit replacement.
    pub fn edits(&self,p:&Project,clip_id:&str,id:&str,offset:i64,length:i64,replace:bool)->Result<Vec<Edit>>{
        self.validate()?;
        let c=p.clips.iter().find(|c|c.id==clip_id).context("Unknown clip")?;
        let preset=self.animations.get(id).context("Unknown animation preset")?;
        ensure!(offset>=0&&length>0&&offset.checked_add(length).is_some_and(|e|e<=c.duration),"Preset window outside clip");
        let mut edits=vec![];
        for t in &preset.tracks{
            let original=t.property.get(c);
            ensure!(replace||original.keys.is_empty(),"Existing keyframes on {:?}; explicit replacement required",t.property);
            let baseline=original.base_sample(offset);
            let mut keys=Vec::new();
            for k in &t.keys{
                let tick=offset+(k.at*length as f64).round() as i64;
                if keys.last().is_some_and(|prev:&Keyframe|prev.tick>=tick){bail!("Preset window too short for its keys")}
                let value=match t.mode{
                    ValueMode::Absolute=>k.value,
                    ValueMode::Add=>baseline+k.value,
                    ValueMode::Multiply=>baseline*k.value,
                    ValueMode::CanvasFraction=>baseline+k.value*if t.property==Property::X{p.width as f64}else{p.height as f64},
                    ValueMode::CanvasAbsolute=>k.value*if t.property==Property::X{p.width as f64}else{p.height as f64}
                };
                ensure!(value.is_finite(),"Preset value overflow");
                keys.push(Keyframe{tick,value,easing:self.resolve(&k.easing)?});
            }
            edits.push(Edit::SetCurve{id:clip_id.into(),property:t.property,curve:Curve{default:baseline,keys,layers:original.layers.clone()}});
        }
        Ok(edits)
    }
    /// Compile a normalized preset to an independent non-destructive layer group.
    pub fn layer_edits(&self,p:&Project,clip_id:&str,id:&str,layer_id:&str,offset:i64,length:i64,settings:LayerSettings)->Result<Vec<Edit>>{
        self.validate()?;
        let c=p.clips.iter().find(|c|c.id==clip_id).context("Unknown clip")?;
        let preset=self.animations.get(id).context("Unknown animation preset")?;
        ensure!(offset>=0&&length>0&&offset.checked_add(length).is_some_and(|e|e<=c.duration),"Preset window outside clip");
        ensure!(settings.valid(),"Invalid layer settings");
        let tracks=self.compile_layer_tracks(p,&preset.tracks,offset,length)?;
        let edit=Edit::AddMotionLayer{id:clip_id.into(),layer_id:layer_id.into(),settings,tracks};
        let mut trial=p.clone();trial.apply(std::slice::from_ref(&edit))?;
        Ok(vec![edit])
    }

    fn compile_layer_tracks(&self,p:&Project,recipe:&[Track],offset:i64,length:i64)->Result<Vec<MotionLayerTrack>>{
        ensure!(length>0,"Motion layer window collapsed");
        let mut tracks=vec![];
        for t in recipe{
            let (mode,scale)=match t.mode{
                ValueMode::Absolute=>(LayerMode::Override,1.0),ValueMode::Add=>(LayerMode::Add,1.0),ValueMode::Multiply=>(LayerMode::Multiply,1.0),
                ValueMode::CanvasFraction=>(LayerMode::Add,if t.property==Property::X{p.width as f64}else{p.height as f64}),
                ValueMode::CanvasAbsolute=>(LayerMode::Override,if t.property==Property::X{p.width as f64}else{p.height as f64}),
            };
            let mut keys=vec![];
            for k in &t.keys{
                let tick=offset+(k.at*length as f64).round() as i64;
                if keys.last().is_some_and(|prev:&Keyframe|prev.tick>=tick){bail!("Preset window too short for its keys")}
                keys.push(Keyframe{tick,value:k.value*scale,easing:self.resolve(&k.easing)?});
            }
            tracks.push(MotionLayerTrack{property:t.property,mode,keys});
        }
        Ok(tracks)
    }
    /// Save actual edited group keys/settings/precedence, without flattening or copying base curves.
    pub fn capture_stack(p:&Project,clip_id:&str,id:&str,name:&str)->Result<Self>{
        let c=p.clips.iter().find(|c|c.id==clip_id).context("Unknown clip")?;
        ensure!((1..=144000000).contains(&c.duration),"Motion stack capture requires a clip no longer than 600 seconds");
        let mut layers=vec![];
        for g in c.motion_layers(){
            ensure!(g.start>=0&&g.end<=c.duration&&g.start<g.end,"Inherited layer window is outside clip; retime before capturing");
            let mut tracks=vec![];
            for property in g.properties{
                let l=property.get(c).layers.iter().find(|l|l.id==g.id).context("Missing layer track")?;
                let (mode,divisor)=match (l.mode,property){
                    (LayerMode::Add,Property::X)=>(ValueMode::CanvasFraction,p.width as f64),
                    (LayerMode::Add,Property::Y)=>(ValueMode::CanvasFraction,p.height as f64),
                    (LayerMode::Override,Property::X)=>(ValueMode::CanvasAbsolute,p.width as f64),
                    (LayerMode::Override,Property::Y)=>(ValueMode::CanvasAbsolute,p.height as f64),
                    (LayerMode::Add,_)=>(ValueMode::Add,1.0),
                    (LayerMode::Multiply,_)=>(ValueMode::Multiply,1.0),
                    (LayerMode::Override,_)=>(ValueMode::Absolute,1.0),
                };
                let keys=l.keys.iter().map(|k|PresetKey{at:(k.tick-g.start) as f64/(g.end-g.start) as f64,value:k.value/divisor,easing:EaseRef::Inline(k.easing)}).collect();
                tracks.push(Track{property,mode,keys});
            }
            layers.push(StackLayer{at:g.start as f64/c.duration as f64,end:g.end as f64/c.duration as f64,settings:g.settings,tracks});
        }
        let mut pack=Self::default();
        pack.stacks.insert(id.into(),MotionStack{name:name.into(),category:"Custom".into(),duration_ms:((c.duration+120)/240).clamp(1,600000) as u32,layers});
        pack.validate()?;Ok(pack)
    }
    /// Append the whole stack in one validated transaction; no partial insertion on error.
    pub fn stack_edits(&self,p:&Project,clip_id:&str,id:&str,prefix:&str,offset:i64,length:i64)->Result<Vec<Edit>>{
        self.validate()?;
        let c=p.clips.iter().find(|c|c.id==clip_id).context("Unknown clip")?;
        let stack=self.stacks.get(id).context("Unknown motion stack")?;
        ensure!(!prefix.is_empty()&&prefix.len()<=120&&prefix.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.".contains(&c)),"Invalid stack prefix");
        ensure!(offset>=0&&length>0&&offset.checked_add(length).is_some_and(|e|e<=c.duration),"Stack window outside clip");
        let mut edits=vec![];
        for (i,l) in stack.layers.iter().enumerate(){
            let start=(l.at*length as f64).round() as i64;
            let end=(l.end*length as f64).round() as i64;
            ensure!(start>=0&&end<=length&&start<end,"Stack window too short for layer");
            let tracks=self.compile_layer_tracks(p,&l.tracks,offset+start,end-start)?;
            edits.push(Edit::AddMotionLayer{id:clip_id.into(),layer_id:format!("{prefix}.{}",i+1),settings:l.settings.clone(),tracks});
        }
        let mut trial=p.clone();trial.apply(&edits)?;Ok(edits)
    }

}
