//! Shared native frame pipeline for preview and export. FFmpeg handles I/O only
//! (temporary subprocess encoder and audio mixer until their native replacements).
use anyhow::{bail,Context,Result};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf},io::{Write,BufWriter},process::Stdio};
use image::RgbaImage;
use crate::{Project,MediaKind,project_root,TICKS_PER_SECOND,seconds,native_media::{Decoder,DecodedFrame},compositor::{Acceleration,Compositor,Layer,Backend},text::CaptionRaster};
struct Source{decoder:Decoder,current:Option<DecodedFrame>,next:Option<DecodedFrame>,eof:bool,last_request:Option<i64>}
impl Source{
    fn open(path:&Path,allow_hw:bool)->Result<Self>{Ok(Self{decoder:Decoder::open_with(path,allow_hw)?,current:None,next:None,eof:false,last_request:None})}
    fn at(&mut self,t:i64,still:bool)->Result<&DecodedFrame>{
        let us=i64::try_from((i128::from(t)*1_000_000+i128::from(TICKS_PER_SECOND)-1)/i128::from(TICKS_PER_SECOND))?;
        let should_seek=!still&&match self.last_request{Some(last)=>us<last||us-last>2_000_000,None=>us>2_000_000};
        if should_seek{
            self.decoder.seek(us)?;self.current=None;self.next=None;self.eof=false;
        }
        if self.current.is_none(){self.current=self.decoder.next_frame()?;}
        if should_seek&&self.current.as_ref().and_then(|f|f.pts_us()).is_none_or(|pts|pts>us){
            self.decoder.rewind()?;self.current=self.decoder.next_frame()?;self.next=None;self.eof=false;
        }
        self.last_request=Some(us);
        if still{return self.current.as_ref().context("Empty image")}
        if self.current.as_ref().context("Empty video")?.pts_us().is_none(){bail!("Video frame missing PTS")}
        loop{
            if self.next.is_none()&&!self.eof{self.next=self.decoder.next_frame()?;self.eof=self.next.is_none();}
            let Some(next)=&self.next else{break};
            if next.pts_us().context("Video frame missing PTS")?>us{break}
            self.current=self.next.take();
        }
        self.current.as_ref().context("Empty video")
    }
}
pub struct Session{
    project:Project,root:PathBuf,compositor:Compositor,mode:Acceleration,sources:BTreeMap<String,Source>,
    captions:Vec<CaptionRaster>,
}
impl Session{
    pub fn new(project:&Project,path:&Path,mode:Acceleration)->Result<Self>{
        project.validate()?;
        let mut captions=vec![];
        if !project.captions.is_empty(){
            let library=crate::fonts::Library::portable()?;
            for c in &project.captions{captions.push(CaptionRaster::new(c,&library,project.width,project.height)?);}
        }
        Ok(Self{project:project.clone(),root:project_root(path).canonicalize()?,compositor:Compositor::new(mode)?,mode,sources:BTreeMap::new(),captions})
    }
    pub fn backend(&self)->&Backend{self.compositor.backend()}
    pub fn frame(&mut self,frame:u64)->Result<RgbaImage>{
        let p=&self.project;let tick=p.fps.frame_tick(frame)?;
        if tick>=p.duration{bail!("Frame outside project")}
        let active=p.active_clips(tick);
        let ids:BTreeSet<_>=active.iter().map(|c|c.id.as_str()).collect();
        self.sources.retain(|id,_|ids.contains(id.as_str()));
        let mut images:Vec<(RgbaImage,i32,i32,u32,u32,u8)>=vec![];
        for c in active{
            let a=&p.assets[&c.asset];if a.kind==MediaKind::Audio{continue}
            let local=tick-c.start;
            if !self.sources.contains_key(&c.id){self.sources.insert(c.id.clone(),Source::open(&self.root.join(&a.path),self.mode!=Acceleration::Cpu&&a.kind==MediaKind::Video)?);}
            let f=self.sources.get_mut(&c.id).unwrap().at(c.source_in+local,a.kind==MediaKind::Image)?;
            let img=RgbaImage::from_raw(f.width(),f.height(),f.rgba().to_vec()).context("Invalid frame buffer")?;
            let scale=(p.width as f64/img.width() as f64).min(p.height as f64/img.height() as f64);
            let sx=c.scale_x.sample(local).clamp(0.0,16.0);let sy=c.scale_y.sample(local).clamp(0.0,16.0);
            let opacity=(c.opacity.sample(local).clamp(0.0,1.0)*255.0).round() as u8;
            if sx==0.0||sy==0.0||opacity==0{continue}
            let w=(img.width() as f64*scale*sx).round().clamp(1.0,16384.0) as u32;
            let h=(img.height() as f64*scale*sy).round().clamp(1.0,16384.0) as u32;
            let x=(p.width as i32-w as i32)/2+c.x.sample(local).round().clamp(-500_000.0,500_000.0) as i32;
            let y=(p.height as i32-h as i32)/2+c.y.sample(local).round().clamp(-500_000.0,500_000.0) as i32;
            images.push((img,x,y,w,h,opacity));
        }
        for (cap,raster) in p.captions.iter().zip(&self.captions){
            if tick<cap.words[0].start||tick>=cap.words.last().unwrap().end{continue}
            let active=cap.words.iter().position(|w|w.start<=tick&&tick<w.end);
            let img=raster.render(active);let (w,h)=img.dimensions();
            images.push((img,(p.width-w) as i32/2,p.height as i32-h as i32-p.height as i32/12,w,h,255));
        }
        let layers:Vec<_>=images.iter().map(|(image,x,y,width,height,opacity)|Layer{image,x:*x,y:*y,width:*width,height:*height,opacity:*opacity}).collect();
        self.compositor.compose(p.width,p.height,&layers)
    }
}
fn report(session:&Session){eprintln!("{}",serde_json::to_string(session.backend()).unwrap_or_default());}
pub fn preview(p:&Project,path:&Path,out:&Path,frame:u64,mode:Acceleration)->Result<()>{
    if out.exists(){bail!("Output already exists")}
    let mut session=Session::new(p,path,mode)?;
    let img=session.frame(frame)?;report(&session);
    let mut file=tempfile::NamedTempFile::new_in(project_root(out))?;
    img.write_to(&mut file,image::ImageFormat::Png)?;
    file.persist_noclobber(out).map_err(|e|e.error)?;Ok(())
}
enum ExportError{Pipeline(anyhow::Error),Encoder(anyhow::Error)}
impl From<anyhow::Error> for ExportError{fn from(e:anyhow::Error)->Self{Self::Pipeline(e)}}
pub fn render(p:&Project,path:&Path,out:&Path,mode:Acceleration)->Result<()>{
    if out.exists(){bail!("Output already exists")}
    p.validate()?;
    let encoder=crate::encoder::select(p,mode);
    match render_attempt(p,path,out,mode,&encoder){
        Ok(())=>Ok(()),
        Err(ExportError::Pipeline(e))=>Err(e),
        Err(ExportError::Encoder(e)) if encoder.name!="libx264"=>{
            eprintln!("Hardware encoder {} failed: {e:#}; restarting export with CPU encoder",encoder.name);
            render_attempt(p,path,out,mode,&crate::encoder::Encoder::cpu()).map_err(|e|match e{ExportError::Pipeline(e)|ExportError::Encoder(e)=>e})
        }
        Err(ExportError::Encoder(e))=>Err(e),
    }
}
fn render_attempt(p:&Project,path:&Path,out:&Path,mode:Acceleration,encoder:&crate::encoder::Encoder)->std::result::Result<(),ExportError>{
    let mut session=Session::new(p,path,mode)?;
    let temp=tempfile::tempdir_in(project_root(out)).context("Create export staging directory")?;
    let tmp=temp.path().canonicalize().context("Resolve export directory")?.join("export.mp4");
    let mut cmd=crate::media::command("ffmpeg")?;
    let fps=format!("{}/{}",p.fps.num,p.fps.den);
    cmd.args(["-hide_banner","-loglevel","error","-nostdin","-n"]);encoder.apply_init(&mut cmd);
    cmd.args(["-f","rawvideo","-pixel_format","rgba","-video_size",&format!("{}x{}",p.width,p.height),"-framerate",&fps,"-i","pipe:0"]);
    let mut filters=vec![];let mut inputs=vec![];let mut index=1;
    for c in &p.clips{
        let a=&p.assets[&c.asset];if a.kind!=MediaKind::Audio&&!a.has_audio{continue}
        cmd.arg("-i").arg(session.root.join(&a.path).canonicalize().context("Resolve audio source")?);
        let delay=i128::from(c.start)*48_000/i128::from(TICKS_PER_SECOND);
        filters.push(format!("[{index}:a]atrim=start={:.9}:duration={:.9},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={:.9},adelay={delay}S:all=1[a{index}]",seconds(c.source_in),seconds(c.duration),c.gain));
        inputs.push(format!("[a{index}]"));index+=1;
    }
    filters.push(format!("anullsrc=r=48000:cl=stereo:d={:.9}[silence]",seconds(p.duration)));inputs.push("[silence]".into());
    filters.push(format!("{}amix=inputs={}:normalize=0:duration=longest,atrim=duration={:.9}[outa]",inputs.join(""),inputs.len(),seconds(p.duration)));
    cmd.args(["-filter_complex",&filters.join(";"),"-map","0:v","-map","[outa]","-t",&format!("{:.9}",seconds(p.duration))]);encoder.apply_video(&mut cmd);cmd.args(["-c:a","aac","-b:a","192k","-movflags","+faststart","-f","mp4"]).arg(&tmp).stdin(Stdio::piped()).stderr(Stdio::inherit()).stdout(Stdio::null());
    let mut child=cmd.spawn().map_err(|e|ExportError::Encoder(e.into()))?;
    let result=(||->std::result::Result<(),ExportError>{
        let mut writer=BufWriter::new(child.stdin.take().ok_or_else(||ExportError::Encoder(anyhow::anyhow!("Encoder stdin")))?);
        let mut i=0;
        while p.fps.frame_tick(i)?<p.duration{
            let img=session.frame(i)?;
            writer.write_all(img.as_raw()).map_err(|e|ExportError::Encoder(e.into()))?;
            i+=1;
        }
        writer.flush().map_err(|e|ExportError::Encoder(e.into()))?;Ok(())
    })();
    if result.is_err(){let _=child.kill();}
    let status=child.wait().map_err(|e|ExportError::Encoder(e.into()))?;
    result?;
    if !status.success(){return Err(ExportError::Encoder(anyhow::anyhow!("Encoder failed: {status}")))}
    report(&session);
    eprintln!("{}",serde_json::json!({"encoder":encoder.name}));
    std::fs::hard_link(&tmp,out).context("Publish export without overwrite")?;Ok(())
}

