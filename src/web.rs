//! Browser ABI: same project transactions, timeline, font rasterizer and CPU compositor.
use wasm_bindgen::prelude::*;
use anyhow::{Context,Result,bail};
use image::RgbaImage;
use serde::Deserialize;
use crate::{Project,Rate,Edit,frame_plan,compositor::{Layer,cpu},text::CaptionRaster};
fn js<T>(r:Result<T>)->std::result::Result<T,JsValue>{r.map_err(|e|JsValue::from_str(&format!("{e:#}")))}
fn default_cos()->i32{crate::compositor::ROT_Q}
#[derive(Deserialize)]
struct Input{src_width:u32,src_height:u32,x:i32,y:i32,width:u32,height:u32,opacity:u8,#[serde(default="default_cos")]cos_q:i32,#[serde(default)]sin_q:i32}
#[wasm_bindgen]
pub struct BrowserProject{project:Project}
#[wasm_bindgen]
impl BrowserProject{
    #[wasm_bindgen(constructor)]
    pub fn new(json:&str)->std::result::Result<BrowserProject,JsValue>{js((||{let project:Project=serde_json::from_str(json)?;project.validate()?;Ok(Self{project})})())}
    pub fn empty(width:u32,height:u32,fps:u32,seconds:u32)->std::result::Result<BrowserProject,JsValue>{js((||{let project=Project::new(width,height,Rate{num:fps,den:1},i64::from(seconds)*crate::TICKS_PER_SECOND);project.validate()?;Ok(Self{project})})())}
    pub fn json(&self)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string_pretty(&self.project)?))())}
    pub fn apply(&mut self,json:&str)->std::result::Result<(),JsValue>{js((||{let edits:Vec<Edit>=serde_json::from_str(json)?;self.project.apply(&edits)})())}
    pub fn plan(&self,frame:u32)->std::result::Result<String,JsValue>{js((||Ok(serde_json::to_string(&frame_plan::samples(&self.project,u64::from(frame))?)?))())}
    pub fn geometry(&self,frame:u32,clip:&str,width:u32,height:u32)->std::result::Result<String,JsValue>{js((||{let sample=frame_plan::samples(&self.project,u64::from(frame))?.into_iter().find(|s|s.clip==clip).context("Clip is not active")?;Ok(serde_json::to_string(&sample.geometry(self.project.width,self.project.height,width,height)?)?)})())}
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
    pub fn caption_rgba(&self,index:u32,frame:u32,font:&[u8])->std::result::Result<Vec<u8>,JsValue>{js((||{
        let cap=self.project.captions.get(index as usize).context("Caption index")?;
        let tick=self.project.fps.frame_tick(u64::from(frame))?;
        if tick<cap.words[0].start||tick>=cap.words.last().unwrap().end{return Ok(vec![])}
        let raster=CaptionRaster::from_bytes(cap,font,self.project.width,self.project.height)?;
        let img=raster.render(cap.words.iter().position(|w|w.start<=tick&&tick<w.end));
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
    js((||{
        let inputs:Vec<Input>=serde_json::from_str(geometry)?;
        if inputs.len()>256{bail!("Too many layers")}
        let mut offset=0usize;let mut images=vec![];
        for i in &inputs{
            let len=usize::try_from(u64::from(i.src_width)*u64::from(i.src_height)*4)?;
            let end=offset.checked_add(len).context("Layer size overflow")?;
            let data=rgba.get(offset..end).context("Truncated layer pixels")?;
            images.push(RgbaImage::from_raw(i.src_width,i.src_height,data.to_vec()).context("Invalid image")?);offset=end;
        }
        if offset!=rgba.len(){bail!("Extra layer bytes")}
        let layers:Vec<_>=images.iter().zip(inputs.iter()).map(|(image,i)|Layer{image,x:i.x,y:i.y,width:i.width,height:i.height,opacity:i.opacity,cos_q:i.cos_q,sin_q:i.sin_q}).collect();
        Ok(cpu(width,height,&layers)?.into_raw())
    })())
}
