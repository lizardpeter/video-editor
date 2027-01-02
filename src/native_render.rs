//! Shared native frame pipeline for preview and export. FFmpeg handles I/O only
//! (temporary subprocess codec bridge; audio mixing is handled by Rust).
use anyhow::{bail,Context,Result};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf},io::{Write,BufWriter},process::Stdio};
use image::RgbaImage;
use crate::frame_plan::Geometry;
use crate::{Project,MediaKind,project_root,TICKS_PER_SECOND,seconds,native_media::{Decoder,DecodedFrame},compositor::{Acceleration,Compositor,Layer,Backend},text::CaptionRaster};
/// Source-clock frame sampler shared by export and offline analysis.
pub struct Source{decoder:Decoder,current:Option<DecodedFrame>,next:Option<DecodedFrame>,eof:bool,last_request:Option<i64>}
impl Source{
    pub fn open(path:&Path,allow_hw:bool)->Result<Self>{Ok(Self{decoder:Decoder::open_with(path,allow_hw)?,current:None,next:None,eof:false,last_request:None})}
    pub fn at(&mut self,t:i64,still:bool)->Result<&DecodedFrame>{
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
// CPU compositing consumes each filtered image immediately. A GPU submission
// still needs the complete stack for dispatch and for a possible CPU retry.
enum FrameLayers {
    Cpu {
        size: (u32, u32),
        transparent: bool,
        canvas: Option<RgbaImage>,
    },
    Gpu(Vec<(RgbaImage, Geometry)>),
}

fn layer<'a>(image: &'a RgbaImage, g: &Geometry) -> Result<Layer<'a>> {
    Ok(Layer {
        image,
        x: g.x,
        y: g.y,
        width: g.width,
        height: g.height,
        opacity: g.opacity,
        cos_q: g.cos_q,
        sin_q: g.sin_q,
        color: g.color,
        blend: crate::color::BlendMode::from_code(g.blend_code)?,
        raster: g.raster,
    })
}