/// Render a disjoint half-open frame range. A manifest is emitted only on success.
/// The destination must be new; individual filenames are never overwritten.
pub fn render_frames(p:&Project,path:&Path,out:&Path,start:u64,end:u64,mode:Acceleration)->Result<serde_json::Value>{
    p.validate()?;
    if start>=end||p.fps.frame_tick(end-1)?>=p.duration{bail!("Invalid frame range")}
    let mut session=Session::new(p,path,mode)?;
    std::fs::create_dir(out).context("Frame range requires a new output directory")?;
    let mut sha=sha2::Sha256::new();
    use sha2::Digest;
    for i in start..end{
        let img=session.frame(i)?;
        let name=format!("frame-{i:010}.png");
        let mut file=tempfile::NamedTempFile::new_in(out)?;
        img.write_to(&mut file,image::ImageFormat::Png)?;
        file.persist_noclobber(out.join(name)).map_err(|e|e.error)?;
        sha.update(img.as_raw());
    }
    let manifest=serde_json::json!({"version":1,"start_frame":start,"end_frame_exclusive":end,"width":p.width,"height":p.height,"fps":p.fps,"backend":session.backend(),"raw_rgba_sha256":format!("{:x}",sha.finalize()),"filename_pattern":"frame-%010d.png"});
    let mut f=tempfile::NamedTempFile::new_in(out)?;
    serde_json::to_writer_pretty(&mut f,&manifest)?;
    f.persist_noclobber(out.join("manifest.json")).map_err(|e|e.error)?;
    Ok(manifest)
}
