//! Direct libav access with RAII handles and owned decoded frames.
use anyhow::{bail,Context,Result};
use std::{ffi::{CStr,CString,c_char,c_int,c_void},path::{Path,PathBuf},ptr::NonNull};
use serde::Serialize;
#[repr(C)] #[derive(Default)]
struct Info {duration_us:i64,video:c_int,audio:c_int,width:c_int,height:c_int}
#[repr(C)]
struct Frame {data:*mut u8,width:c_int,height:c_int,stride:c_int,pts_us:i64}
#[cfg(bundled_windows)]
pub(crate) mod runtime;
#[cfg(any(bundled_windows,test))]
mod cache;
#[cfg(bundled_windows)]
pub use runtime::init_runtime;

// Keep a single ABI declaration for linked SDKs and the portable Windows build.
macro_rules! media_api {
    ($(fn $name:ident($($arg:ident:$ty:ty),*) $(-> $result:ty)?;)+) => {
        #[cfg(not(bundled_windows))]
        extern "C" { $(fn $name($($arg:$ty),*) $(-> $result)?;)+ }

        #[cfg(bundled_windows)]
        struct Api {
            _library: libloading::os::windows::Library,
            $($name: unsafe extern "C" fn($($ty),*) $(-> $result)?,)+
        }
        #[cfg(bundled_windows)]
        impl Api {
            unsafe fn load(library: libloading::os::windows::Library) -> Result<Self> {
                Ok(Self {
                    $($name: *library.get(concat!(stringify!($name),"\0").as_bytes())?,)+
                    _library: library,
                })
            }
        }
        $(
            #[cfg(bundled_windows)]
            unsafe fn $name($($arg:$ty),*) $(-> $result)? {
                (runtime::api().$name)($($arg),*)
            }
        )+
    }
}
media_api! {
    fn ve_media_version()->*const c_char;
    fn ve_media_error(code:c_int,buf:*mut c_char,size:usize);
    fn ve_media_probe(path:*const c_char,out:*mut Info)->c_int;
    fn ve_decoder_open(path:*const c_char,hardware:*const c_char,out:*mut *mut c_void)->c_int;
    fn ve_decoder_close(decoder:*mut c_void);
    fn ve_decoder_seek(decoder:*mut c_void,us:i64)->c_int;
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
struct Handle(NonNull<c_void>);
impl Handle{
    fn open(path:&Path,hardware:Option<&str>)->Result<Self>{
        let p=local(path)?;let hw=hardware.map(CString::new).transpose()?;
        let mut d=std::ptr::null_mut();
        checked(unsafe{ve_decoder_open(p.as_ptr(),hw.as_ref().map_or(std::ptr::null(),|h|h.as_ptr()),&mut d)})?;
        Ok(Self(NonNull::new(d).context("Decoder returned null")?))
    }
    fn seek(&mut self,us:i64)->Result<()>{checked(unsafe{ve_decoder_seek(self.0.as_ptr(),us)})?;Ok(())}
    fn next(&mut self)->Result<Option<DecodedFrame>>{
        let mut f=Frame{data:std::ptr::null_mut(),width:0,height:0,stride:0,pts_us:i64::MIN};
        let r=checked(unsafe{ve_decoder_next(self.0.as_ptr(),&mut f)})?;
        if r==0{return Ok(None)}
        Ok(Some(DecodedFrame(f)))
    }
}
impl Drop for Handle{fn drop(&mut self){unsafe{ve_decoder_close(self.0.as_ptr())}}}
pub struct Decoder{handle:Handle,path:PathBuf,hardware:Option<&'static str>,frames:u64,last_pts:Option<i64>,anchor:Option<i64>}
impl Decoder{
    pub fn open(path:&Path)->Result<Self>{Self::open_with(path,true)}
    pub fn open_with(path:&Path,allow_hw:bool)->Result<Self>{
        verify()?;
        let path=path.canonicalize()?;
        #[cfg(target_os="windows")]let candidates=["d3d11va","cuda","d3d12va","vulkan","dxva2"];
        #[cfg(target_os="linux")]let candidates=["cuda","vaapi","qsv","vulkan"];
        #[cfg(target_os="macos")]let candidates=["videotoolbox","vulkan"];
        #[cfg(not(any(target_os="windows",target_os="linux",target_os="macos")))]let candidates=["vulkan"];
        if allow_hw{
            for name in candidates{
                if let Ok(handle)=Handle::open(&path,Some(name)){
                    let mut d=Self{handle,path:path.clone(),hardware:Some(name),frames:0,last_pts:None,anchor:None};
                    // Probe a real decoded frame; codec-open success is not enough.
                    if d.handle.next().is_ok_and(|v|v.is_some()){
                        // Open a fresh decoder to preserve the first frame and normal stream order.
                        if let Ok(handle)=Handle::open(&path,Some(name)){
                            d.handle=handle;
                            return Ok(d);
                        }
                    }
                }
            }
        }
        Ok(Self{handle:Handle::open(&path,None)?,path,hardware:None,frames:0,last_pts:None,anchor:None})
    }
    /// Seek to a preceding keyframe. On unsupported seek, reopen at stream start.
    pub fn seek(&mut self,us:i64)->Result<()> {
        if us<0{bail!("Negative seek")}
        if self.handle.seek(us).is_ok(){self.anchor=Some(us);}
        else {self.handle=Handle::open(&self.path,None)?;self.hardware=None;self.anchor=None;}
        self.frames=0;self.last_pts=None;Ok(())
    }
    pub fn rewind(&mut self)->Result<()> {self.handle=Handle::open(&self.path,self.hardware).or_else(|_|{self.hardware=None;Handle::open(&self.path,None)})?;self.frames=0;self.last_pts=None;self.anchor=None;Ok(())}
    pub fn backend(&self)->&str{self.hardware.unwrap_or("cpu")}
    pub fn next_frame(&mut self)->Result<Option<DecodedFrame>>{
        let result=self.handle.next();
        let frame=match result{
            Ok(f)=>f,
            Err(err) if self.hardware.is_some()=>{
                eprintln!("Hardware decoder {} failed: {err:#}; restarting with CPU",self.backend());
                let mut cpu=Handle::open(&self.path,None)?;
                if let Some(anchor)=self.anchor{cpu.seek(anchor)?;}
                let mut last=None;
                for _ in 0..self.frames{last=cpu.next()?.context("CPU fallback shorter than hardware stream")?.pts_us();}
                if self.frames>0&&last!=self.last_pts{bail!("CPU fallback timestamp mismatch; refusing to change frame order")}
                self.handle=cpu;self.hardware=None;self.handle.next()?
            }
            Err(e)=>return Err(e),
        };
        if let Some(f)=&frame{self.frames+=1;self.last_pts=f.pts_us();}
        Ok(frame)
    }
}
pub struct DecodedFrame(Frame);
impl DecodedFrame{
    pub fn width(&self)->u32{self.0.width as u32}
    pub fn height(&self)->u32{self.0.height as u32}
    pub fn stride(&self)->usize{self.0.stride as usize}
    pub fn pts_us(&self)->Option<i64>{(self.0.pts_us!=i64::MIN).then_some(self.0.pts_us)}
    pub fn rgba(&self)->&[u8]{unsafe{std::slice::from_raw_parts(self.0.data,self.stride()*self.height() as usize)}}
}
impl Drop for DecodedFrame{fn drop(&mut self){unsafe{ve_frame_free(&mut self.0)}}}
