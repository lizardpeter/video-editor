//! Generate a portable, frame-aligned picture replacement. The edit never
//! changes the original media, the clip's timeline window or a sound layer.
use super::*;
use video_editor::{media, Asset, Rate};

#[derive(clap::Args)]
pub struct Request {
    project: PathBuf,
    /// New MP4 beside the project.
    output: PathBuf,
    /// New edit batch, to check and apply separately.
    edits: PathBuf,
    #[arg(long)]
    source: String,
    /// Positive accelerates, negative decelerates.
    #[arg(long, allow_hyphen_values = true)]
    bias: f64,
    /// Intermediate samples per source interval, from 2 through 8.
    #[arg(long, default_value_t = 4)]
    factor: u32,
    /// Local zero-based output frames to snap to a real source picture.
    #[arg(long, value_delimiter = ',')]
    snap: Vec<usize>,
}

// Map the first and last displayed pictures exactly. Falling back to the same
// sample twice defeats the purpose, so reject inadequate temporal resolution.
fn samples(n: usize, bias: f64, factor: u32, snap: &[usize]) -> Result<Vec<usize>> {
    ensure!(
        (3..=600).contains(&n)
            && (2..=8).contains(&factor)
            && (-0.95..=0.95).contains(&bias)
            && bias != 0.,
        "Choose 3–600 frames, a nonzero bias within ±0.95 and a factor of 2–8"
    );
    let last = (n - 1) as f64;
    let mut result: Vec<_> = (0..n)
        .map(|i| {
            let u = i as f64 / last;
            ((u + bias * u * (u - 1.)) * last * factor as f64).round() as usize
        })
        .collect();
    for &i in snap {
        ensure!(i < n, "Snap frame outside this shot");
        let v = i as f64;
        result[i] = (v + bias * v * (v / last - 1.)).round() as usize * factor as usize;
    }
    ensure!(
        result.windows(2).all(|w| w[1] > w[0]),
        "Duplicate sample. Remove conflicting snaps, increase --factor or reduce the bias"
    );
    ensure!(
        result.iter().any(|v| *v % factor as usize != 0),
        "No intermediate frames selected. Change bias or factor"
    );
    Ok(result)
}

fn aligned(tick: i64, rate: Rate) -> Result<usize> {
    let n = usize::try_from(
        (i128::from(tick) * i128::from(rate.num) + 120000 * i128::from(rate.den))
            / (240000 * i128::from(rate.den)),
    )?;
    ensure!(
        rate.frame_tick(n as u64)?.abs_diff(tick) <= 1,
        "Use frame-aligned shot boundaries"
    );
    Ok(n)
}

fn check_clock(pts: &[i64], rate: Rate) -> Result<()> {
    ensure!(!pts.is_empty(), "No presentation times");
    for (i, &t) in pts.iter().enumerate() {
        ensure!(
            t.abs_diff(rate.frame_tick(i as u64)?) <= 2,
            "Use a zero-based constant-rate source matching the timeline"
        );
    }
    Ok(())
}

