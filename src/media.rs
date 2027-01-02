use anyhow::{bail, Context, Result};
use std::{path::PathBuf, process::Command};
pub const FFMPEG_VERSION: &str = "9.1";
pub fn executable(name: &str) -> Result<PathBuf> {
    if !matches!(name, "ffmpeg" | "ffprobe") {
        bail!("Unknown media tool")
    }
    #[cfg(bundled_windows)]
    let exe = crate::native_media::runtime::root()?.join("ve_media.dll");
    #[cfg(not(bundled_windows))]
    let exe = std::env::current_exe()?;
    let root = exe.parent().context("No executable directory")?;
    let p = root
        .join("media")
        .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    if !p.is_file() {
        bail!("Missing bundled FFmpeg {FFMPEG_VERSION}: {}", p.display())
    }
    Ok(p)
}
pub fn command(name: &str) -> Result<Command> {
    let command = Command::new(executable(name)?);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut hidden = command;
        hidden.creation_flags(0x08000000);
        hidden
    };
    Ok(command)
}
