//! Decode each referenced source to a temporary PCM cache; mix in bounded blocks.
use anyhow::{bail,Context,Result};
use std::{collections::{BTreeMap,BTreeSet},fs::File,io::{Read,Write,Seek,SeekFrom,BufWriter},path::Path,process::Stdio};
use crate::{Project,MediaKind,project_root,audio::{self,Span}};
pub struct Session{project:Project,files:BTreeMap<String,File>,mixer:audio::TimelineMixer,_cache:tempfile::TempDir}
impl Session{
    pub fn new(p:&Project,path:&Path)->Result<Self>{Self::new_cancellable(p,path,None)}
    pub fn new_cancellable(p:&Project,path:&Path,cancel:Option<&std::sync::atomic::AtomicBool>)->Result<Self>{
        p.validate()?;
        let cache=tempfile::tempdir()?;
        let root=project_root(path).canonicalize()?;
        let ids:BTreeSet<_>=p.clips.iter().filter(|c|c.includes_audio()&&p.track_audible(c.track)&&c.gain>0.0&&{let a=&p.assets[&c.asset];a.kind==MediaKind::Audio||(a.kind==MediaKind::Video&&a.has_audio)}).map(|c|c.asset.clone()).collect();
        let mut files=BTreeMap::new();
        for (i,id) in ids.into_iter().enumerate(){
            let cancelled=||cancel.is_some_and(|flag|flag.load(std::sync::atomic::Ordering::Acquire));
            if cancelled(){bail!("Audio preparation cancelled")}
            let source=root.join(&p.assets[&id].path).canonicalize()?;
            let target=cache.path().join(format!("{i}.f32"));
            let mut child=crate::media::command("ffmpeg")?.args(["-hide_banner","-loglevel","error","-nostdin","-n","-protocol_whitelist","file","-i"]).arg(source)
                .args(["-map","0:a:0","-vn","-sn","-dn","-ac","2","-ar","48000","-f","f32le"]).arg(&target)
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit()).spawn().context("Decode source audio")?;
            let status=if cancel.is_none(){child.wait()?}else{loop{
                if cancelled(){let _=child.kill();let _=child.wait();bail!("Audio preparation cancelled")}
                if let Some(status)=child.try_wait()?{break status;}
                std::thread::sleep(std::time::Duration::from_millis(20));
            }};
            if !status.success(){bail!("Audio decode failed for asset {id}: {status}")}
            let file=File::open(target)?;if file.metadata()?.len()%8!=0{bail!("Invalid decoded PCM")}
            files.insert(id,file);
        }
        Ok(Self{project:p.clone(),_cache:cache,files,mixer:audio::TimelineMixer::new(p)?})
    }
    pub fn block(&mut self,start:u64,frames:usize)->Result<Vec<f32>>{
        Ok(self.block_unclamped(start,frames)?.into_iter().map(|v|v.clamp(-1.0,1.0) as f32).collect())
    }
    pub fn block_unclamped(&mut self,start:u64,frames:usize)->Result<Vec<f64>>{
        anyhow::ensure!(frames<=audio::BLOCK,"Audio block exceeds limit");
        if audio::effects_active(&self.project){
            if start<self.mixer.next(){self.mixer=audio::TimelineMixer::new(&self.project)?;}
            while self.mixer.next()<start{let at=self.mixer.next();let n=(start-at).min(audio::BLOCK as u64) as usize;self.process_block(at,n)?;}
        }
        self.process_block(start,frames)
    }
    fn process_block(&mut self,start:u64,frames:usize)->Result<Vec<f64>>{
        let files=&mut self.files;
        self.mixer.block(&self.project,start,frames,|s:&Span|{
            let f=files.get_mut(&s.asset).context("Missing decoded audio asset")?;
            f.seek(SeekFrom::Start(s.source_sample.checked_mul(8).context("PCM offset overflow")?))?;
            let n=s.frames.checked_mul(8).context("PCM range overflow")?;
            let mut bytes=Vec::with_capacity(n as usize);f.take(n).read_to_end(&mut bytes)?;
            if bytes.len()%8!=0{bail!("Truncated PCM sample")}
            Ok(bytes.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect())
        })
    }
    pub fn write_pcm(&mut self,writer:&mut impl Write)->Result<()>{self.write_pcm_mode(writer,false)}
    pub fn write_pcm_mode(&mut self,writer:&mut impl Write,headroom:bool)->Result<()>{
        self.write_pcm_interval(writer,headroom,0,self.project.duration)
    }
    pub fn write_pcm_interval(&mut self,writer:&mut impl Write,headroom:bool,start:i64,end:i64)->Result<()>{
        anyhow::ensure!(start>=0&&start<end&&end<=self.project.duration,"Invalid audio delivery range");
        let total=audio::sample_ceil(end)?;
        let mut at=audio::sample_ceil(start)?;
        while at<total{
            let n=(total-at).min(audio::BLOCK as u64) as usize;
            let samples=if headroom{self.block_unclamped(at,n)?.into_iter().map(|v|v.clamp(-(f32::MAX as f64),f32::MAX as f64) as f32).collect()}else{self.block(at,n)?};
            let mut bytes=Vec::with_capacity(samples.len()*4);
            for s in samples{bytes.extend_from_slice(&s.to_le_bytes());}
            writer.write_all(&bytes)?;at+=n as u64;
        }
        Ok(())
    }
}
pub fn raw_mix(p:&Project,path:&Path,out:&Path)->Result<()>{raw_mix_mode(p,path,out,false)}
pub fn raw_mix_mode(p:&Project,path:&Path,out:&Path,headroom:bool)->Result<()>{
    raw_mix_interval(p,path,out,headroom,0,p.duration)
}
pub fn raw_mix_interval(p:&Project,path:&Path,out:&Path,headroom:bool,start:i64,end:i64)->Result<()>{
    let mut session=Session::new(p,path)?;
    let mut file=tempfile::NamedTempFile::new_in(project_root(out))?;
    {let mut w=BufWriter::new(file.as_file_mut());session.write_pcm_interval(&mut w,headroom,start,end)?;w.flush()?;}
    file.persist_noclobber(out).map_err(|e|e.error)?;Ok(())
}
pub fn wav_mix(p:&Project,path:&Path,out:&Path)->Result<()>{
    wav_mix_interval(p,path,out,0,p.duration)
}
pub fn wav_mix_interval(p:&Project,path:&Path,out:&Path,start:i64,end:i64)->Result<()>{
    anyhow::ensure!(start>=0&&start<end&&end<=p.duration,"Invalid WAV delivery range");
    let len=u32::try_from((audio::sample_ceil(end)?-audio::sample_ceil(start)?).checked_mul(8).context("WAV size overflow")?).context("WAV exceeds RIFF size limit")?;
    let riff=len.checked_add(36).context("WAV size overflow")?;
    let mut session=Session::new(p,path)?;
    let mut f=tempfile::NamedTempFile::new_in(project_root(out))?;
    f.write_all(b"RIFF")?;f.write_all(&riff.to_le_bytes())?;f.write_all(b"WAVEfmt ")?;f.write_all(&16u32.to_le_bytes())?;
    f.write_all(&3u16.to_le_bytes())?;f.write_all(&2u16.to_le_bytes())?;f.write_all(&48000u32.to_le_bytes())?;f.write_all(&384000u32.to_le_bytes())?;
    f.write_all(&8u16.to_le_bytes())?;f.write_all(&32u16.to_le_bytes())?;f.write_all(b"data")?;f.write_all(&len.to_le_bytes())?;
    {let mut w=BufWriter::new(f.as_file_mut());session.write_pcm_interval(&mut w,true,start,end)?;w.flush()?;}
    f.persist_noclobber(out).map_err(|e|e.error)?;Ok(())
}

