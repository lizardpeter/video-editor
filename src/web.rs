//! Browser ABI: same project transactions, timeline, font rasterizer and CPU compositor.
use wasm_bindgen::prelude::*;
use anyhow::{Context,Result,bail};
use image::RgbaImage;
use serde::Deserialize;
use crate::{Project,Rate,Edit,frame_plan,compositor::Layer,text::CaptionRaster};
fn js<T>(r:Result<T>)->std::result::Result<T,JsValue>{r.map_err(|e|JsValue::from_str(&format!("{e:#}")))}
fn tick_value(tick:f64)->Result<i64>{if !tick.is_finite()||tick<0.0||tick>9007199254740991.0||tick.fract()!=0.0{bail!("Invalid timeline tick")}Ok(tick as i64)}
fn default_cos()->i32{crate::compositor::ROT_Q}
#[derive(Deserialize)]
struct Input{src_width:u32,src_height:u32,x:i32,y:i32,width:u32,height:u32,opacity:u8,#[serde(default="default_cos")]cos_q:i32,#[serde(default)]sin_q:i32,#[serde(default)]color:crate::color::Matrix,#[serde(default)]blend_code:u32,#[serde(default)]raster:crate::raster::Raster}
#[wasm_bindgen]
pub struct BrowserProject{project:Project,titles:std::collections::BTreeMap<String,crate::title::TitleRaster>,caption_cache:std::collections::VecDeque<(u32,[u8;32],CaptionRaster)>}
#[wasm_bindgen]
impl BrowserProject{
    #[wasm_bindgen(constructor)]
    pub fn new(json:&str)->std::result::Result<BrowserProject,JsValue>{js((||{let project:Project=serde_json::from_str(json)?;project.validate()?;Ok(Self{project,titles:std::collections::BTreeMap::new(),caption_cache:std::collections::VecDeque::new()})})())}
    pub fn standard(width:u32,height:u32,seconds:u32)->std::result::Result<BrowserProject,JsValue>{Self::empty(width,height,Rate::STANDARD.num,seconds)}
    pub fn empty(width:u32,height:u32,fps:u32,seconds:u32)->std::result::Result<BrowserProject,JsValue>{js((||{let project=Project::new(width,height,Rate{num:fps,den:1},i64::from(seconds)*crate::TICKS_PER_SECOND);project.validate()?;Ok(Self{project,titles:std::collections::BTreeMap::new(),caption_cache:std::collections::VecDeque::new()})})())}
    pub fn json(&self)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string_pretty(&self.project)?))())}
    pub fn apply(&mut self,json:&str)->std::result::Result<(),JsValue>{js((||{let edits:Vec<Edit>=serde_json::from_str(json)?;self.project.apply(&edits)?;self.caption_cache.clear();if edits.iter().any(|e|matches!(e,Edit::SetGenerator{..}|Edit::AddAsset{..}|Edit::RelinkAsset{..})){self.titles.clear();}Ok(())})())}
    pub fn clip_action(&self,id:&str,request:&str)->std::result::Result<String,JsValue>{
        js((||Ok(serde_json::to_string(&editor_interface::plan(&self.project,id,serde_json::from_str(request)?)?)?))())
    }
    pub fn outgoing_cut(&self,id:&str)->std::result::Result<String,JsValue>{
        js((||{
            let c=self.project.clips.iter().find(|c|c.id==id).context("Unknown clip")?;
            Ok(serde_json::to_string(&(editor_interface::outgoing(&self.project,c),editor_interface::TRANSITIONS))?)
        })())
    }
    pub fn timeline_drag(&self,id:&str,kind:&str,desired:f64,track:i32,threshold:f64,playhead:f64,snap:bool)->std::result::Result<String,JsValue>{js((||{
        let kind:crate::timeline::DragKind=serde_json::from_value(serde_json::Value::String(kind.into()))?;
        if !desired.is_finite()||desired.abs()>9007199254740991.0||desired.fract()!=0.0{bail!("Invalid drag time")}
        Ok(serde_json::to_string(&crate::timeline::drag(&self.project,id,kind,desired as i64,track,tick_value(threshold)?,tick_value(playhead)?,snap)?)?)
    })())}
    pub fn capture_preset(&self,clip:&str,id:&str,name:&str)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string_pretty(&crate::presets::Catalog::capture(&self.project,clip,id,name)?)?))())}
    pub fn preset_edits(&self,catalog:&str,clip:&str,id:&str,offset:f64,length:f64,replace:bool)->std::result::Result<String,JsValue>{js((||{
        if !offset.is_finite()||!length.is_finite()||offset.fract()!=0.0||length.fract()!=0.0||offset.abs()>9007199254740991.0||length.abs()>9007199254740991.0{bail!("Invalid preset timing")}
        let catalog:crate::presets::Catalog=serde_json::from_str(catalog)?;
        Ok(serde_json::to_string(&catalog.edits(&self.project,clip,id,offset as i64,length as i64,replace)?)?)
    })())}
    pub fn preset_layer_edits(&self,catalog:&str,clip:&str,id:&str,layer:&str,offset:f64,length:f64,settings:&str)->std::result::Result<String,JsValue>{js((||{
        let catalog:crate::presets::Catalog=serde_json::from_str(catalog)?;
        let settings:crate::animation::LayerSettings=serde_json::from_str(settings)?;
        Ok(serde_json::to_string(&catalog.layer_edits(&self.project,clip,id,layer,tick_value(offset)?,tick_value(length)?,settings)?)?)
    })())}
    pub fn capture_stack(&self,clip:&str,id:&str,name:&str)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string_pretty(&crate::presets::Catalog::capture_stack(&self.project,clip,id,name)?)?))())}
    pub fn stack_edits(&self,catalog:&str,clip:&str,id:&str,prefix:&str,offset:f64,length:f64)->std::result::Result<String,JsValue>{js((||{
        if !offset.is_finite()||!length.is_finite()||offset.fract()!=0.0||length.fract()!=0.0||offset.abs()>9007199254740991.0||length.abs()>9007199254740991.0{bail!("Invalid stack timing")}
        let catalog:crate::presets::Catalog=serde_json::from_str(catalog)?;
        Ok(serde_json::to_string(&catalog.stack_edits(&self.project,clip,id,prefix,offset as i64,length as i64)?)?)
    })())}
    pub fn motion_layers(&self,clip:&str)->std::result::Result<String,JsValue>{js((||{
        let c=self.project.clips.iter().find(|c|c.id==clip).context("Unknown clip")?;
        Ok(serde_json::to_string(&c.motion_layers())?)
    })())}
    pub fn delivery_ticks(&self,frame:u32,num:u32,den:u32,start:f64,end:f64)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::temporal::export_ticks(&self.project,u64::from(frame),Rate{num,den},tick_value(start)?,tick_value(end)?)?)?))())}
    pub fn frame_ticks(&self,frame:u32)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::temporal::frame_ticks(&self.project,u64::from(frame))?)?))())}
    pub fn process_source(&self,id:&str,tick:f64,sw:u32,sh:u32,rgba:Vec<u8>)->std::result::Result<Vec<u8>,JsValue>{
        js((||{
            let t=tick_value(tick)?;
            let c=self.project.clips.iter().find(|c|c.id==id).context("Missing clip")?;
            if t<c.start||t>=c.end().context("Invalid clip")?||sw==0||sh==0||sw>16384||sh>16384||rgba.len()!=sw as usize*sh as usize*4{bail!("Invalid source effect input")}
            let img=RgbaImage::from_raw(sw,sh,rgba).context("Invalid source")?;
            Ok(c.filter_source(img,t-c.start)?.into_raw())
        })())
    }
    /// Only the workspace preview uses this path. Export uses process_source.
    pub fn draft_source(&self,id:&str,tick:f64,sw:u32,sh:u32,rgba:Vec<u8>,divisor:u32)->std::result::Result<Vec<u8>,JsValue>{
        js((||{
            let t=tick_value(tick)?;
            let c=self.project.clips.iter().find(|c|c.id==id).context("Missing clip")?;
            if t<c.start||t>=c.end().context("Invalid clip")?||sw==0||sh==0||sw>16384||sh>16384||rgba.len()!=sw as usize*sh as usize*4||!matches!(divisor,2|4){bail!("Invalid draft input")}
            let img=RgbaImage::from_raw(sw,sh,rgba).context("Invalid source")?;
            let img=crate::draft_size::filtered(c,img,t-c.start,divisor)?;
            let mut data=Vec::with_capacity(img.as_raw().len()+8);
            data.extend_from_slice(&img.width().to_le_bytes());
            data.extend_from_slice(&img.height().to_le_bytes());
            data.extend_from_slice(img.as_raw());
            Ok(data)
        })())
    }
    /// Surface coordinates use the current composition size, including a delivery variant.
    pub fn project_surface(&self,id:&str,tick:f64,sw:u32,sh:u32,rgba:Vec<u8>)->std::result::Result<Vec<u8>,JsValue>{
        js((||{
            let t=tick_value(tick)?;
            let c=self.project.clips.iter().find(|c|c.id==id).context("Missing clip")?;
            if t<c.start||t>=c.end().context("Invalid clip")? {bail!("Inactive surface clip")}
            let pin=c.surface.as_ref().context("Missing surface")?;
            if sw==0||sh==0||sw>16384||sh>16384||rgba.len()!=sw as usize*sh as usize*4 {bail!("Invalid RGBA surface input")}
            let img=RgbaImage::from_raw(sw,sh,rgba).context("Invalid surface image")?;
            Ok(crate::surface::project(img,self.project.width,self.project.height,pin,t-c.start,c.sampling)?.into_raw())
        })())
    }
    pub fn surface_corners(&self,id:&str,local:f64)->std::result::Result<String,JsValue>{
        js((||{
            let c=self.project.clips.iter().find(|c|c.id==id).context("Missing clip")?;
            let p=c.surface.as_ref().context("Missing surface")?;
            Ok(serde_json::to_string(&p.at(tick_value(local)?)?)?)
        })())
    }
    pub fn plan_at(&self,tick:f64)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&frame_plan::samples_at(&self.project,tick_value(tick)?)?)?))())}
    pub fn geometry_at(&self,tick:f64,clip:&str,width:u32,height:u32)->std::result::Result<String,JsValue>{js((||{let sample=frame_plan::samples_at(&self.project,tick_value(tick)?)?.into_iter().find(|s|s.clip==clip).context("Clip is not active")?;Ok(serde_json::to_string(&sample.geometry(self.project.width,self.project.height,width,height)?)?)})())}
    /// Scale timeline-pixel translations with the fitted composition canvas.
    /// Isolated delivery raster cache; original project and generator settings stay unchanged.
    pub fn delivery_variant(&self,width:u32,height:u32)->std::result::Result<BrowserProject,JsValue>{js((||{
        let mut project=self.project.clone();
        let scale=(f64::from(width)/f64::from(project.width)).min(f64::from(height)/f64::from(project.height));
        project.width=width;project.height=height;
        for asset in project.assets.values_mut(){if let Some(g)=&mut asset.generator{*g=g.for_delivery_scale(scale)?;}}
        project.validate()?;Ok(Self{project,titles:std::collections::BTreeMap::new(),caption_cache:std::collections::VecDeque::new()})
    })())}
    pub fn geometry_at_size(&self,tick:f64,clip:&str,sw:u32,sh:u32,cw:u32,ch:u32)->std::result::Result<String,JsValue>{js((||{
        if cw==0||ch==0||cw>16384||ch>16384{bail!("Invalid delivery canvas")}
        let mut sample=frame_plan::samples_at(&self.project,tick_value(tick)?)?.into_iter().find(|s|s.clip==clip).context("Clip is not active")?;
        sample.x*=f64::from(cw)/f64::from(self.project.width);sample.y*=f64::from(ch)/f64::from(self.project.height);
        Ok(serde_json::to_string(&sample.geometry(cw,ch,sw,sh)?)?)
    })())}
    pub fn plan(&self,frame:u32)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&frame_plan::samples(&self.project,u64::from(frame))?)?))())}
    pub fn geometry(&self,frame:u32,clip:&str,width:u32,height:u32)->std::result::Result<String,JsValue>{js((||{let sample=frame_plan::samples(&self.project,u64::from(frame))?.into_iter().find(|s|s.clip==clip).context("Clip is not active")?;Ok(serde_json::to_string(&sample.geometry(self.project.width,self.project.height,width,height)?)?)})())}
    pub fn audible_tracks(&self)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&self.project.clips.iter().map(|c|c.track).filter(|&t|self.project.track_audible(t)).collect::<std::collections::BTreeSet<_>>())?))())}
    pub fn silence_plan(&self,clip:&str,options:&str,pcm:&[f32])->std::result::Result<String,JsValue>{js((||{
        let opts:crate::silence::Options=serde_json::from_str(options)?;
        let (first,last)=crate::silence::source_range(&self.project,clip)?;
        let expected=usize::try_from(last-first)?.checked_mul(2).context("Silence analysis size overflow")?;
        if pcm.len()!=expected{bail!("Decoded audio does not cover the selected clip")}
        let plan=crate::silence::analyze(&self.project,clip,&opts,|at,n|{
            let offset=usize::try_from(at-first)?.checked_mul(2).context("PCM offset overflow")?;
            Ok(pcm.get(offset..offset+n*2).context("Missing PCM")?.to_vec())
        })?;
        Ok(serde_json::to_string(&plan)?)
    })())}
    pub fn audio_plan(&self,start:u32,frames:u32)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::audio::plan(&self.project,u64::from(start),u64::from(frames))?)?))())}
    pub fn mix_audio(&self,start:u32,frames:u32,pcm:&[f32],lengths:&[u32])->std::result::Result<Vec<f32>,JsValue>{js((||{
        let mut offset=0usize;let mut index=0usize;
        let result=crate::audio::mix(&self.project,u64::from(start),frames as usize,|_|{
            let len=*lengths.get(index).context("Missing PCM length")? as usize;
            let end=offset.checked_add(len).context("PCM size overflow")?;
            let samples=pcm.get(offset..end).context("Missing PCM samples")?.to_vec();index+=1;offset=end;Ok(samples)
        })?;
        if offset!=pcm.len()||index!=lengths.len(){bail!("Extra PCM input")}
        Ok(result)
    })())}
    pub fn mix_audio_float(&self,start:u32,frames:u32,pcm:&[f32],lengths:&[u32])->std::result::Result<Vec<f32>,JsValue>{js((||{
        let mut offset=0usize;let mut index=0usize;
        let result=crate::audio::mix_float(&self.project,u64::from(start),frames as usize,|_|{
            let len=*lengths.get(index).context("Missing PCM length")? as usize;
            let end=offset.checked_add(len).context("PCM size overflow")?;
            let samples=pcm.get(offset..end).context("Missing PCM samples")?.to_vec();index+=1;offset=end;Ok(samples)
        })?;
        if offset!=pcm.len()||index!=lengths.len(){bail!("Extra PCM input")}
        Ok(result)
    })())}
    pub fn mix_audio_raw(&self,start:u32,frames:u32,pcm:&[f32],lengths:&[u32])->std::result::Result<Vec<f64>,JsValue>{js((||{
        let mut offset=0usize;let mut index=0usize;
        let result=crate::audio::mix_unclamped(&self.project,u64::from(start),frames as usize,|_|{
            let len=*lengths.get(index).context("Missing PCM length")? as usize;
            let end=offset.checked_add(len).context("PCM size overflow")?;
            let samples=pcm.get(offset..end).context("Missing PCM samples")?.to_vec();index+=1;offset=end;Ok(samples)
        })?;
        if offset!=pcm.len()||index!=lengths.len(){bail!("Extra PCM input")}
        Ok(result)
    })())}
    pub fn generated_rgba(&self,asset:&str,tick:f64)->std::result::Result<Vec<u8>,JsValue>{js((||{
        if !tick.is_finite()||tick<0.0||tick>9007199254740991.0||tick.fract()!=0.0{bail!("Invalid generator time")}
        let g=self.project.assets.get(asset).and_then(|a|a.generator.as_ref()).context("Unknown generated asset")?;
        let img=g.render(tick as i64)?;let mut out=Vec::with_capacity(8+img.as_raw().len());out.extend(img.width().to_le_bytes());out.extend(img.height().to_le_bytes());out.extend(img.into_raw());Ok(out)
    })())}
    pub fn generated_title_rgba(&mut self,asset:&str,tick:f64,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{js((||{
        let tick=tick_value(tick)?;
        let g=self.project.assets.get(asset).and_then(|a|a.generator.as_ref()).context("Unknown generated asset")?;
        let spec=g.title.as_ref().context("Asset is not a title")?;
        let meta=crate::fonts::info(font)?;if meta.id!=spec.font_id{bail!("Title font hash mismatch")}
        if !self.titles.contains_key(asset){
            let raster=crate::title::TitleRaster::new(spec,g.width,g.height,font)?;
            if self.titles.values().map(|r|r.memory_bytes()).sum::<usize>()+raster.memory_bytes()>64*1024*1024{self.titles.clear();}
            self.titles.insert(asset.into(),raster);
        }
        let img=self.titles[asset].render_at(tick);
        let mut out=Vec::with_capacity(8+img.as_raw().len());out.extend(img.width().to_le_bytes());out.extend(img.height().to_le_bytes());out.extend(img.into_raw());Ok(out)
    })())}
    pub fn caption_edits(&self,transcript:&str,options:&str,font:&[u8],clip_id:&str,allow_experimental:bool)->std::result::Result<String,JsValue>{js((||{
        let clip=if clip_id.is_empty(){None}else{Some(clip_id)};
        let mut opts:crate::captions::GroupOptions=serde_json::from_str(options)?;
        let info=crate::fonts::info(font)?;
        if opts.font_id.as_ref().is_some_and(|id|id!=&info.id){anyhow::bail!("Caption font hash mismatch")}
        opts.font_id=Some(info.id);
        let edits=crate::captions::import_edits(&self.project,transcript,clip,allow_experimental,&opts)?;
        for edit in &edits{if let Edit::AddCaption{caption}|Edit::AddLinkedCaption{caption,..}=edit{CaptionRaster::from_bytes(caption,font,self.project.width,self.project.height)?;}}
        Ok(serde_json::to_string(&edits)?)
    })())}
    pub fn caption_rgba(&mut self,index:u32,frame:u32,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{
        let tick=js(self.project.fps.frame_tick(u64::from(frame)))?;self.caption_at(index,tick as f64,font)
    }
    pub fn caption_at(&mut self,index:u32,tick:f64,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{self.caption_layer(index,tick,font,false)}
    pub fn caption_spill_at(&mut self,index:u32,tick:f64,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{self.caption_layer(index,tick,font,true)}
    fn caption_layer(&mut self,index:u32,tick:f64,font:&[u8],spill:bool)->std::result::Result<Vec<u8>,JsValue>{js((||{
        let cap=self.project.captions.get(index as usize).context("Caption index")?;
        let tick=tick_value(tick)?;
        if tick<cap.words[0].start||tick>=cap.words.last().unwrap().end{return Ok(vec![])}
        // Cache bounded glyph coverage and strokes across frames. Font bytes
        // remain part of the key even for a caption using the default font.
        use sha2::{Digest,Sha256};
        let hash:[u8;32]=Sha256::digest(font).into();
        let entry=if let Some(i)=self.caption_cache.iter().position(|(idx,h,_)|*idx==index&&*h==hash){
            self.caption_cache.remove(i).unwrap()
        }else{
            (index,hash,CaptionRaster::from_bytes(cap,font,self.project.width,self.project.height)?)
        };
        let img=if spill{entry.2.light_spill_at(tick)}else{Some(entry.2.render_at(tick))};
        while self.caption_cache.len()>=2{self.caption_cache.pop_front();}
        self.caption_cache.push_back(entry);
        let Some(img)=img else{return Ok(vec![])};
        let mut out=Vec::with_capacity(8+img.as_raw().len());out.extend(img.width().to_le_bytes());out.extend(img.height().to_le_bytes());out.extend(img.into_raw());Ok(out)
    })())}
}
#[wasm_bindgen]
pub fn bundled_fonts()->std::result::Result<String,JsValue>{
    js((||{
        let mut entries=vec![];
        for (index,(path,bytes)) in crate::fonts::BUNDLED_FONTS.iter().enumerate(){
            if let Ok(info)=crate::fonts::info(bytes){entries.push(serde_json::json!({"index":index,"path":path,"info":info}));}
        }
        Ok(serde_json::to_string(&entries)?)
    })())
}
#[wasm_bindgen]
pub fn bundled_font_bytes(index:u32)->std::result::Result<Vec<u8>,JsValue>{
    js((||Ok(crate::fonts::BUNDLED_FONTS.get(index as usize).context("Unknown bundled font")?.1.to_vec()))())
}
#[wasm_bindgen]
pub fn font_info(font:&[u8])->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::fonts::info(font)?)?))())}
#[wasm_bindgen]
pub fn compositor_shader()->String{include_str!("composite.wgsl").into()}
#[wasm_bindgen]
pub fn composite_cpu(width:u32,height:u32,geometry:&str,rgba:&[u8])->std::result::Result<Vec<u8>,JsValue>{
    composite_cpu_with_alpha(width,height,geometry,rgba,false)
}
#[wasm_bindgen]
pub fn composite_cpu_with_alpha(width:u32,height:u32,geometry:&str,rgba:&[u8],transparent:bool)->std::result::Result<Vec<u8>,JsValue>{
    js((||{
        let inputs:Vec<Input>=serde_json::from_str(geometry)?;
        if inputs.len()>256{bail!("Too many layers")}
        let mut offset=0usize;let mut images=vec![];
        for i in &inputs{
            if i.src_width==0||i.src_height==0||i.src_width>16384||i.src_height>16384{bail!("Invalid source dimensions")}
            let len=usize::try_from(u64::from(i.src_width)*u64::from(i.src_height)*4)?;
            let end=offset.checked_add(len).context("Layer size overflow")?;
            let data=rgba.get(offset..end).context("Truncated layer pixels")?;
            images.push(RgbaImage::from_raw(i.src_width,i.src_height,data.to_vec()).context("Invalid image")?);offset=end;
        }
        if offset!=rgba.len(){bail!("Extra layer bytes")}
        let layers:Vec<_>=images.iter().zip(inputs.iter()).map(|(image,i)|Ok(Layer{image,x:i.x,y:i.y,width:i.width,height:i.height,opacity:i.opacity,cos_q:i.cos_q,sin_q:i.sin_q,color:i.color,blend:crate::color::BlendMode::from_code(i.blend_code)?,raster:i.raster})).collect::<Result<Vec<_>>>()?;
        Ok(crate::compositor::cpu_with_alpha(width,height,&layers,transparent)?.into_raw())
    })())
}

