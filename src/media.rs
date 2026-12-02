use anyhow::{bail,Context,Result};
use std::{process::Command,path::PathBuf};
pub const FFMPEG_VERSION:&str="9.1";
pub fn executable(name:&str)->Result<PathBuf>{
    if !matches!(name,"ffmpeg"|"ffprobe"){bail!("Unknown media tool")}
    let exe=std::env::current_exe()?;
    let root=exe.parent().context("No executable directory")?;
    let p=root.join("media").join(format!("{name}{}",std::env::consts::EXE_SUFFIX));
    if !p.is_file(){bail!("Missing bundled FFmpeg {FFMPEG_VERSION}: {}",p.display())}
    Ok(p)
}
pub fn command(name:&str)->Result<Command>{Ok(Command::new(executable(name)?))}
