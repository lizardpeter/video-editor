//! Read-only inspection of encoded deliverables using the bundled FFmpeg tools.
use anyhow::{ensure,Context,Result};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{fs::File,io::{Read,BufReader},path::Path,process::Stdio};

fn file_hash(path:&Path)->Result<String>{
    let mut input=BufReader::new(File::open(path)?);
    let mut sha=Sha256::new();let mut block=[0u8;65536];
    loop{let n=input.read(&mut block)?;if n==0{break}sha.update(&block[..n]);}
    Ok(format!("{:x}",sha.finalize()))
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
fn loudness(path:&Path)->Result<Value>{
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
    let loudness_report=if measure_loudness&&has_audio{loudness(&path)?}else{Value::Null};
    ensure!(file_hash(&path)?==before,"Media file changed during inspection");
    Ok(json!({"report_version":crate::diagnostics::REPORT_VERSION,"file_bytes":size,"file_sha256":before,"has_audio":has_audio,"has_video":has_video,"format":probe["format"],"streams":streams,"decode":decode_report,"loudness":loudness_report}))
}
#[cfg(test)]
mod tests{
    use super::*;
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