/// Explicit analysis decodes the selected source irrespective of track mute,
/// solo, gain or ducking; the temporary PCM file is removed on return.
pub fn silence_plan(p:&Project,path:&Path,id:&str,opts:&crate::silence::Options)->Result<crate::silence::Plan>{
    let (first,last)=crate::silence::source_range(p,id)?;
    let clip=p.clips.iter().find(|c|c.id==id).context("Unknown clip")?;
    let source=project_root(path).join(&p.assets[&clip.asset].path).canonicalize()?;
    let cache=tempfile::tempdir()?;let target=cache.path().join("source.f32");
    let status=crate::media::command("ffmpeg")?.args(["-hide_banner","-loglevel","error","-nostdin","-n","-protocol_whitelist","file","-i"]).arg(source)
        .args(["-map","0:a:0","-vn","-sn","-dn","-ac","2","-ar","48000","-f","f32le"]).arg(&target)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit()).status()?;
    if !status.success(){bail!("Silence analysis audio decode failed: {status}")}
    let mut file=std::io::BufReader::new(File::open(target)?);
    if file.get_ref().metadata()?.len()/8<last{bail!("Decoded audio does not cover the entire clip; trim to the actual audio duration")}
    file.seek(SeekFrom::Start(first.checked_mul(8).context("PCM offset overflow")?))?;
    let mut cursor=first;
    crate::silence::analyze(p,id,opts,|at,n|{
        if at!=cursor{bail!("Unexpected analysis sample position")}
        let mut bytes=vec![0u8;n*8];file.read_exact(&mut bytes)?;cursor+=n as u64;
        Ok(bytes.chunks_exact(4).map(|b|f32::from_le_bytes(b.try_into().unwrap())).collect())
    })
}


/// Inspect a selected timeline interval using the real mixer, before saturation.
/// Window reports use absolute sample positions; no audio files are written.
pub fn audit(p:&Project,path:&Path,start:i64,end:i64,window_ms:u32)->Result<serde_json::Value>{
    anyhow::ensure!(start>=0&&start<end&&end<=p.duration,"Invalid audio audit range");
    anyhow::ensure!((10..=60000).contains(&window_ms),"Invalid audio audit window");
    let first=audio::sample_ceil(start)?;let last=audio::sample_ceil(end)?;
    let window=u64::from(window_ms)*48;
    anyhow::ensure!(last>first&&(last-first).div_ceil(window)<=100000,"Invalid or excessive audio audit windows");
    let mut session=Session::new(p,path)?;
    let mut total=crate::diagnostics::AudioAccumulator::default();
    let mut windows=vec![];let mut at=first;
    while at<last{
        let stop=(at+window).min(last);let begin=at;
        let mut metrics=crate::diagnostics::AudioAccumulator::default();
        while at<stop{
            let n=(stop-at).min(audio::BLOCK as u64) as usize;
            let pcm=session.block_unclamped(at,n)?;
            total.add(&pcm)?;metrics.add(&pcm)?;at+=n as u64;
        }
        windows.push(serde_json::json!({"start_sample":begin,"end_sample_exclusive":stop,"metrics":metrics.report()}));
    }
    Ok(serde_json::json!({"report_version":crate::diagnostics::REPORT_VERSION,"sample_rate":audio::RATE,"start_sample":first,"end_sample_exclusive":last,"window_ms":window_ms,"metrics":total.report(),"windows":windows,"measurement":"sample_peak_and_output_rms_not_lufs_or_true_peak"}))
}
