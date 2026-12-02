//! Hardware encode is negotiated independently of the compositor and decoder.
use crate::{Project,compositor::Acceleration};
use std::process::{Command,Stdio};
#[derive(Debug,Clone)]
pub struct Encoder{pub name:&'static str,pub init:Vec<String>,pub video:Vec<String>}
fn strings(v:&[&str])->Vec<String>{v.iter().map(|x|x.to_string()).collect()}
impl Encoder{
    pub fn cpu()->Self{Self{name:"libx264",init:vec![],video:strings(&["-c:v","libx264","-preset","fast","-crf","18","-pix_fmt","yuv420p"])}}
    fn hardware(name:&'static str,init:&[&str],options:&[&str])->Self{
        let mut video=strings(&["-c:v",name]);video.extend(strings(options));Self{name,init:strings(init),video}
    }
    pub fn apply_init(&self,cmd:&mut Command){cmd.args(&self.init);}
    pub fn apply_video(&self,cmd:&mut Command){cmd.args(&self.video);}
    fn probe(&self,p:&Project)->bool{
        let Ok(mut cmd)=crate::media::command("ffmpeg") else{return false};
        cmd.args(["-hide_banner","-loglevel","error","-nostdin"]);self.apply_init(&mut cmd);
        cmd.args(["-f","lavfi","-i",&format!("color=c=black:s={}x{}:r={}/{}",p.width,p.height,p.fps.num,p.fps.den),"-frames:v","1"]);
        self.apply_video(&mut cmd);
        cmd.args(["-f","null","-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s|s.success())
    }
}
pub fn select(p:&Project,mode:Acceleration)->Encoder{
    if mode==Acceleration::Cpu{return Encoder::cpu()}
    let mut candidates=vec![Encoder::hardware("h264_nvenc",&[],&["-preset","p5","-cq","18","-b:v","0","-pix_fmt","yuv420p"])];
    #[cfg(target_os="windows")]
    {
        candidates.push(Encoder::hardware("h264_qsv",&[],&["-global_quality","20","-pix_fmt","nv12"]));
        candidates.push(Encoder::hardware("h264_amf",&[],&["-quality","quality","-rc","cqp","-qp_i","18","-qp_p","20","-pix_fmt","nv12"]));
    }
    #[cfg(target_os="linux")]
    {
        if let Ok(entries)=std::fs::read_dir("/dev/dri"){
            let mut devices:Vec<_>=entries.flatten().filter(|e|e.file_name().to_string_lossy().starts_with("renderD")).map(|e|e.path()).collect();devices.sort();
            for d in devices{
                if let Some(d)=d.to_str(){
                    candidates.push(Encoder::hardware("h264_vaapi",&["-vaapi_device",d],&["-vf","format=nv12,hwupload","-qp","18"]));
                }
            }
        }
        candidates.push(Encoder::hardware("h264_qsv",&[],&["-global_quality","20","-pix_fmt","nv12"]));
    }
    #[cfg(target_os="macos")]
    candidates.push(Encoder::hardware("h264_videotoolbox",&[],&["-allow_sw","0","-b:v","12M","-pix_fmt","yuv420p"]));
    candidates.into_iter().find(|e|e.probe(p)).unwrap_or_else(Encoder::cpu)
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn forced_cpu(){let p=Project::new(160,90,crate::Rate{num:30,den:1},240000);assert_eq!(select(&p,Acceleration::Cpu).name,"libx264");}
}