#[wasm_bindgen]
pub fn preset_catalog()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::presets::Catalog::bundled()?)?))())}
#[wasm_bindgen]
pub fn merge_presets(catalog:&str,pack:&str)->std::result::Result<String,JsValue>{js((||{let mut c:crate::presets::Catalog=serde_json::from_str(catalog)?;c.merge(serde_json::from_str(pack)?)?;Ok(serde_json::to_string(&c)?)})())}
#[wasm_bindgen]
pub fn sample_curve(curve:&str,tick:f64)->std::result::Result<f64,JsValue>{js((||{let c:crate::animation::Curve=serde_json::from_str(curve)?;if !c.valid()||!tick.is_finite()||tick.abs()>9007199254740991.0{bail!("Invalid curve or time")}Ok(c.sample(tick.round() as i64))})())}
#[wasm_bindgen]
pub fn sample_base_curve(curve:&str,tick:f64)->std::result::Result<f64,JsValue>{js((||{let c:crate::animation::Curve=serde_json::from_str(curve)?;if !c.valid()||!tick.is_finite()||tick.abs()>9007199254740991.0{bail!("Invalid curve or time")}Ok(c.base_sample(tick.round() as i64))})())}
#[wasm_bindgen]
pub fn sample_easing(easing:&str,count:u32)->std::result::Result<Vec<f64>,JsValue>{js((||{let e:crate::animation::Easing=serde_json::from_str(easing)?;if !e.valid()||!(2..=4096).contains(&count){bail!("Invalid easing or sample count")}Ok((0..count).map(|i|e.sample(i as f64/(count-1) as f64)).collect())})())}