pub fn run(req: Request) -> Result<Value> {
    let p = Project::load(&req.project)?;
    let c = p
        .clips
        .iter()
        .find(|c| c.id == req.source)
        .context("Unknown source clip")?;
    let a = &p.assets[&c.asset];
    ensure!(
        a.kind == MediaKind::Video && c.ramp.is_none() && (c.gain == 0. || !a.has_audio),
        "Choose an unramped, muted video shot"
    );
    let root = project_root(&req.project).canonicalize()?;
    ensure!(
        project_root(&req.output).canonicalize()? == root
            && req.output.extension().is_some_and(|s| s == "mp4")
            && !req.output.exists()
            && !req.edits.exists()
            && req.output != req.edits,
        "Use new files and put the .mp4 beside the project"
    );
    let file = req.output.file_name().context("Missing file name")?;
    let id = file
        .to_str()
        .context("Use a UTF-8 output name")?
        .to_string();
    let n = aligned(c.duration, p.fps)?;
    aligned(c.start, p.fps)?;
    let start = aligned(c.source_in, p.fps)?;
    let indices = samples(n, req.bias, req.factor, &req.snap)?;
    let num = p.fps.num;
    let den = p.fps.den;
    let high = num.checked_mul(req.factor).context("Rate overflow")?;
    ensure!(
        high as u64 <= 480 * den as u64,
        "Intermediate rate exceeds 480 fps"
    );
    let ops = vec![
        Edit::AssertClipWindow {
            id: c.id.clone(),
            asset: c.asset.clone(),
            track: c.track,
            start: c.start,
            source_in: c.source_in,
            duration: c.duration,
        },
        Edit::AddAsset {
            id: id.clone(),
            asset: Asset {
                path: file.into(),
                kind: MediaKind::Video,
                duration: c.duration,
                has_audio: false,
                generator: None,
            },
        },
        Edit::ReplaceShot {
            id: c.id.clone(),
            asset: id,
            source_in: 0,
        },
    ];
    let mut trial = p.clone();
    trial.apply(&ops)?;
    let input = root.join(&a.path).canonicalize()?;
    let before = draft::digest(&input)?;
    let pts = study::times(&input, "v:0")?;
    let end = start.checked_add(n).context("Shot overflow")?;
    ensure!(end <= pts.len(), "Insufficient source pictures");
    check_clock(&pts[..end], p.fps)?;
    let meta = media::command("ffprobe")?
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=pix_fmt,width,height,field_order,color_transfer",
            "-of",
            "json",
        ])
        .arg(&input)
        .output()?;
    ensure!(meta.status.success(), "Cannot inspect source format");
    let streams: Value = serde_json::from_slice(&meta.stdout)?;
    let v = &streams["streams"][0];
    ensure!(
        v["pix_fmt"] == "yuv420p"
            && v["field_order"] != "tt"
            && v["field_order"] != "bb"
            && v["field_order"] != "tb"
            && v["field_order"] != "bt"
            && v["color_transfer"] != "smpte2084"
            && v["color_transfer"] != "arib-std-b67"
            && ["width", "height"].iter().all(|k| v[*k]
                .as_u64()
                .is_some_and(|x| (32..=4096).contains(&x) && x % 2 == 0)),
        "Use progressive SDR yuv420p with even dimensions, 32–4096 pixels"
    );
    let select = indices
        .iter()
        .map(|i| format!("eq(n,{i})"))
        .collect::<Vec<_>>()
        .join("+");
    // minterpolate buffers lookahead. Pad after trimming, then select only
    // through the original last picture. No pixels cross either edit point.
    let filter = format!(
        "trim=start_frame={start}:end_frame={end},settb={den}/{num},setpts=N,\
         tpad=stop_mode=clone:stop=3,minterpolate=fps={high}/{den}:mi_mode=mci:mc_mode=aobmc:me_mode=bidir:vsbmc=1:scd=fdiff,\
         select='{select}',settb={den}/{num},setpts=N"
    );
    let stage = tempfile::Builder::new().suffix(".mp4").tempfile_in(&root)?;
    let status = media::command("ffmpeg")?
        .args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-y",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&input)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &filter,
            "-fps_mode",
            "cfr",
            "-r",
            &format!("{num}/{den}"),
            "-c:v",
            "libx264",
            "-crf",
            "12",
            "-preset",
            "veryfast",
            "-movflags",
            "+faststart",
        ])
        .arg(stage.path())
        .status()?;
    ensure!(status.success(), "Motion interpolation failed");
    let times = study::times(stage.path(), "v:0")?;
    ensure!(
        times.len() == n && before == draft::digest(&input)?,
        "Incomplete render or changed source"
    );
    check_clock(&times, p.fps)?;
    let after = draft::digest(stage.path())?;
    // Publish the verified media first. Never expose a batch with a missing source.
    stage.persist_noclobber(&req.output).map_err(|e| e.error)?;
    write_new(&req.edits, &ops).context("MP4 saved, unable to save the edit batch")?;
    Ok(
        json!({"frames":n,"source_start":start,"bias":req.bias,"factor":req.factor,"snap":req.snap,"samples":indices,"input_sha256":before,"output_sha256":after}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_both_pictures_and_reverses() {
        let f = samples(18, 0.65, 4, &[]).unwrap();
        let r = samples(18, -0.65, 4, &[]).unwrap();
        assert_eq!((f[0], f[17]), (0, 68));
        assert!(f.iter().zip(r.iter().rev()).all(|(a, b)| a + b == 68));
        assert!(samples(60, 0.95, 2, &[]).is_err());
        assert!(samples(18, f64::NAN, 4, &[]).is_err());
        assert!(samples(18, 0., 4, &[]).is_err());
    }
    #[test]
    fn snap_uses_real_frames_and_rejects_collisions() {
        let a = samples(18, 0.49, 4, &[2, 3, 12, 15]).unwrap();
        assert_eq!((a[2], a[3], a[12], a[15]), (4, 8, 40, 56));
        assert!(samples(18, 0.49, 4, &[18]).is_err());
        assert!(samples(18, 0.65, 4, &[1]).is_err());
    }
    #[test]
    fn rejects_cadence_changes_and_off_grid_trims() {
        let fps = Rate {
            num: 30000,
            den: 1001,
        };
        assert_eq!(aligned(24024, fps).unwrap(), 3);
        assert!(aligned(23900, fps).is_err());
        check_clock(&[0, 8008, 16016], fps).unwrap();
        assert!(check_clock(&[0, 8008, 17000], fps).is_err());
    }
}