impl FrameLayers {
    fn new(p: &Project, compositor: &Compositor) -> Self {
        if compositor.is_cpu() {
            Self::Cpu {
                size: (p.width, p.height),
                transparent: p.transparent,
                canvas: None,
            }
        } else {
            Self::Gpu(Vec::new())
        }
    }
    fn push(&mut self, img: RgbaImage, geometry: Geometry) -> Result<()> {
        match self {
            Self::Gpu(pending) => pending.push((img, geometry)),
            Self::Cpu {
                size,
                transparent,
                canvas,
            } => {
                let l = layer(&img, &geometry)?;
                // An opaque full-size first layer is already a finished canvas.
                if canvas.is_none() && crate::compositor::can_adopt(*size, &l)? {
                    *canvas = Some(img);
                } else if let Some(dst) = canvas {
                    crate::compositor::draw_cpu(dst, &l, *transparent)?;
                } else {
                    *canvas = Some(crate::compositor::cpu_with_alpha(
                        size.0,
                        size.1,
                        &[l],
                        *transparent,
                    )?);
                }
            }
        }
        Ok(())
    }
    fn finish(self, p: &Project, compositor: &mut Compositor) -> Result<RgbaImage> {
        let pending = match self {
            Self::Cpu {
                canvas: Some(img), ..
            } => return Ok(img),
            Self::Cpu { canvas: None, .. } => {
                return crate::compositor::cpu_with_alpha(p.width, p.height, &[], p.transparent)
            }
            Self::Gpu(layers) => layers,
        };
        let layers = pending
            .iter()
            .map(|(img, g)| layer(img, g))
            .collect::<Result<Vec<_>>>()?;
        compositor.compose_with_alpha(p.width, p.height, &layers, p.transparent)
    }
}
pub struct Session{
    preview_divisor:u32,
    project:Project,root:PathBuf,compositor:Compositor,mode:Acceleration,sources:BTreeMap<String,Source>,animations:BTreeMap<String,Option<crate::animated_image::Animation>>,
    captions:Vec<CaptionRaster>,generated:BTreeMap<String,RgbaImage>,titles:BTreeMap<String,crate::title::TitleRaster>,
}
impl Session{
    pub fn new(project:&Project,path:&Path,mode:Acceleration)->Result<Self>{
        Self::replace_project(None,project.clone(),path,mode)
    }
    // Keep the graphics device and pipelines warm. Media and raster caches are
    // project-dependent and must be reset on every revision.
    pub(crate) fn replace_project(previous:Option<Self>,project:Project,path:&Path,mode:Acceleration)->Result<Self>{
        project.validate()?;
        let mut captions=vec![];
        if !project.captions.is_empty(){
            let library=crate::fonts::Library::portable()?;
            for c in &project.captions{captions.push(CaptionRaster::new(c,&library,project.width,project.height)?);}
        }
        let compositor=match previous {
            Some(old) if old.mode==mode=>old.compositor,
            _=>Compositor::new(mode)?,
        };
        Ok(Self{preview_divisor:1,project,root:project_root(path).canonicalize()?,compositor,mode,sources:BTreeMap::new(),animations:BTreeMap::new(),captions,generated:BTreeMap::new(),titles:BTreeMap::new()})
    }
    #[cfg(feature="desktop")]
    pub(crate) fn with_preview_divisor(mut self, divisor:u32)->Self{
        self.preview_divisor=divisor;
        self
    }
    pub fn backend(&self)->&Backend{self.compositor.backend()}
    pub fn frame(&mut self,frame:u64)->Result<RgbaImage>{
        self.delivery_frame(frame,self.project.fps,0,self.project.duration)
    }
    pub fn delivery_frame(&mut self,frame:u64,rate:crate::Rate,start:i64,end:i64)->Result<RgbaImage>{
        let ticks=crate::temporal::export_ticks(&self.project,frame,rate,start,end)?;
        if ticks.len()==1{return self.frame_at(ticks[0])}
        let (w,h)=(self.project.width,self.project.height);
        let mut accumulator=crate::temporal::Accumulator::new_with_alpha(w,h,ticks.len() as u8,self.project.transparent)?;
        let mut previous:Option<(i64,RgbaImage)>=None;
        for tick in ticks{
            if previous.as_ref().is_none_or(|(t,_)|*t!=tick){previous=Some((tick,self.frame_at(tick)?));}
            accumulator.add(previous.as_ref().unwrap().1.as_raw())?;
        }
        RgbaImage::from_raw(w,h,accumulator.finish()?).context("Invalid temporal frame")
    }
    pub fn frame_at(&mut self,tick:i64)->Result<RgbaImage>{
        let images=FrameLayers::new(&self.project,&self.compositor);
        self.collect_layers(tick,images)?.finish(&self.project,&mut self.compositor)
    }
    #[cfg(all(feature="desktop",feature="gpu",target_os="linux"))]
    pub(crate) fn resident_frame(&mut self,frame:u64,presenter:&crate::resident::Presenter)->Result<Option<std::sync::Arc<gpui_renderer_wgpu::resident::Frame>>>{
        let p=&self.project;
        let ticks=crate::temporal::export_ticks(p,frame,p.fps,0,p.duration)?;
        if ticks.len()!=1{return Ok(None)}
        let FrameLayers::Gpu(images)=self.collect_layers(ticks[0],FrameLayers::Gpu(Vec::new()))? else{unreachable!()};
        let layers=images.iter().map(|(img,g)|layer(img,g)).collect::<Result<Vec<_>>>()?;
        let p=&self.project;
        Ok(Some(presenter.frame(p.width,p.height,&layers,p.transparent)?))
    }
    fn collect_layers(&mut self,tick:i64,mut images:FrameLayers)->Result<FrameLayers>{
        let p=&self.project;
        if tick<0||tick>=p.duration{bail!("Time outside project")}
        let active:Vec<_>=p.active_clips(tick).into_iter().filter(|c|c.includes_video()).collect();
        // Share only the decoded source, never the mutable output of a filter.
        // Choose an owner per exact source time on every frame so diverging
        // ramps and independent trims can never reuse another layer's pixels.
        let mut owners = BTreeMap::new();
        for c in &active {
            let a=&p.assets[&c.asset];
            if a.generator.is_none() && a.kind!=MediaKind::Audio && p.track_visible(c.track) {
                let t=if a.kind==MediaKind::Image {0} else {c.visual_tick(tick-c.start)};
                owners.entry((c.asset.as_str(),t)).or_insert(c.id.as_str());
            }
        }
        let ids:BTreeSet<_>=owners.values().copied().collect();
        self.sources.retain(|id,_|ids.contains(id.as_str()));
        let active_assets:BTreeSet<_>=active.iter().map(|c|c.asset.as_str()).collect();self.generated.retain(|id,_|active_assets.contains(id.as_str()));self.animations.retain(|id,_|active_assets.contains(id.as_str()));self.titles.retain(|id,_|active_assets.contains(id.as_str()));

        for c in active{
            let a=&p.assets[&c.asset];if a.kind==MediaKind::Audio||!p.track_visible(c.track){continue}
            let local=tick-c.start;
            let img=if let Some(generator)=&a.generator{
                if let Some(title)=&generator.title{
                    if !self.titles.contains_key(&c.asset){
                        let bytes=crate::fonts::Library::portable()?.load(&title.font_id)?;
                        let raster=crate::title::TitleRaster::new(title,generator.width,generator.height,&bytes)?;
                        if self.titles.values().map(|r|r.memory_bytes()).sum::<usize>()+raster.memory_bytes()>64*1024*1024{self.titles.clear();}
                        self.titles.insert(c.asset.clone(),raster);
                    }
                    let source_tick=c.visual_tick(local);
                    if !title.reveal.settled_at(source_tick){self.titles[&c.asset].render_at(source_tick)}
                    else{
                        if !self.generated.contains_key(&c.asset){let image=self.titles[&c.asset].render_at(source_tick);if self.generated.values().map(|v|v.as_raw().len()).sum::<usize>()+image.as_raw().len()>128*1024*1024{self.generated.clear();}self.generated.insert(c.asset.clone(),image);}
                        self.generated[&c.asset].clone()
                    }
                }else if generator.animated(){generator.render(c.visual_tick(local))?}else{
                    if !self.generated.contains_key(&c.asset){let image=generator.render(0)?;if self.generated.values().map(|v|v.as_raw().len()).sum::<usize>()+image.as_raw().len()>128*1024*1024{self.generated.clear();}self.generated.insert(c.asset.clone(),image);}
                    self.generated[&c.asset].clone()
                }
            }else{
                if !self.animations.contains_key(&c.asset){let animation=crate::animated_image::open(&self.root.join(&a.path))?;
                    let used:usize=self.animations.values().filter_map(|v|v.as_ref()).map(|a|a.memory_bytes()).sum();
                    anyhow::ensure!(used+animation.as_ref().map_or(0,|a|a.memory_bytes())<=crate::animated_image::LIMIT,"Concurrent portable image cache exceeds 128 MiB");
                    self.animations.insert(c.asset.clone(),animation);}
                if let Some(animation)=&self.animations[&c.asset]{animation.frame(if a.kind==MediaKind::Image{0}else{c.visual_tick(local)}).clone()}else{
                let still=a.kind==MediaKind::Image;
                let t=if still {0} else {c.visual_tick(local)};
                let owner=owners[&(c.asset.as_str(),t)];
                if !self.sources.contains_key(owner){
                    self.sources.insert(owner.to_owned(),Source::open(&self.root.join(&a.path),self.mode!=Acceleration::Cpu&&!still)?);
                }
                let f=self.sources.get_mut(owner).unwrap().at(t,still)?;
                RgbaImage::from_raw(f.width(),f.height(),f.rgba().to_vec()).context("Invalid frame buffer")?
                }
            };
            let (sw,sh)=img.dimensions();
            let img=crate::draft_size::filtered(c,img,local,self.preview_divisor)?;
            let img=if let Some(pin)=&c.surface {
                crate::surface::project(img,p.width,p.height,pin,local,c.sampling)?
            }else{img};
            let sample=crate::frame_plan::Sample::from_clip(c,tick);
            let (sw,sh)=if c.surface.is_some(){img.dimensions()}else{(sw,sh)};
            if let Some(g)=sample.geometry(p.width,p.height,sw,sh)?{images.push(img,g)?;}
        }
        for (cap,raster) in p.captions.iter().zip(&self.captions){
            if tick<cap.words[0].start||tick>=cap.words.last().unwrap().end{continue}
            let img=raster.render_at(tick);let (w,h)=img.dimensions();
            let (x,y)=cap.style.position(p.width,p.height,w,h);
            let mut geometry=Geometry{x,y,width:w,height:h,opacity:255,cos_q:crate::compositor::ROT_Q,sin_q:0,color:Default::default(),blend_code:crate::color::BlendMode::Normal as u32,raster:Default::default()};
            if let Some(spill)=raster.light_spill_at(tick){
                geometry.blend_code=crate::color::BlendMode::LinearAdd as u32;
                images.push(spill,geometry.clone())?;
                geometry.blend_code=crate::color::BlendMode::Normal as u32;
            }
            images.push(img,geometry)?;
        }
        Ok(images)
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
pub fn render(p:&Project,path:&Path,out:&Path,mode:Acceleration)->Result<()>{render_interval(p,path,out,mode,0,p.duration)}
pub fn render_interval(p:&Project,path:&Path,out:&Path,mode:Acceleration,start:i64,end:i64)->Result<()>{
    anyhow::ensure!(start>=0&&start<end&&end<=p.duration,"Invalid video delivery range");
    if out.exists(){bail!("Output already exists")}
    p.validate()?;
    anyhow::ensure!(!p.transparent,"H.264 MP4 cannot preserve alpha; use PNG frame sequence or disable transparent canvas");
    let encoder=crate::encoder::select(p,mode);
    match render_attempt(p,path,out,mode,&encoder,None,"mp4",start,end){
        Ok(())=>Ok(()),
        Err(ExportError::Pipeline(e))=>Err(e),
        Err(ExportError::Encoder(e)) if encoder.name!="libx264"=>{
            eprintln!("Hardware encoder {} failed: {e:#}; restarting export with CPU encoder",encoder.name);
            render_attempt(p,path,out,mode,&crate::encoder::Encoder::cpu(),None,"mp4",start,end).map_err(|e|match e{ExportError::Pipeline(e)|ExportError::Encoder(e)=>e})
        }
        Err(ExportError::Encoder(e))=>Err(e),
    }
}
/// Explicit SDR YUV range conversion uses software H.264 encoding; GPU
/// compositing is still available. Automatic hardware delivery remains separate.
pub fn render_range(p:&Project,path:&Path,out:&Path,mode:Acceleration,full:bool)->Result<()>{render_color_interval(p,path,out,mode,full,0,p.duration)}
pub fn render_color_interval(p:&Project,path:&Path,out:&Path,mode:Acceleration,full:bool,start:i64,end:i64)->Result<()>{
    p.validate()?;
    anyhow::ensure!(!out.exists(),"Output already exists");
    anyhow::ensure!(!p.transparent,"H.264 MP4 cannot preserve alpha");
    render_attempt(p,path,out,mode,&crate::encoder::Encoder::cpu(),Some(full),"mp4",start,end).map_err(|e|match e{ExportError::Pipeline(e)|ExportError::Encoder(e)=>e})
}
pub fn render_alpha_format(p:&Project,path:&Path,out:&Path,mode:Acceleration,gif:bool)->Result<()>{render_alpha_interval(p,path,out,mode,gif,0,p.duration)}
pub fn render_alpha_interval(p:&Project,path:&Path,out:&Path,mode:Acceleration,gif:bool,start:i64,end:i64)->Result<()>{
    p.validate()?;
    anyhow::ensure!(!out.exists(),"Output already exists");
    let (name,options,format)=if gif{
        ("gif",vec!["-c:v","gif","-vf","split[a][b];[a]palettegen=stats_mode=single:reserve_transparent=1[p];[b][p]paletteuse=new=1:alpha_threshold=128","-loop","0"],"gif")
    }else{
        ("prores_ks",vec!["-c:v","prores_ks","-profile:v","4","-pix_fmt","yuva444p10le","-alpha_bits","16"],"mov")
    };
    let encoder=crate::encoder::Encoder{name,init:vec![],video:options.into_iter().map(str::to_owned).collect()};
    render_attempt(p,path,out,mode,&encoder,None,format,start,end).map_err(|e|match e{ExportError::Pipeline(e)|ExportError::Encoder(e)=>e})
}
fn render_attempt(p:&Project,path:&Path,out:&Path,mode:Acceleration,encoder:&crate::encoder::Encoder,full_range:Option<bool>,format:&str,start:i64,end:i64)->std::result::Result<(),ExportError>{
    if start<0||start>=end||end>p.duration{return Err(anyhow::anyhow!("Invalid delivery range").into());}
    let mut session=Session::new(p,path,mode)?;
    let temp=tempfile::tempdir_in(project_root(out)).context("Create export staging directory")?;
    let tmp=temp.path().canonicalize().context("Resolve export directory")?.join(format!("export.{format}"));
    let mut cmd=crate::media::command("ffmpeg")?;
    let fps=format!("{}/{}",p.fps.num,p.fps.den);
    cmd.args(["-hide_banner","-loglevel","error","-nostdin","-n"]);encoder.apply_init(&mut cmd);
    cmd.args(["-f","rawvideo","-pixel_format","rgba","-video_size",&format!("{}x{}",p.width,p.height),"-framerate",&fps,"-i","pipe:0"]);
    if format!="gif"{
        let pcm=temp.path().join("mix.f32");
        crate::native_audio::raw_mix_interval(p,path,&pcm,format=="mov",start,end)?;
        cmd.args(["-f","f32le","-ar","48000","-ac","2","-i"]).arg(&pcm);
        cmd.args(["-map","0:v","-map","1:a"]);
    }else{cmd.args(["-map","0:v","-an"]);}
    cmd.args(["-t",&format!("{:.9}",seconds(end-start))]);encoder.apply_video(&mut cmd);
    if let Some(full)=full_range{
        let range=if full{"pc"}else{"tv"};
        let filter=format!("scale=in_range=pc:out_range={range}:out_color_matrix=bt709");
        cmd.args(["-vf",&filter,"-color_range",range,"-colorspace","bt709","-color_primaries","bt709","-color_trc","iec61966-2-1"]);
    }
    if format=="mp4"{cmd.args(["-c:a","aac","-b:a","192k","-movflags","+faststart"]);}
    if format=="mov"{cmd.args(["-c:a","pcm_f32le","-movflags","+faststart"]);}
    cmd.args(["-f",format]).arg(&tmp).stdin(Stdio::piped()).stderr(Stdio::inherit()).stdout(Stdio::null());
    let mut child=cmd.spawn().map_err(|e|ExportError::Encoder(e.into()))?;
    let result=(||->std::result::Result<(),ExportError>{
        let mut writer=BufWriter::new(child.stdin.take().ok_or_else(||ExportError::Encoder(anyhow::anyhow!("Encoder stdin")))?);
        let mut i=0;
        while p.fps.frame_tick(i)?<end-start{
            let img=session.delivery_frame(i,p.fps,start,end)?;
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


/// Render sparse or contiguous samples with a persistent session, then inspect
/// actual composited pixels and report the exact sampled timeline state.
pub fn audit_frames(p:&Project,path:&Path,start:u64,end:u64,step:u64,mode:Acceleration)->Result<serde_json::Value>{
    anyhow::ensure!(step>0&&start<end&&p.fps.frame_tick(end-1)?<p.duration,"Invalid frame audit range");
    anyhow::ensure!((end-start).div_ceil(step)<=10000,"Frame audit exceeds 10000 samples");
    let mut session=Session::new(p,path,mode)?;
    let mut reports=vec![];
    let mut frame=start;
    while frame<end{
        let img=session.frame(frame)?;
        let tick=p.fps.frame_tick(frame)?;
        reports.push(serde_json::json!({"frame":frame,"tick":tick,"shutter_ticks":crate::temporal::frame_ticks(p,frame)?,"pixels":crate::diagnostics::frame_metrics(img.width(),img.height(),img.as_raw())?,"timeline":crate::diagnostics::timeline_at(p,tick)?}));
        frame=frame.checked_add(step).context("Frame audit overflow")?;
    }
    Ok(serde_json::json!({"report_version":crate::diagnostics::REPORT_VERSION,"start_frame":start,"end_frame_exclusive":end,"step":step,"backend":session.backend(),"frames":reports}))
}


/// Compact visual review sheet. Cell order and exact timestamps are reported
/// separately so a consumer can locate frames without guessing from an image.
pub fn review_sheet(p:&Project,path:&Path,out:&Path,start:u64,end:u64,step:u64,columns:u32,tile_width:u32,mode:Acceleration)->Result<serde_json::Value>{
    anyhow::ensure!(step>0&&start<end&&p.fps.frame_tick(end-1)?<p.duration,"Invalid review frame range");
    let count=(end-start).div_ceil(step);
    anyhow::ensure!(count<=100&&(1..=10).contains(&columns)&&(64..=1920).contains(&tile_width),"Review sheet exceeds tile limits");
    anyhow::ensure!(!out.exists(),"Review sheet output already exists");
    let columns=columns.min(count as u32);
    let rows=(count as u32).div_ceil(columns);
    let tile_height=((u64::from(tile_width)*u64::from(p.height)+u64::from(p.width)/2)/u64::from(p.width)).max(1);
    anyhow::ensure!(tile_height<=1920,"Review tile too tall; select a smaller width");
    let tile_height=tile_height as u32;
    let width=columns*tile_width;let height=rows*tile_height;
    anyhow::ensure!(width<=16384&&height<=16384&&u64::from(width)*u64::from(height)<=16*1024*1024,"Review sheet exceeds pixel limit");
    let mut sheet=RgbaImage::from_pixel(width,height,image::Rgba([16,16,16,255]));
    let mut session=Session::new(p,path,mode)?;
    let mut cells=vec![];
    for i in 0..count{
        let frame=start+i*step;let tick=p.fps.frame_tick(frame)?;
        let full=session.frame(frame)?;
        let thumb=image::imageops::resize(&full,tile_width,tile_height,image::imageops::FilterType::Triangle);
        let col=i as u32%columns;let row=i as u32/columns;
        let x=col*tile_width;let y=row*tile_height;
        image::imageops::replace(&mut sheet,&thumb,i64::from(x),i64::from(y));
        cells.push(serde_json::json!({"frame":frame,"tick":tick,"row":row,"column":col,"x":x,"y":y,"width":tile_width,"height":tile_height,"full_resolution_rgba_sha256":crate::diagnostics::fingerprint(full.as_raw())}));
    }
    let mut file=tempfile::NamedTempFile::new_in(project_root(out))?;
    sheet.write_to(&mut file,image::ImageFormat::Png)?;
    file.persist_noclobber(out).map_err(|e|e.error)?;
    Ok(serde_json::json!({"report_version":crate::diagnostics::REPORT_VERSION,"width":width,"height":height,"columns":columns,"rows":rows,"backend":session.backend(),"cells":cells}))
}


/// Lossless, silent WebP animation. Keeps one rendered frame at a time.
pub fn render_webp(p:&Project,path:&Path,out:&Path,mode:Acceleration)->Result<()>{render_webp_interval(p,path,out,mode,0,p.duration)}
pub fn render_webp_interval(p:&Project,path:&Path,out:&Path,mode:Acceleration,start:i64,end:i64)->Result<()>{
    anyhow::ensure!(start>=0&&start<end&&end<=p.duration,"Invalid WebP delivery range");
    anyhow::ensure!(!out.exists(),"Output already exists");
    let mut session=Session::new(p,path,mode)?;
    let mut writer=crate::webp_animation::Writer::new(p.width,p.height)?;
    let mut frame=0;
    while p.fps.frame_tick(frame)?<end-start{
        let img=session.delivery_frame(frame,p.fps,start,end)?;
        writer.add(img.as_raw(),crate::webp_animation::frame_ms(frame,p.fps.num,p.fps.den)?)?;
        frame+=1;
    }
    let mut file=tempfile::NamedTempFile::new_in(project_root(out))?;
    file.write_all(&writer.finish()?)?;
    file.persist_noclobber(out).map_err(|e|e.error)?;
    report(&session);Ok(())
}
#[cfg(test)]
mod layer_tests {
    use super::*;
    use crate::{probe, Clip, Edit, Project, Rate};

    #[test]
    fn preview_revision_invalidates_generated_frames() -> Result<()> {
        let dir=tempfile::tempdir()?;
        let path=dir.path().join("fixture.json");
        let mut p=Project::new(160,90,Rate::STANDARD,TICKS_PER_SECOND);
        let make=|color| crate::generator::Generator {
            width:160,height:90,color_a:color,..Default::default()
        };
        p.apply(&[
            Edit::AddAsset{id:"g".into(),asset:crate::Asset::generated("g".into(),p.duration,make([255,0,0,255]))},
            Edit::AddClip{clip:Clip::new("c".into(),"g".into(),0,0,p.duration,0)}
        ])?;
        let mut s=Session::new(&p,&path,Acceleration::Cpu)?;
        assert_eq!(s.frame(0)?.get_pixel(80,45).0,[255,0,0,255]);
        p.apply(&[Edit::SetGenerator{id:"g".into(),generator:make([0,255,0,255])}])?;
        let mut s=Session::replace_project(Some(s),p,&path,Acceleration::Cpu)?;
        assert_eq!(s.frame(0)?.get_pixel(80,45).0,[0,255,0,255]);
        Ok(())
    }

    #[test]
    fn shared_decoder_only_for_matching_source_times() -> Result<()> {
        let Ok(path) = std::env::var("VE_SEEK_TEST_MEDIA") else {
            return Ok(());
        };
        let path = PathBuf::from(path).canonicalize()?;
        let duration = TICKS_PER_SECOND * 4;
        let p = Project::new(160, 90, Rate { num: 30, den: 1 }, duration);
        let mut reference = p.clone();
        let base = Clip::new("base".into(), "v".into(), 0, 0, duration, 0);
        reference.apply(&[
            Edit::AddAsset {
                id: "v".into(),
                asset: probe(&path, None)?,
            },
            Edit::AddClip { clip: base.clone() },
        ])?;
        let mut original = Session::new(&reference, &path, Acceleration::Cpu)?;
        let mut duplicate = base;
        duplicate.id = "foreground".into();
        duplicate.track = 1;
        let mut matching = reference.clone();
        matching.apply(&[Edit::AddClip {
            clip: duplicate.clone(),
        }])?;
        let mut shared = Session::new(&matching, &path, Acceleration::Cpu)?;
        duplicate.source_in = TICKS_PER_SECOND;
        let mut offset = reference.clone();
        offset.apply(&[Edit::AddClip { clip: duplicate }])?;
        let mut separate = Session::new(&offset, &path, Acceleration::Cpu)?;
        for i in [0, 1, 87, 4, 29] {
            assert_eq!(shared.frame(i)?, original.frame(i)?);
            assert_eq!(shared.sources.len(), 1);
            assert_eq!(separate.frame(i)?, original.frame(i + 30)?);
            assert_eq!(separate.sources.len(), 2);
        }
        Ok(())
    }
}