#[wasm_bindgen]
pub fn animation_properties()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::Property::ALL.iter().map(|p|{let(min,max)=p.range();serde_json::json!({"id":p,"name":p.label(),"min":min,"max":max,"path":p.path()})}).collect::<Vec<_>>())?))())}

#[wasm_bindgen]
pub fn blend_modes()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::color::BlendMode::ALL.iter().map(|m|serde_json::json!({"id":m,"name":m.label(),"code":*m as u32})).collect::<Vec<_>>())?))())}

#[wasm_bindgen]
pub fn raster_options()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&serde_json::json!({"sampling":crate::raster::Sampling::ALL.iter().map(|m|serde_json::json!({"id":m,"name":m.label()})).collect::<Vec<_>>(),"masks":crate::raster::MaskKind::ALL.iter().map(|m|serde_json::json!({"id":m,"name":m.label()})).collect::<Vec<_>>()}))?))())}

#[wasm_bindgen]
pub fn title_preview(spec:&str,width:u32,height:u32,tick:f64,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{js((||{
    let title:crate::title::Title=serde_json::from_str(spec)?;
    let raster=crate::title::TitleRaster::new(&title,width,height,font)?;
    let img=raster.render_at(tick_value(tick)?);
    Ok(img.into_raw())
})())}
#[wasm_bindgen]
pub fn generator_options()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&serde_json::json!({"default":crate::generator::Generator::default(),"title_default":crate::title::Title::default(),"shapes":crate::generator::Shape::ALL.iter().map(|m|serde_json::json!({"id":m,"name":m.label()})).collect::<Vec<_>>(),"fills":crate::generator::FillKind::ALL.iter().map(|m|serde_json::json!({"id":m,"name":m.label()})).collect::<Vec<_>>()}))?))())}

