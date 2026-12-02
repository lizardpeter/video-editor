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
fn ass_time(t:i64)->String{let cs=t/(TICKS_PER_SECOND/100);format!("{}:{:02}:{:02}.{:02}",cs/360000,cs/6000%60,cs/100%60,cs%100)}
fn ass_text(t:&str)->String{t.replace('\\',"＼").replace('{',"｛").replace('}',"｝").replace(['\r','\n']," ")}
fn captions(p:&Project)->String{
    let mut out=format!("[Script Info]\nScriptType: v4.00+\nPlayResX: {}\nPlayResY: {}\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,{},&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,-1,0,0,0,100,100,0,0,1,3,0,2,30,30,{},1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",p.width,p.height,(p.height/16).max(12),(p.height/12).max(12));
    for cap in &p.captions {
        for (i,w) in cap.words.iter().enumerate(){
            let text=cap.words.iter().enumerate().map(|(j,v)|if i==j{format!("{{\\c&H00FFFF&}}{}{{\\c&HFFFFFF&}}",ass_text(&v.text))}else{ass_text(&v.text)}).collect::<Vec<_>>().join(" ");
            out.push_str(&format!("Dialogue: 0,{},{},Default,,0,0,0,,{}\n",ass_time(w.start),ass_time(w.end),text));
            if let Some(next)=cap.words.get(i+1){if w.end<next.start{let text=cap.words.iter().map(|v|ass_text(&v.text)).collect::<Vec<_>>().join(" ");out.push_str(&format!("Dialogue: 0,{},{},Default,,0,0,0,,{}\n",ass_time(w.end),ass_time(next.start),text));}}
        }
    }
    out
}
fn execute(p:&Project,project_path:&Path,output:&Path,frame:Option<u64>)->Result<()> {
    p.validate()?;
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
        let a=&p.assets[&c.asset];
        let path=root.join(&a.path).canonicalize().with_context(||format!("Resolve {}",a.path.display()))?;
        if a.kind==MediaKind::Image {cmd.args(["-loop","1","-framerate",&fps]);}
        cmd.arg("-i").arg(path);
        if a.kind!=MediaKind::Audio {
            let trim=if a.kind==MediaKind::Image{"0".into()}else{s(c.source_in)};
            filters.push(format!("[{i}:v]trim=start={trim}:duration={},setpts=PTS-STARTPTS+{}/TB,scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=rgba[v{i}]",s(c.duration),s(c.start),p.width,p.height,p.width,p.height));
            let end=c.end().context("Clip overflow")?;
            filters.push(format!("[{last}][v{i}]overlay=x='{}':y='{}':eof_action=pass:repeatlast=0:enable='gte(t,{})*lt(t,{})'[o{i}]",expr(&c.x,c.start)?,expr(&c.y,c.start)?,s(c.start),s(end)));
            last=format!("o{i}");
        }
        if frame.is_none() && (a.kind==MediaKind::Audio||a.has_audio) {
            let delay=(i128::from(c.start)*48000/i128::from(TICKS_PER_SECOND)) as i64;
            filters.push(format!("[{i}:a]atrim=start={}:duration={},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={},adelay={}S:all=1[a{i}]",s(c.source_in),s(c.duration),n(c.gain),delay));
            audio.push(format!("[a{i}]"));
        }
    }
    if !p.captions.is_empty(){fs::write(temp.path().join("captions.ass"),captions(p))?;filters.push(format!("[{last}]ass=captions.ass[captioned]"));last="captioned".into();}
    filters.push(format!("[{last}]format=yuv420p[outv]"));
    if frame.is_none() {
        filters.push(format!("anullsrc=r=48000:cl=stereo:d={}[silence]",s(p.duration)));
        audio.push("[silence]".into());
        filters.push(format!("{}amix=inputs={}:normalize=0:duration=longest,atrim=duration={}[outa]",audio.join(""),audio.len(),s(p.duration)));
    }
    fs::write(temp.path().join("graph.txt"),filters.join(";"))?;
    cmd.args(["-filter_complex_script","graph.txt","-map","[outv]"]);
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
pub fn render(p:&Project,project_path:&Path,output:&Path)->Result<()>{execute(p,project_path,output,None)}
pub fn preview(p:&Project,project_path:&Path,output:&Path,frame:u64)->Result<()>{execute(p,project_path,output,Some(frame))}
