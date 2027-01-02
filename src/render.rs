//! Initial FFmpeg reference backend. All source inputs are read-only.
use anyhow::{bail,Context,Result};
use std::{path::Path,fs};
use crate::{Project,MediaKind,seconds,project_root,TICKS_PER_SECOND};
use crate::animation::{Curve,Easing};
fn n(x:f64)->String{format!("{x:.9}")}
fn s(x:i64)->String{n(seconds(x))}
fn expr(c:&Curve,start:i64)->Result<String>{
    if c.keys.is_empty(){return Ok(n(c.default))}
    let mut result=n(c.keys.last().unwrap().value);
    for pair in c.keys.windows(2).rev(){
        let (a,b)=(&pair[0],&pair[1]);
        let t=format!("((t-{})/{})",s(start.checked_add(a.tick).context("Keyframe overflow")?),s(b.tick-a.tick));
        let v=match a.easing {
            Easing::Linear=>format!("({}+{}*{})",n(a.value),n(b.value-a.value),t),
            Easing::Hold=>n(a.value),
            _=>bail!("Reference renderer supports linear and hold position curves only; native curve evaluator supports CSS and spring curves"),
        };
        result=format!("if(lt(t,{}),{v},{result})",s(start.checked_add(b.tick).context("Keyframe overflow")?));
    }
    Ok(format!("if(lt(t,{}),{},{result})",s(start.checked_add(c.keys[0].tick).context("Keyframe overflow")?),n(c.keys[0].value)))
}
fn execute(p:&Project,project_path:&Path,output:&Path,frame:Option<u64>)->Result<()> {
    p.validate()?;
    if p.version>=3{bail!("Rotoscoping, source effects and speed ramps require native-media")}
    if p.clips.iter().any(|c|c.surface.is_some()){bail!("Surface pins require the native-media build")}
    if p.motion_blur.enabled(){bail!("Temporal motion blur requires the native-media build")}
    if frame.is_none()&&crate::audio::effects_active(p){bail!("Track/master audio effects require the native-media build")}
    if frame.is_none()&&p.ducking.iter().any(|r|r.enabled){bail!("Audio ducking requires the native-media build")}
    if output.exists(){bail!("Output already exists; choose a new path")}
    let output=output.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or(Path::new(".")).canonicalize()?.join(output.file_name().context("Invalid output path")?);
    let root=project_root(project_path).canonicalize()?;
    let temp=tempfile::tempdir()?;
    let mut cmd=crate::media::command("ffmpeg")?;
    cmd.current_dir(temp.path()).args(["-hide_banner","-loglevel","error","-nostdin","-n","-filter_complex_threads","1"]);
    let fps=format!("{}/{}",p.fps.num,p.fps.den);
    let mut clips:Vec<_>=p.clips.iter().collect(); clips.sort_by_key(|c|c.track);
    let mut filters=vec![format!("color=c=black:s={}x{}:r={fps}:d={}[base]",p.width,p.height,s(p.duration))];
    let mut last="base".to_string();
    let mut audio=vec![];
    for (i,c) in clips.iter().enumerate(){
        if crate::Property::ALL.iter().any(|p|!p.get(c).layers.is_empty()){bail!("Animation layers require the native-media build")}
        if c.volume.default!=1.0||!c.volume.keys.is_empty()||c.pan.default!=0.0||!c.pan.keys.is_empty(){bail!("Audio automation requires the native-media build")}
        if c.fade_in!=0||c.fade_out!=0{bail!("Sample-accurate audio fades require the native-media build")}
        if c.anchor_x!=0.5||c.anchor_y!=0.5{bail!("Custom anchors require the native-media build")}
        if !c.mask.neutral(){bail!("Masks require the native-media build")}
        if c.blend!=crate::color::BlendMode::Normal{bail!("Blend modes require the native-media build")}
        if !c.grade.neutral(){bail!("Color grading requires the native-media build")}
        if c.rotation.default!=0.0||!c.rotation.keys.is_empty(){bail!("Rotation requires the native-media build")}
        if [&c.scale_x,&c.scale_y,&c.opacity].iter().any(|v|v.default!=1.0||!v.keys.is_empty()){bail!("Scale and opacity require the native-media build")}
        let a=&p.assets[&c.asset];
        if a.generator.is_some(){bail!("Generated sources require the native-media build")}
        let path=root.join(&a.path).canonicalize().with_context(||format!("Resolve {}",a.path.display()))?;
        if a.kind==MediaKind::Image {cmd.args(["-loop","1","-framerate",&fps]);}
        cmd.arg("-i").arg(path);
        if c.includes_video()&&p.track_visible(c.track)&&a.kind!=MediaKind::Audio {
            let trim=if a.kind==MediaKind::Image{"0".into()}else{s(c.source_in)};
            filters.push(format!("[{i}:v]trim=start={trim}:duration={},setpts=PTS-STARTPTS+{}/TB,scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=rgba[v{i}]",s(c.duration),s(c.start),p.width,p.height,p.width,p.height));
            let end=c.end().context("Clip overflow")?;
            filters.push(format!("[{last}][v{i}]overlay=x='{}':y='{}':eof_action=pass:repeatlast=0:enable='gte(t,{})*lt(t,{})'[o{i}]",expr(&c.x,c.start)?,expr(&c.y,c.start)?,s(c.start),s(end)));
            last=format!("o{i}");
        }
        if frame.is_none() && c.includes_audio() && p.track_audible(c.track)&&(a.kind==MediaKind::Audio||a.has_audio) {
            let delay=(i128::from(c.start)*48000/i128::from(TICKS_PER_SECOND)) as i64;
            filters.push(format!("[{i}:a]atrim=start={}:duration={},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={},adelay={}S:all=1[a{i}]",s(c.source_in),s(c.duration),n(c.gain),delay));
            audio.push(format!("[a{i}]"));
        }
    }
    if !p.captions.is_empty(){
        let library=crate::fonts::Library::portable()?;
        let mut index=clips.len();
        for (ci,cap) in p.captions.iter().enumerate(){
            if cap.style.spill_strength>0&&cap.style.glow[3]>0{bail!("Linear-light caption spill requires the native-media build")}
            if cap.style.word_pop!=0.0||cap.style.enter_ticks!=0||cap.style.exit_ticks!=0||cap.style.glow_flicker!=0.0{bail!("Animated captions require the native-media build")}
            let raster=crate::text::CaptionRaster::new(cap,&library,p.width,p.height)?;
            let (x,y)=cap.style.position(p.width,p.height,raster.width,raster.height);
            let mut states=Vec::new();
            for (wi,w) in cap.words.iter().enumerate(){
                states.push((Some(wi),w.start,w.end));
                if let Some(next)=cap.words.get(wi+1){if w.end<next.start{states.push((None,w.end,next.start));}}
            }
            for (si,(active,start,end)) in states.into_iter().enumerate(){
                let name=format!("caption-{ci}-{si}.png");
                raster.render(active).save(temp.path().join(&name))?;
                cmd.args(["-loop","1","-framerate",&fps,"-i",&name]);
                let label=format!("caption{index}");
                filters.push(format!("[{index}:v]format=rgba,trim=duration={},setpts=PTS-STARTPTS+{}/TB[cv{index}]",s(end-start),s(start)));
                filters.push(format!("[{last}][cv{index}]overlay=x={x}:y={y}:eof_action=pass:repeatlast=0:enable='gte(t,{})*lt(t,{})'[{label}]",s(start),s(end)));
                last=label;index+=1;
            }
        }
    }
    filters.push(format!("[{last}]format=yuv420p[outv]"));
    if frame.is_none() {
        filters.push(format!("anullsrc=r=48000:cl=stereo:d={}[silence]",s(p.duration)));
        audio.push("[silence]".into());
        filters.push(format!("{}amix=inputs={}:normalize=0:duration=longest,atrim=duration={}[outa]",audio.join(""),audio.len(),s(p.duration)));
    }
    fs::write(temp.path().join("graph.txt"),filters.join(";"))?;
    cmd.args(["-/filter_complex","graph.txt","-map","[outv]"]);
    if let Some(frame)=frame {
        let t=p.fps.frame_tick(frame)?;
        if t>=p.duration {bail!("Frame outside project")}
        cmd.args(["-ss",&s(t),"-frames:v","1","-threads","1","-f","image2","-update","1"]);
    }else{
        cmd.args(["-map","[outa]","-t",&s(p.duration),"-r",&fps,"-c:v","libx264","-preset","fast","-crf","18","-pix_fmt","yuv420p","-c:a","aac","-b:a","192k","-movflags","+faststart","-f","mp4"]);
    }
    let result=cmd.arg(&output).output().context("Start FFmpeg")?;
    if !result.status.success(){bail!("FFmpeg: {}",String::from_utf8_lossy(&result.stderr))}
    if !output.is_file(){bail!("Renderer produced no output")}
    Ok(())
}
use crate::compositor::Acceleration;
pub fn render_with(p:&Project,path:&Path,out:&Path,mode:Acceleration)->Result<()>{
    #[cfg(feature="native-media")]
    {crate::native_render::render(p,path,out,mode)}
    #[cfg(not(feature="native-media"))]
    {if p.transparent{bail!("Transparent composition requires native-media build")}if mode==Acceleration::Gpu{bail!("GPU rendering requires the native-media build")}execute(p,path,out,None)}
}
/// Explicit marked-range export; legacy builds must not silently ignore it.
pub fn render_marked(p:&Project,path:&Path,out:&Path,mode:Acceleration)->Result<()>{
    let range=p.timeline_range.ok_or_else(||anyhow::anyhow!("No marked timeline range"))?;
    #[cfg(feature="native-media")]
    {crate::native_render::render_interval(p,path,out,mode,range.start,range.end)}
    #[cfg(not(feature="native-media"))]
    {let _=(range,path,out,mode);bail!("Marked range export requires native-media")}
}
pub fn preview_with(p:&Project,path:&Path,out:&Path,frame:u64,mode:Acceleration)->Result<()>{
    #[cfg(feature="native-media")]
    {crate::native_render::preview(p,path,out,frame,mode)}
    #[cfg(not(feature="native-media"))]
    {if p.transparent{bail!("Transparent composition requires native-media build")}if mode==Acceleration::Gpu{bail!("GPU rendering requires the native-media build")}execute(p,path,out,Some(frame))}
}
pub fn render(p:&Project,path:&Path,out:&Path)->Result<()>{render_with(p,path,out,Acceleration::Auto)}
pub fn preview(p:&Project,path:&Path,out:&Path,frame:u64)->Result<()>{preview_with(p,path,out,frame,Acceleration::Auto)}