#[wasm_bindgen]
pub struct BrowserAccumulator{inner:Option<crate::temporal::Accumulator>}
#[wasm_bindgen]
impl BrowserAccumulator{
 #[wasm_bindgen(constructor)]
 pub fn new(w:u32,h:u32,samples:u8)->std::result::Result<BrowserAccumulator,JsValue>{js((||Ok(Self{inner:Some(crate::temporal::Accumulator::new(w,h,samples)?)}))())}
 pub fn with_alpha(w:u32,h:u32,samples:u8)->std::result::Result<BrowserAccumulator,JsValue>{js((||Ok(Self{inner:Some(crate::temporal::Accumulator::new_with_alpha(w,h,samples,true)?)}))())}
 pub fn add(&mut self,rgba:&[u8])->std::result::Result<(),JsValue>{js((||self.inner.as_mut().context("Accumulator finished")?.add(rgba))())}
 pub fn finish(&mut self)->std::result::Result<Vec<u8>,JsValue>{js((||self.inner.take().context("Accumulator finished")?.finish())())}
}

#[wasm_bindgen]
pub fn scope_rgba(mode:&str,w:u32,h:u32,rgba:&[u8])->std::result::Result<Vec<u8>,JsValue>{js((||{
 let mode:crate::scopes::Scope=serde_json::from_value(serde_json::Value::String(mode.into()))?;
 let img=crate::scopes::render(mode,w,h,rgba)?;let mut out=Vec::with_capacity(8+img.as_raw().len());out.extend(img.width().to_le_bytes());out.extend(img.height().to_le_bytes());out.extend(img.into_raw());Ok(out)
})())}
#[wasm_bindgen]
pub fn scope_options()->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&crate::scopes::Scope::ALL.iter().map(|s|serde_json::json!({"id":s,"name":s.label()})).collect::<Vec<_>>())?))())}

