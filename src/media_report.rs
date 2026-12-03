//! Read-only inspection of encoded deliverables using the bundled FFmpeg tools.
use anyhow::{ensure,Context,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs::File,io::{Read,BufReader,Seek,SeekFrom},path::Path,process::Stdio};

fn file_hash(path:&Path)->Result<String>{
    let mut input=BufReader::new(File::open(path)?);
    let mut sha=Sha256::new();let mut block=[0u8;65536];
    loop{let n=input.read(&mut block)?;if n==0{break}sha.update(&block[..n]);}
    Ok(format!("{:x}",sha.finalize()))
}
// Inspect top-level boxes with bounded reads; never scan encoded payloads.
fn iso_layout(input:&mut (impl Read+Seek),length:u64)->Result<Value>{
    let mut boxes=Vec::new();let mut at=0u64;let mut moov=None;let mut mdat=None;let mut fragmented=false;
    while at<length{
        ensure!(boxes.len()<10000&&length-at>=8,"Truncated or excessive ISO BMFF boxes");
        input.seek(SeekFrom::Start(at))?;
        let mut h=[0u8;8];input.read_exact(&mut h)?;
        let typ=String::from_utf8_lossy(&h[4..]).into_owned();
        let mut size=u64::from(u32::from_be_bytes(h[..4].try_into()?));let mut header=8;
        if size==1{input.read_exact(&mut h)?;size=u64::from_be_bytes(h);header=16;}
        else if size==0{size=length-at;}
        if typ=="uuid"{header+=16;}
        ensure!(size>=header&&size<=length-at,"Invalid ISO BMFF box size");
        if typ=="moov"&&moov.is_none(){moov=Some(at);}
        if typ=="mdat"&&mdat.is_none(){mdat=Some(at);}
        if typ=="moof"{fragmented=true;}
        boxes.push(json!({"type":typ,"offset":at,"size":size}));at+=size;
    }
    let metadata_before_media=moov.zip(mdat).map(|(m,d)|m<d);
    Ok(json!({"metadata_before_media":metadata_before_media,"moov_offset":moov,"first_mdat_offset":mdat,"fragmented":fragmented,"top_level_boxes":boxes}))
}
fn measurement(value:&Value,key:&str)->Result<Option<f64>>{
    let raw=value.get(key).and_then(Value::as_str).with_context(||format!("Missing loudness measurement {key}"))?;
    let number: f64=raw.parse().with_context(||format!("Invalid loudness measurement {key}"))?;
    Ok(number.is_finite().then_some(number))
}
fn parse_loudnorm(log:&str)->Result<Value>{
    // FFmpeg emits one final JSON object on stderr. Use its INPUT measurements,
    // not the filter's normalized output; no normalized media is written.
    let start=log.rfind('{').context("Missing loudnorm JSON")?;
    let end=log[start..].find('}').context("Incomplete loudnorm JSON")?+start;
    let raw:Value=serde_json::from_str(&log[start..=end])?;
    Ok(json!({
        "method":"ffmpeg_loudnorm_input_measurements",
        "integrated_lufs":measurement(&raw,"input_i")?,
        "true_peak_dbtp":measurement(&raw,"input_tp")?,
        "loudness_range_lu":measurement(&raw,"input_lra")?,
        "gate_threshold_lufs":measurement(&raw,"input_thresh")?,
        "stream":"0:a:0"
    }))
}
pub fn loudness(path:&Path)->Result<Value>{
    let output=crate::media::command("ffmpeg")?
        .args(["-hide_banner","-nostdin","-nostats","-loglevel","info","-protocol_whitelist","file","-i"]).arg(path)
        .args(["-map","0:a:0","-vn","-sn","-dn","-af","loudnorm=I=-16:TP=-1.5:LRA=11:print_format=json","-f","null","-"])
        .stdin(Stdio::null()).stdout(Stdio::null()).output().context("Measure encoded audio loudness")?;
    ensure!(output.status.success(),"Loudness measurement failed: {}",String::from_utf8_lossy(&output.stderr));
    parse_loudnorm(&String::from_utf8_lossy(&output.stderr))
}
/// Inspect actual encoded bytes and streams; optional full A/V decode and loudness.
pub fn report(path:&Path,decode:bool,measure_loudness:bool)->Result<Value>{
    let path=path.canonicalize()?;ensure!(path.is_file(),"Not a regular media file");
    let size=path.metadata()?.len();
    let before=file_hash(&path)?;
    let out=crate::media::command("ffprobe")?.args(["-v","error","-protocol_whitelist","file","-show_format","-show_streams","-of","json"]).arg(&path)
        .stdin(Stdio::null()).output().context("Inspect encoded media")?;
    ensure!(out.status.success(),"Media probe failed: {}",String::from_utf8_lossy(&out.stderr));
    let probe:Value=serde_json::from_slice(&out.stdout)?;
    let streams=probe.get("streams").and_then(Value::as_array).context("Missing media streams")?;
    let has_audio=streams.iter().any(|s|s["codec_type"]=="audio");
    let has_video=streams.iter().any(|s|s["codec_type"]=="video");
    let decode_report=if decode{
        ensure!(has_audio||has_video,"No audio or video stream to decode");
        let status=crate::media::command("ffmpeg")?.args(["-hide_banner","-nostdin","-v","error","-xerror","-protocol_whitelist","file","-i"]).arg(&path)
            .args(["-map","0:v?","-map","0:a?","-sn","-dn","-f","null","-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::inherit()).status()?;
        ensure!(status.success(),"Encoded media failed full audio/video decode: {status}");
        json!({"all_audio_video_streams_decoded":true})
    }else{Value::Null};
    let container_layout=if probe["format"]["format_name"].as_str().is_some_and(|v|v.split(',').any(|f|f=="mov"||f=="mp4")){Some(iso_layout(&mut File::open(&path)?,size)?)}else{None};
    let loudness_report=if measure_loudness&&has_audio{loudness(&path)?}else{Value::Null};
    ensure!(file_hash(&path)?==before,"Media file changed during inspection");
    Ok(json!({"report_version":crate::diagnostics::REPORT_VERSION,"file_bytes":size,"container_layout":container_layout,"file_sha256":before,"has_audio":has_audio,"has_video":has_video,"format":probe["format"],"streams":streams,"decode":decode_report,"loudness":loudness_report}))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn checks_real_box_order_not_payload_strings(){
        let mut bytes=Vec::new();for tag in [b"ftyp",b"moov",b"mdat"]{bytes.extend(8u32.to_be_bytes());bytes.extend(tag);}
        assert_eq!(iso_layout(&mut std::io::Cursor::new(&bytes),24).unwrap()["metadata_before_media"],true);
        bytes[12..16].copy_from_slice(b"mdat");bytes[20..24].copy_from_slice(b"moov");
        assert_eq!(iso_layout(&mut std::io::Cursor::new(&bytes),24).unwrap()["metadata_before_media"],false);
        assert!(iso_layout(&mut std::io::Cursor::new(&bytes),23).is_err());
    }
    #[test]fn parses_input_only_and_silence(){
        let s=r#"some log
{
"input_i":"-20.25","input_tp":"-4.50","input_lra":"2.1","input_thresh":"-30.5","output_i":"-16.0"
}
"#;
        let v=parse_loudnorm(s).unwrap();
        assert_eq!(v["integrated_lufs"],-20.25);assert_eq!(v["true_peak_dbtp"],-4.5);
        let v=parse_loudnorm(&s.replace("-20.25","-inf").replace("-4.50","-inf")).unwrap();
        assert!(v["integrated_lufs"].is_null());assert!(v["true_peak_dbtp"].is_null());
        assert!(parse_loudnorm("{}").is_err());
    }
}
