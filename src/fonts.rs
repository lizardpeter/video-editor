//! Application-owned font assets. No system font discovery or implicit fallback.
use anyhow::{bail,Context,Result};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{fs,io::Write,path::{Path,PathBuf}};
pub const FUTURA_OTF:&[u8]=include_bytes!("../fonts/bundled/Futura Condensed Extra Bold.otf");
pub const FUTURA_ID:&str="7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6";
const MAX_FONT:u64=64*1024*1024;
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct FontInfo {pub id:String,pub family:String,pub style:String,pub glyphs:u16,pub units_per_em:u16}
#[derive(Debug,Serialize)]
pub struct Glyph {pub id:u32,pub cluster:u32,pub x_advance:i32,pub y_advance:i32,pub x_offset:i32,pub y_offset:i32}
#[cfg(not(target_arch="wasm32"))]
pub struct Library {root:PathBuf}
fn id(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
pub fn info(bytes:&[u8])->Result<FontInfo>{
    if bytes.len() as u64>MAX_FONT || ttf_parser::fonts_in_collection(bytes).is_some(){bail!("Invalid font size or font collection")}
    let face=ttf_parser::Face::parse(bytes,0).map_err(|e|anyhow::anyhow!("Invalid font: {e:?}"))?;
    let name=|kind|face.names().into_iter().filter(|n|n.name_id==kind).find_map(|n|n.to_string());
    Ok(FontInfo{id:id(bytes),family:name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(||name(ttf_parser::name_id::FAMILY)).unwrap_or_else(||"Unnamed".into()),style:name(ttf_parser::name_id::TYPOGRAPHIC_SUBFAMILY).or_else(||name(ttf_parser::name_id::SUBFAMILY)).unwrap_or_else(||"Regular".into()),glyphs:face.number_of_glyphs(),units_per_em:face.units_per_em()})
}
#[cfg(not(target_arch="wasm32"))]
fn read_font(path:&Path)->Result<Vec<u8>>{let m=fs::metadata(path)?;if !m.is_file()||m.len()>MAX_FONT{bail!("Invalid font file size/type")}Ok(fs::read(path)?)}
fn valid_id(id:&str)->bool{id.len()==64&&id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
#[cfg(not(target_arch="wasm32"))]
impl Library{
    pub fn portable()->Result<Self>{let exe=std::env::current_exe()?;Ok(Self::new(exe.parent().context("No executable directory")?.join("fonts")))}
    pub fn new(root:PathBuf)->Self{Self{root}}
    pub fn import(&self,path:&Path)->Result<FontInfo>{
        let bytes=read_font(path)?;
        self.import_bytes(&bytes)
    }
    pub fn install_bundled(&self)->Result<FontInfo>{
        let meta=info(FUTURA_OTF)?;
        if meta.id!=FUTURA_ID{bail!("Bundled font checksum mismatch")}
        self.import_bytes(FUTURA_OTF)
    }
    pub fn import_bytes(&self,bytes:&[u8])->Result<FontInfo>{
        let meta=info(bytes)?;fs::create_dir_all(&self.root)?;
        let out=self.root.join(format!("{}.font",meta.id));
        if out.exists(){self.load(&meta.id)?;return Ok(meta)}
        let mut tmp=tempfile::NamedTempFile::new_in(&self.root)?;tmp.write_all(bytes)?;tmp.as_file().sync_all()?;
        match tmp.persist_noclobber(&out){Ok(_)=>{},Err(e) if e.error.kind()==std::io::ErrorKind::AlreadyExists=>{self.load(&meta.id)?;},Err(e)=>return Err(e.error.into())}
        Ok(meta)
    }
    pub fn load(&self,font_id:&str)->Result<Vec<u8>>{
        if !valid_id(font_id){bail!("Invalid font ID")}
        let b=read_font(&self.root.join(format!("{font_id}.font"))).with_context(||format!("Missing font {font_id} in {}",self.root.display()))?;
        if id(&b)!=font_id{bail!("Font hash mismatch: {font_id}")}
        info(&b)?;Ok(b)
    }
    pub fn default_id(&self)->Result<String>{
        let id=fs::read_to_string(self.root.join("default.txt")).context("No default font; import a font and run font-default")?.trim().to_owned();
        self.load(&id)?;Ok(id)
    }
    pub fn set_default(&self,id:&str)->Result<()>{
        self.load(id)?;
        let mut tmp=tempfile::NamedTempFile::new_in(&self.root)?;
        writeln!(tmp,"{id}")?;tmp.persist(self.root.join("default.txt")).map_err(|e|e.error)?;Ok(())
    }
    pub fn list(&self)->Result<Vec<FontInfo>>{
        if !self.root.exists(){return Ok(vec![])}
        let mut fonts=vec![];
        for entry in fs::read_dir(&self.root)?{let p=entry?.path();if p.extension().and_then(|x|x.to_str())!=Some("font"){continue}let stem=p.file_stem().and_then(|x|x.to_str()).context("Invalid library filename")?;fonts.push(info(&self.load(stem)?)?);}
        fonts.sort_by(|a,b|a.id.cmp(&b.id));Ok(fonts)
    }
    pub fn shape(&self,font_id:&str,text:&str)->Result<Vec<Glyph>>{
        let bytes=self.load(font_id)?;let face=rustybuzz::Face::from_slice(&bytes,0).context("Cannot shape font")?;
        let mut buf=rustybuzz::UnicodeBuffer::new();buf.push_str(text);buf.guess_segment_properties();
        let result=rustybuzz::shape(&face,&[],buf);
        Ok(result.glyph_infos().iter().zip(result.glyph_positions()).map(|(g,p)|Glyph{id:g.glyph_id,cluster:g.cluster,x_advance:p.x_advance,y_advance:p.y_advance,x_offset:p.x_offset,y_offset:p.y_offset}).collect())
    }
}
#[cfg(all(test,not(target_arch="wasm32")))] mod tests{
    use super::*;
    #[test]fn invalid_font_and_id(){let tmp=tempfile::tempdir().unwrap();let lib=Library::new(tmp.path().join("library"));let bad=tmp.path().join("bad.ttf");fs::write(&bad,b"bad").unwrap();assert!(lib.import(&bad).is_err());assert!(lib.load("../outside").is_err());assert!(lib.list().unwrap().is_empty());}
}