#[wasm_bindgen]
pub fn audio_peaks(pcm:&[f32],bins:u32)->std::result::Result<Vec<f32>,JsValue>{js(crate::audio::peak_envelope(pcm,bins as usize))}

#[wasm_bindgen]
pub fn sample_easing_speed(easing:&str,count:u32)->std::result::Result<Vec<f64>,JsValue>{js((||{let e:crate::animation::Easing=serde_json::from_str(easing)?;if !e.valid()||!(2..=4096).contains(&count){bail!("Invalid easing or sample count")}Ok(e.speed_samples(count as usize))})())}
#[wasm_bindgen]
pub fn sample_curve_range(curve:&str,start:f64,end:f64,count:u32)->std::result::Result<Vec<f64>,JsValue>{js((||{
 let c:crate::animation::Curve=serde_json::from_str(curve)?;let a=tick_value(start)?;let b=tick_value(end)?;
 if !c.valid()||b<a||!(2..=4096).contains(&count){bail!("Invalid curve sampling range")}
 Ok((0..count).map(|i|c.sample(a+((i128::from(b-a)*i128::from(i))/i128::from(count-1)) as i64)).collect())
})())}


#[wasm_bindgen]
pub struct PortableAnimation{inner:crate::animated_image::Animation}
#[wasm_bindgen]
impl PortableAnimation{
 #[wasm_bindgen(constructor)]
 pub fn new(bytes:&[u8])->std::result::Result<PortableAnimation,JsValue>{js((||Ok(Self{inner:crate::animated_image::Animation::decode(bytes)?}))())}
 pub fn duration_ticks(&self)->f64{self.inner.duration() as f64}
 pub fn width(&self)->u32{self.inner.dimensions().0}
 pub fn height(&self)->u32{self.inner.dimensions().1}
 pub fn rgba(&self,tick:f64)->std::result::Result<Vec<u8>,JsValue>{js((||Ok(self.inner.frame(tick_value(tick)?).as_raw().clone()))())}
}


