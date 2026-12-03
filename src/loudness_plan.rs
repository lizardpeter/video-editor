//! Explicit read-only loudness planning. No automatic project changes.
use anyhow::{ensure,Context,Result};
use serde_json::{json,Value};
use std::path::Path;
fn choose_gain(current:f64,lufs:f64,peak:f64,target:f64,ceiling:f64)->Result<f64>{
    ensure!((-36.0..=-8.0).contains(&target)&&(-12.0..=-0.1).contains(&ceiling),"Invalid loudness target or true-peak ceiling");
    ensure!([current,lufs,peak].iter().all(|x|x.is_finite()),"Invalid loudness measurement");
    let wanted=current+(target-lufs).min(ceiling-peak);
    ensure!(wanted>=-60.0,"Required attenuation exceeds output gain range");
    Ok(wanted.min(24.0))
}
pub fn plan(path:&Path,target:f64,ceiling:f64)->Result<Value>{
    let bytes=std::fs::read(path)?;
    let revision=crate::diagnostics::fingerprint(&bytes);
    let mut p:crate::Project=serde_json::from_slice(&bytes)?;p.validate()?;
    ensure!(!p.master_audio.limiter.enabled,"Disable the master limiter before linear loudness planning; measure and verify separately");
    let temp=tempfile::tempdir()?;
    let before=temp.path().join("before.wav");let after=temp.path().join("after.wav");
    crate::native_audio::wav_mix(&p,path,&before)?;
    let initial=crate::media_report::loudness(&before)?;
    let lufs=initial["integrated_lufs"].as_f64().context("No finite integrated loudness; cannot normalize silence")?;
    let peak=initial["true_peak_dbtp"].as_f64().context("No finite true peak")?;
    let current=p.master_audio.output_gain_db;
    let gain=choose_gain(current,lufs,peak,target,ceiling)?;
    p.master_audio.output_gain_db=gain;p.validate()?;
    crate::native_audio::wav_mix(&p,path,&after)?;
    let measured=crate::media_report::loudness(&after)?;
    let actual=measured["integrated_lufs"].as_f64().context("No finite loudness after proposed gain")?;
    let actual_peak=measured["true_peak_dbtp"].as_f64().context("No finite true peak after proposed gain")?;
    ensure!(crate::diagnostics::fingerprint(&std::fs::read(path)?)==revision,"Project changed during loudness planning");
    Ok(json!({"report_version":1,"revision":revision,"target_lufs":target,"ceiling_dbtp":ceiling,
        "initial":initial,"measured_proposal":measured,"gain_change_db":gain-current,
        "target_within_half_lu":(actual-target).abs()<=0.5,"measured_peak_within_ceiling":actual_peak<=ceiling,
        "edits":[{"op":"set_master_audio","settings":p.master_audio}],
        "note":"Measured on temporary Float32 PCM, not a compressed deliverable; review and apply explicitly, then verify final encoding."}))
}
#[cfg(test)]mod tests{
 use super::*;
 #[test]fn linear_gain_respects_peak_and_bounds(){
    assert_eq!(choose_gain(0.0,-24.0,-10.0,-16.0,-1.0).unwrap(),8.0);
    assert_eq!(choose_gain(0.0,-24.0,-3.0,-16.0,-1.0).unwrap(),2.0);
    assert_eq!(choose_gain(3.0,-12.0,-1.0,-16.0,-1.0).unwrap(),-1.0);
    assert_eq!(choose_gain(0.0,-70.0,-60.0,-16.0,-1.0).unwrap(),24.0);
    assert!(choose_gain(0.0,f64::NEG_INFINITY,-60.0,-16.0,-1.0).is_err());
 }
}
