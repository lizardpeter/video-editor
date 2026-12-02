//! Application-owned font assets. No system font discovery or implicit fallback.
use anyhow::{bail,Context,Result};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{fs,io::Write,path::{Path,PathBuf}};
include!(concat!(env!("OUT_DIR"),"/bundled_fonts.rs"));
const MAX_FONT:u64=64*1024*1024;
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct FontInfo {pub id:String,pub family:String,pub style:String,pub glyphs:u16,pub units_per_em:u16}
#[derive(Debug,Serialize)]
pub struct Glyph {pub id:u32,pub cluster:u32,pub x_advance:i32,pub y_advance:i32,pub x_offset:i32,pub y_offset:i32}
#[cfg(not(target_arch="wasm32"))]
pub struct Library {root:PathBuf,bundled:bool}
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
    pub fn portable()->Result<Self>{
        let exe=std::env::current_exe()?;
        Ok(Self{root:exe.parent().context("No executable directory")?.join("fonts"),bundled:true})
    }
    pub fn new(root:PathBuf)->Self{Self{root,bundled:false}}
    /// Discover raw font files recursively; no installation, index or filesystem writes.
    fn paths(&self)->Result<Vec<PathBuf>>{
        fn scan(dir:&Path,paths:&mut Vec<PathBuf>)->Result<()>{
            for entry in fs::read_dir(dir)?{
                let entry=entry?;let path=entry.path();let ty=entry.file_type()?;
                if ty.is_dir(){scan(&path,paths)?;}
                else if ty.is_file()&&path.extension().and_then(|s|s.to_str()).is_some_and(|s|["ttf","otf","font"].iter().any(|e|s.eq_ignore_ascii_case(e))){paths.push(path);}
            }
            Ok(())
        }
        let mut paths=vec![];
        if self.root.exists(){scan(&self.root,&mut paths)?;}
        paths.sort();Ok(paths)
    }
    pub fn load(&self,font_id:&str)->Result<Vec<u8>>{
        if !valid_id(font_id){bail!("Invalid font ID")}
        for path in self.paths()?{
            let Ok(bytes)=read_font(&path) else{continue};
            if id(&bytes)==font_id{info(&bytes)?;return Ok(bytes)}
        }
        if self.bundled{
            for (_,bytes) in BUNDLED_FONTS{if id(bytes)==font_id{info(bytes)?;return Ok(bytes.to_vec())}}
        }
        bail!("Missing font {font_id} in {}",self.root.display())
    }
    pub fn default_id(&self)->Result<String>{
        match fs::read_to_string(self.root.join("default.txt")){
            Ok(value)=>{let id=value.trim().to_owned();self.load(&id)?;Ok(id)}
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>self.list()?.into_iter().next().map(|f|f.id).context("No fonts available"),
            Err(e)=>Err(e.into()),
        }
    }
    pub fn set_default(&self,id:&str)->Result<()>{
        self.load(id)?;
        fs::create_dir_all(&self.root)?;
        let mut tmp=tempfile::NamedTempFile::new_in(&self.root)?;
        writeln!(tmp,"{id}")?;tmp.persist(self.root.join("default.txt")).map_err(|e|e.error)?;Ok(())
    }
    pub fn list(&self)->Result<Vec<FontInfo>>{
        let mut fonts=std::collections::BTreeMap::new();
        for path in self.paths()?{
            match read_font(&path).and_then(|b|info(&b)){
                Ok(meta)=>{fonts.insert(meta.id.clone(),meta);}
                Err(e)=>eprintln!("Ignoring invalid font {}: {e:#}",path.display()),
            }
        }
        if self.bundled{for (name,bytes) in BUNDLED_FONTS{
            match info(bytes){Ok(meta)=>{fonts.entry(meta.id.clone()).or_insert(meta);},Err(e)=>eprintln!("Ignoring invalid bundled font {name}: {e:#}")}
        }}
        Ok(fonts.into_values().collect())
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
    #[test]fn invalid_font_and_id(){let tmp=tempfile::tempdir().unwrap();let lib=Library::new(tmp.path().join("library"));let bad=tmp.path().join("bad.ttf");fs::write(&bad,b"bad").unwrap();fs::create_dir_all(&lib.root).unwrap();fs::copy(&bad,lib.root.join("bad.ttf")).unwrap();assert!(lib.load("../outside").is_err());assert!(lib.list().unwrap().is_empty());}
}