#[wasm_bindgen]
pub struct WebpAnimationWriter{inner:Option<crate::webp_animation::Writer>,num:u32,den:u32,frame:u64}
#[wasm_bindgen]
impl WebpAnimationWriter{
 #[wasm_bindgen(constructor)]
 pub fn new(w:u32,h:u32,num:u32,den:u32)->std::result::Result<WebpAnimationWriter,JsValue>{js((||{crate::webp_animation::frame_ms(0,num,den)?;Ok(Self{inner:Some(crate::webp_animation::Writer::new(w,h)?),num,den,frame:0})})())}
 pub fn add(&mut self,rgba:&[u8])->std::result::Result<(),JsValue>{js((||{let ms=crate::webp_animation::frame_ms(self.frame,self.num,self.den)?;self.inner.as_mut().context("WebP writer finished")?.add(rgba,ms)?;self.frame+=1;Ok(())})())}
 pub fn finish(&mut self)->std::result::Result<Vec<u8>,JsValue>{js((||self.inner.take().context("WebP writer finished")?.finish())())}
}


#[wasm_bindgen]
pub struct MasterAudioProcessor{inner:crate::master_audio::Processor}
#[wasm_bindgen]
impl MasterAudioProcessor{
 #[wasm_bindgen(constructor)]
 pub fn new(settings:&str)->std::result::Result<MasterAudioProcessor,JsValue>{js((||{let settings:crate::master_audio::Settings=serde_json::from_str(settings)?;Ok(Self{inner:crate::master_audio::Processor::new(&settings)?})})())}
 pub fn process(&mut self,pcm:&[f64],headroom:bool)->std::result::Result<Vec<f32>,JsValue>{js((||{
 let mut samples=pcm.to_vec();self.inner.process(&mut samples)?;
 let limit=if headroom{f32::MAX as f64}else{1.0};Ok(samples.into_iter().map(|v|v.clamp(-limit,limit) as f32).collect())
 })())}
}


