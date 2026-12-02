//! Direct libav access with RAII handles and owned decoded frames.
use anyhow::{bail,Context,Result};
use std::{ffi::{CStr,CString,c_char,c_int,c_void},path::Path,ptr::NonNull};
use serde::Serialize;
#[repr(C)] #[derive(Default)]
struct Info {duration_us:i64,video:c_int,audio:c_int,width:c_int,height:c_int}
#[repr(C)]
struct Frame {data:*mut u8,width:c_int,height:c_int,stride:c_int,pts_us:i64}
extern "C" {
    fn ve_media_version()->*const c_char;
    fn ve_media_error(code:c_int,buf:*mut c_char,size:usize);
    fn ve_media_probe(path:*const c_char,out:*mut Info)->c_int;
    fn ve_decoder_open(path:*const c_char,out:*mut *mut c_void)->c_int;
    fn ve_decoder_close(decoder:*mut c_void);
    fn ve_decoder_next(decoder:*mut c_void,out:*mut Frame)->c_int;
    fn ve_frame_free(frame:*mut Frame);
}
fn checked(r:c_int)->Result<c_int>{if r<0 {let mut b=[0 as c_char;256];unsafe{ve_media_error(r,b.as_mut_ptr(),b.len())};bail!("FFmpeg error {r}: {}",unsafe{CStr::from_ptr(b.as_ptr())}.to_string_lossy())}Ok(r)}
pub fn version()->String{unsafe{CStr::from_ptr(ve_media_version())}.to_string_lossy().into_owned()}
fn verify()->Result<()> {let v=version();if v!="9.1" && !v.starts_with("9.1."){bail!("Expected FFmpeg 9.1 SDK, found {v}")}Ok(())}
fn local(path:&Path)->Result<CString>{let p=path.canonicalize()?;if !p.is_file(){bail!("Not a regular media file")}Ok(CString::new(p.to_str().context("Native backend requires UTF-8 paths")?)?)}
#[derive(Debug,Serialize)]
pub struct MediaInfo {pub duration_us:Option<i64>,pub video:bool,pub audio:bool,pub width:i32,pub height:i32}
pub fn probe(path:&Path)->Result<MediaInfo>{verify()?;let p=local(path)?;let mut out=Info::default();checked(unsafe{ve_media_probe(p.as_ptr(),&mut out)})?;Ok(MediaInfo{duration_us:(out.duration_us>0).then_some(out.duration_us),video:out.video!=0,audio:out.audio!=0,width:out.width,height:out.height})}
pub struct Decoder(NonNull<c_void>);
impl Decoder {
    pub fn open(path:&Path)->Result<Self>{verify()?;let p=local(path)?;let mut d=std::ptr::null_mut();checked(unsafe{ve_decoder_open(p.as_ptr(),&mut d)})?;Ok(Self(NonNull::new(d).context("Decoder returned null")?))}
    pub fn next_frame(&mut self)->Result<Option<DecodedFrame>>{
        let mut f=Frame{data:std::ptr::null_mut(),width:0,height:0,stride:0,pts_us:i64::MIN};
        let r=checked(unsafe{ve_decoder_next(self.0.as_ptr(),&mut f)})?;
        if r==0{return Ok(None)}
        Ok(Some(DecodedFrame(f)))
    }
}
impl Drop for Decoder{fn drop(&mut self){unsafe{ve_decoder_close(self.0.as_ptr())}}}
pub struct DecodedFrame(Frame);
impl DecodedFrame{
    pub fn width(&self)->u32{self.0.width as u32}
    pub fn height(&self)->u32{self.0.height as u32}
    pub fn stride(&self)->usize{self.0.stride as usize}
    pub fn pts_us(&self)->Option<i64>{(self.0.pts_us!=i64::MIN).then_some(self.0.pts_us)}
    pub fn rgba(&self)->&[u8]{unsafe{std::slice::from_raw_parts(self.0.data,self.stride()*self.height() as usize)}}
}
impl Drop for DecodedFrame{fn drop(&mut self){unsafe{ve_frame_free(&mut self.0)}}}
