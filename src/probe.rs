//! Target-specific source probing. Project semantics live in editor-core.
use std::path::Path;
use crate::{Asset,MediaKind,TICKS_PER_SECOND};
use anyhow::{bail,Context,Result};
#[cfg(not(feature="native-media"))]
use anyhow::anyhow;
#[cfg(all(not(feature="native-media"),not(target_arch="wasm32")))]
pub fn probe(path:&Path,kind:Option<MediaKind>)->Result<Asset>{
    let path=path.canonicalize()?;
    let out=crate::media::command("ffprobe")?.args(["-v","error","-show_format","-show_streams","-of","json"]).arg(&path).output().context("Start ffprobe")?;
    if !out.status.success(){bail!("ffprobe: {}",String::from_utf8_lossy(&out.stderr))}
    let j:serde_json::Value=serde_json::from_slice(&out.stdout)?;
    let streams=j["streams"].as_array().ok_or_else(||anyhow!("No streams"))?;
    let video=streams.iter().any(|s|s["codec_type"]=="video");
    let audio=streams.iter().any(|s|s["codec_type"]=="audio");
    let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    let kind=kind.unwrap_or(if video&&matches!(ext.as_str(),"png"|"jpg"|"jpeg"|"webp"|"bmp"){MediaKind::Image}else if video{MediaKind::Video}else{MediaKind::Audio});
    if (kind==MediaKind::Audio&&!audio)||(kind!=MediaKind::Audio&&!video){bail!("Asset stream type mismatch")}
    let dur=j["format"]["duration"].as_str().and_then(|s|s.parse::<f64>().ok()).filter(|v|v.is_finite()&&*v>0.0);
    let duration=if kind==MediaKind::Image{TICKS_PER_SECOND*5}else{(dur.ok_or_else(||anyhow!("Missing source duration"))?*TICKS_PER_SECOND as f64).floor() as i64};
    Ok(Asset{path,kind,duration,has_audio:audio,generator:None})
}
#[cfg(all(feature="native-media",not(target_arch="wasm32")))]
pub fn probe(path:&Path,kind:Option<MediaKind>)->Result<Asset>{
    let path=path.canonicalize()?;
    if let Some(animation)=crate::animated_image::open(&path)?{
        let kind=kind.unwrap_or(if animation.frame_count()==1{MediaKind::Image}else{MediaKind::Video});
        if kind==MediaKind::Audio{bail!("Animated images have no audio")}
        let duration=if kind==MediaKind::Image{TICKS_PER_SECOND*5}else{animation.duration()};
        return Ok(Asset{path,kind,duration,has_audio:false,generator:None})
    }
    let info=crate::native_media::probe(&path)?;
    let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    let kind=kind.unwrap_or(if info.video&&matches!(ext.as_str(),"png"|"jpg"|"jpeg"|"webp"|"bmp"){MediaKind::Image}else if info.video{MediaKind::Video}else{MediaKind::Audio});
    if (kind==MediaKind::Audio&&!info.audio)||(kind!=MediaKind::Audio&&!info.video){bail!("Asset stream type mismatch")}
    let duration=if kind==MediaKind::Image{TICKS_PER_SECOND*5}else{i64::try_from(i128::from(info.duration_us.context("Missing duration")?)*i128::from(TICKS_PER_SECOND)/1_000_000)?};
    Ok(Asset{path,kind,duration,has_audio:info.audio,generator:None})
}