#[wasm_bindgen]
pub struct BrowserAudioMixer{project:Project,mixer:crate::audio::TimelineMixer}
#[wasm_bindgen]
impl BrowserAudioMixer{
 #[wasm_bindgen(constructor)]
 pub fn new(project_json:&str)->std::result::Result<BrowserAudioMixer,JsValue>{js((||{
    let project:Project=serde_json::from_str(project_json)?;project.validate()?;
    let mixer=crate::audio::TimelineMixer::new(&project)?;Ok(Self{project,mixer})
 })())}
 pub fn effects_active(&self)->bool{crate::audio::effects_active(&self.project)}
 pub fn block(&mut self,start:u32,frames:u32,pcm:&[f32],lengths:&[u32],headroom:bool)->std::result::Result<Vec<f32>,JsValue>{js((||{
    let mut offset=0usize;let mut index=0usize;
    let result=self.mixer.block(&self.project,u64::from(start),frames as usize,|_|{
      let len=*lengths.get(index).context("Missing PCM length")? as usize;
      let end=offset.checked_add(len).context("PCM size overflow")?;
      let data=pcm.get(offset..end).context("Missing PCM samples")?.to_vec();index+=1;offset=end;Ok(data)
    })?;
    if offset!=pcm.len()||index!=lengths.len(){bail!("Extra PCM input")}
    let limit=if headroom{f32::MAX as f64}else{1.0};Ok(result.into_iter().map(|v|v.clamp(-limit,limit) as f32).collect())
 })())}
}

#[wasm_bindgen]
pub fn rhythm_analysis(pcm:&[f32])->std::result::Result<String,JsValue>{
    js((||Ok(serde_json::to_string(&crate::rhythm::analyze(pcm,2,48000)?)?))())
}
#[wasm_bindgen]
impl BrowserProject{
    pub fn montage(&self,ids:&str,ticks:&str,track:i32,prefix:&str)->std::result::Result<String,JsValue>{
        js((||Ok(serde_json::to_string(&crate::rhythm::montage(&self.project,&serde_json::from_str::<Vec<String>>(ids)?,&serde_json::from_str::<Vec<i64>>(ticks)?,track,prefix)?)?))())
    }
}

#[wasm_bindgen]
pub struct SubjectTracker(crate::follow::Guided);
#[wasm_bindgen]
impl SubjectTracker {
    pub fn step(&mut self, rgb: &[u8]) -> std::result::Result<bool, JsValue> {
        js(self.0.step(rgb))
    }
    pub fn path(&self) -> std::result::Result<String, JsValue> {
        js(serde_json::to_string(&self.0.report).map_err(Into::into))
    }
}
#[wasm_bindgen]
impl BrowserProject {
    pub fn tracking_size(&self) -> Vec<u32> {
        let (w,h) = crate::follow::resolution(&self.project);
        vec![w as u32,h as u32]
    }
    pub fn begin_tracking(&self, first: u32, rect: &str, rgb: &[u8]) -> std::result::Result<SubjectTracker, JsValue> {
        self.begin_guided(first, rect, rgb, 0)
    }
    pub fn correct_tracking(&self, tracker: &mut SubjectTracker, guide: &str, rgb: &[u8]) -> std::result::Result<(), JsValue> {
        js((|| tracker.0.correct(&self.project, serde_json::from_str(guide)?, rgb))())
    }
    pub fn begin_guided(&self, first: u32, rect: &str, rgb: &[u8], gap: u32) -> std::result::Result<SubjectTracker, JsValue> {
        js((|| {
            let rect = serde_json::from_str(rect)?;
            Ok(SubjectTracker(crate::follow::Guided::new(&self.project, first.into(), rect, rgb, gap as usize)?))
        })())
    }
    pub fn tracking_edits(&self, tracker: &SubjectTracker, source: &str, id: &str, output: &str) -> std::result::Result<String, JsValue> {
        js((|| {
            let ops = tracker.0.edits(&self.project, source, id, serde_json::from_str(output)?)?;
            Ok(serde_json::to_string(&ops)?)
        })())
    }
}

#[wasm_bindgen]
pub fn pack_mask(alpha:&[u8])->std::result::Result<String,JsValue>{
    js(crate::roto::encode(alpha))
}
#[wasm_bindgen]
pub fn unpack_mask(encoded:&str, pixels:u32)->std::result::Result<Vec<u8>,JsValue>{
    js(crate::roto::decode(encoded,pixels as usize))
}

#[wasm_bindgen]
pub fn workspace_colors()->String{
    editor_interface::palette::TOKENS.iter().map(|(name,rgb)|format!("--{name}:#{rgb:06x};")).collect()
}
