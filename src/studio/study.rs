//! Analyze the delivered media, retaining real presentation timestamps.
use super::*;
use std::{io::Read, process::Stdio};
use video_editor::media;
const W: usize = 96;
const H: usize = 54;
const N: usize = W * H;
pub(super) fn raw(file: &Path, params: &[&str], max: usize) -> Result<Vec<u8>> {
    let mut child = media::command("ffmpeg")?
        .args([
            "-v",
            "error",
            "-nostdin",
            "-xerror",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(file)
        .args(params)
        .arg("-")
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = vec![];
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(max as u64 + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > max {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    ensure!(bytes.len() <= max, "Analysis limit exceeded");
    ensure!(status.success(), "Media decode failed");
    Ok(bytes)
}
pub fn audio(file: &Path) -> Result<Vec<f32>> {
    let bytes = raw(
        file,
        &[
            "-map", "0:a:0", "-vn", "-ac", "1", "-ar", "8000", "-f", "f32le",
        ],
        8000 * 4 * 900,
    )?;
    Ok(bytes
        .chunks_exact(4)
        .map(|x| f32::from_le_bytes(x.try_into().unwrap()))
        .collect())
}
pub(super) fn times(file: &Path, stream: &str) -> Result<Vec<i64>> {
    let p = media::command("ffprobe")?
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            stream,
            "-show_entries",
            "frame=best_effort_timestamp_time",
            "-of",
            "csv=p=0",
        ])
        .arg(file)
        .output()?;
    ensure!(p.status.success(), "Timestamp inspection failed");
    let mut result = vec![];
    for line in std::str::from_utf8(&p.stdout)?.lines() {
        let Some(x) = line
            .split(',')
            .next()
            .and_then(|t| t.trim().parse::<f64>().ok())
        else {
            continue;
        };
        ensure!(
            x.is_finite() && x.abs() < 1e8,
            "Invalid presentation timestamp"
        );
        result.push((x * 240000.).round() as i64);
    }
    Ok(result)
}
pub(super) fn check_draft(p: &Project, draft: &Path) -> Result<(String, Vec<i64>)> {
    let expected = video_editor::diagnostics::project_summary(p)?["frame_count"]
        .as_u64()
        .context("No frame count")?;
    ensure!(expected <= 60000, "Analyze at most 60000 frames");
    let hash = draft::digest(draft)?;
    let pts = study::times(draft, "v:0")?;
    ensure!(
        pts.len() == expected as usize && !pts.is_empty(),
        "Draft frame count differs from the full project"
    );
    let tolerance = (p.fps.frame_tick(1)? / 8).max(1);
    for (i, t) in pts.iter().enumerate() {
        ensure!(
            (i128::from(*t) - i128::from(pts[0]) - i128::from(p.fps.frame_tick(i as u64)?)).abs()
                <= i128::from(tolerance),
            "Draft must match the project cadence"
        );
    }
    Ok((hash, pts))
}
fn interval(a: &[i64]) -> i64 {
    let mut d: Vec<_> = a.windows(2).map(|x| x[1] - x[0]).collect();
    d.sort_unstable();
    d.get(d.len() / 2).copied().unwrap_or(0)
}
pub(super) fn nearest(cues: &[Cue], t: i64) -> Option<i64> {
    let j = cues.partition_point(|m| m.tick < t);
    cues[j.saturating_sub(1)..(j + 1).min(cues.len())]
        .iter()
        .min_by_key(|c| c.tick.abs_diff(t))
        .map(|m| t - m.tick)
}
pub(super) fn motion(a: &[u8], b: &[u8]) -> (i32, i32, f64, f64) {
    // Sparse block matching at five zoom hypotheses. Always compare against zero motion.
    let mut best = (0, 0, 1., f64::MAX);
    for z in [1., 1.04, 0.96, 1.09, 0.91] {
        for dy in [0, -1, 1, -2, 2, -3, 3] {
            for dx in [0, -1, 1, -2, 2, -3, 3, -4, 4] {
                let mut e = 0.;
                let mut n = 0.;
                for y in (7..47).step_by(5) {
                    for x in (10..86).step_by(5) {
                        let sx = (((x as f64 - 48.) * z + 48.).round() as i32 + dx) as usize;
                        let sy = (((y as f64 - 27.) * z + 27.).round() as i32 + dy) as usize;
                        e += a[y * W + x].abs_diff(b[sy * W + sx]) as f64;
                        n += 1.;
                    }
                }
                if e / n < best.3 {
                    best = (dx, dy, z, e / n)
                }
            }
        }
    }
    best
}
fn spans(d: &[bool], pts: &[i64], min: usize) -> Vec<Value> {
    let mut start = 0;
    let mut out = vec![];
    for i in 0..=d.len() {
        if i < d.len() && d[i] {
            continue;
        }
        if i - start >= min {
            out.push(
                json!({"first_frame":start,"last_frame":i-1,"tick":pts[start],"frames":i-start}),
            );
        }
        start = i + 1;
    }
    out
}
pub fn inspect(
    file: &Path,
    minimum: usize,
    threshold: f64,
    edits: Option<PathBuf>,
) -> Result<Value> {
    ensure!(
        minimum >= 1 && (1.0..=255.0).contains(&threshold),
        "Invalid thresholds"
    );
    let file = file.canonicalize()?;
    let info = video_editor::media_report::report(&file, false, true)?;
    ensure!(info["has_video"] == true, "Need video");
    ensure!(
        info["format"]["duration"]
            .as_str()
            .context("Missing duration")?
            .parse::<f64>()?
            <= 900.,
        "Up to 15 minutes per study"
    );
    let video = info["streams"]
        .as_array()
        .and_then(|a| a.iter().find(|v| v["codec_type"] == "video"))
        .context("Missing video stream")?;
    let mut pts = times(&file, "v:0")?;
    ensure!(
        !pts.is_empty() && pts.len() <= 60000,
        "Need 1 to 60000 timed frames"
    );
    let first = pts[0];
    for t in &mut pts {
        *t -= first;
    }
    let delta = interval(&pts);
    let mut warnings = vec![];
    let gaps: Vec<_> = pts
        .windows(2)
        .enumerate()
        .filter(|(_, w)| w[1] <= w[0] || w[1] - w[0] > delta * 3 / 2)
        .map(|(i, _)| i + 1)
        .collect();
    if !gaps.is_empty() {
        warnings.push("Irregular frame intervals. Check cadence or variable frame rate.")
    }
    let mut cues = vec![];
    let mut sound = Value::Null;
    if info["has_audio"] == true {
        let pcm = audio(&file)?;
        let clock = times(&file, "a:0")?;
        let origin = *clock.first().context("Missing audio timestamps")?;
        let span = clock.last().unwrap() - origin + interval(&clock);
        let drift = span - pcm.len() as i64 * 30;
        let trusted = drift.abs() < 24000;
        let mut r = rhythm::analyze(&pcm, 1, 8000)?;
        for m in &mut r.cues {
            m.tick += origin - first
        }
        if trusted {
            cues = r.cues.clone()
        } else {
            warnings.push("Audio sample duration disagrees with timestamps. Sync offsets withheld.")
        }
        if info["loudness"]["true_peak_dbtp"]
            .as_f64()
            .is_some_and(|v| v >= 0.)
        {
            warnings.push("True peak reaches or exceeds 0 dBTP");
        }
        sound = json!({"analysis":r,"clock_error_ticks":drift,"clock_consistent":trusted,"loudness":info["loudness"]});
    } else {
        warnings.push("No audio stream");
    }
    let bytes = raw(
        &file,
        &[
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            "scale=96:54:flags=area,format=gray",
            "-fps_mode",
            "passthrough",
            "-f",
            "rawvideo",
        ],
        pts.len() * N,
    )?;
    ensure!(
        bytes.len() == pts.len() * N,
        "Decoded frame count and timestamps disagree"
    );
    let mut dark = vec![];
    let mut still = vec![];
    let mut cuts = vec![];
    let mut moves = vec![];
    let mut markers = vec![];
    for (i, b) in bytes.chunks_exact(N).enumerate() {
        let t = pts[i];
        let luma = b.iter().map(|x| u32::from(*x)).sum::<u32>() as f64 / N as f64;
        dark.push(b.iter().filter(|&&x| x < 12).count() * 100 > N * 98);
        if i == 0 {
            still.push(false);
            continue;
        }
        let a = &bytes[(i - 1) * N..i * N];
        let diff = a
            .iter()
            .zip(b)
            .map(|(x, y)| x.abs_diff(*y) as u32)
            .sum::<u32>() as f64
            / N as f64;
        still.push(diff <= 0.18);
        if diff >= threshold {
            cuts.push(json!({"frame":i,"tick":t,"difference":diff,"mean_luma":luma,"picture_minus_hit_ticks":nearest(&cues,t)}));
            if markers.last().is_none_or(|m: &Cue| m.tick < t) {
                markers.push(Cue {
                    tick: t,
                    kind: CueKind::Cut,
                    label: format!("Frame {i}"),
                });
            }
        } else if diff > 1.5 && i % 3 == 0 {
            let (x, y, z, e) = motion(a, b);
            if e < diff * 0.8 && (x != 0 || y != 0 || z != 1.) {
                moves.push(json!({"frame":i,"tick":t,"dx":x,"dy":y,"scale":z,"error":e}));
            }
        }
    }
    let holds = spans(&still, &pts, minimum);
    let black = spans(&dark, &pts, 1);
    if !black.is_empty() {
        warnings.push("Near-black frames detected");
    }
    if !holds.is_empty() {
        warnings.push("Possible held frames. Inspect intentional stills and cuts.");
    }
    if let Some(out) = edits {
        rhythm::validate(&markers, pts.last().copied().unwrap() + 1)?;
        write_new(&out, &[Edit::SetMarkers { markers }])?;
    }
    ensure!(
        draft::digest(&file)? == info["file_sha256"].as_str().unwrap(),
        "Source changed during review"
    );
    Ok(
        json!({"file_sha256":info["file_sha256"],"ticks_per_second":240000,"frames":pts.len(),"video_ticks":pts.last().unwrap()+delta,"avg_frame_rate":video["avg_frame_rate"],"audio":sound,"cut_candidates":cuts,"motion_96x54":moves,"review":{"warnings":warnings,"near_black":black,"repeat_intervals":holds,"irregular_frame_intervals":gaps}}),
    )
}

// Pearson correlation of short energy envelopes, followed by waveform alignment.
fn score(a: &[f32], b: &[f32]) -> f64 {
    let (mut xy, mut xx, mut yy, mut sx, mut sy) = (0., 0., 0., 0., 0.);
    for (&x, &y) in a.iter().zip(b) {
        let x = x as f64;
        let y = y as f64;
        xx += x * x;
        yy += y * y;
        xy += x * y;
        sx += x;
        sy += y;
    }
    let n = a.len() as f64;
    (xy * n - sx * sy) / ((xx * n - sx * sx) * (yy * n - sy * sy)).max(1e-25).sqrt()
}
pub fn offset(a: &[f32], b: &[f32], range: usize) -> Result<(i64, f64, f64)> {
    ensure!(
        (1..=30000).contains(&range) && a.len() >= 8000 && b.len() >= 8000,
        "Use at least 1 second of sound and search 1–30000 ms"
    );
    let envelope = |s: &[f32]| {
        s.chunks_exact(40)
            .map(|w| w.iter().map(|v| v * v).sum::<f32>().sqrt())
            .collect::<Vec<_>>()
    };
    let x = envelope(a);
    let y = envelope(b);
    let find = |a: &[f32], b: &[f32], lags: std::ops::RangeInclusive<i64>, step: usize| {
        let mut best = (0, -2.);
        for lag in lags {
            let i = (-lag).max(0) as usize;
            let j = lag.max(0) as usize;
            let n = a.len().saturating_sub(i).min(b.len().saturating_sub(j));
            if n < a.len().min(b.len()) / 2 {
                continue;
            }
            let val = if step == 1 {
                score(&a[i..i + n], &b[j..j + n])
            } else {
                let aa = a[i..i + n]
                    .iter()
                    .step_by(step)
                    .copied()
                    .collect::<Vec<_>>();
                let bb = b[j..j + n]
                    .iter()
                    .step_by(step)
                    .copied()
                    .collect::<Vec<_>>();
                score(&aa, &bb)
            };
            if val > best.1 {
                best = (lag, val);
            }
        }
        best
    };
    let r = (range / 5) as i64;
    let (lag, _) = find(&x, &y, -r..=r, (x.len() / 3000).max(1));
    let lim = (range * 8) as i64;
    let (shift, confidence) = find(
        a,
        b,
        (lag * 40 - 60).max(-lim)..=(lag * 40 + 60).min(lim),
        1,
    );
    let (i, j) = ((-shift).max(0) as usize, shift.max(0) as usize);
    let n = (a.len() - i).min(b.len() - j);
    let mut worst = 1f64;
    for k in 0..4 {
        let l = k * n / 4;
        let h = (k + 1) * n / 4;
        let u = &a[i + l..i + h];
        let v = &b[j + l..j + h];
        if u.iter().any(|x| x.abs() > 0.001) {
            worst = worst.min(score(u, v));
        }
    }
    Ok((shift * 30, confidence, worst))
}
pub fn replace(
    path: &Path,
    id: &str,
    master: &Path,
    ms: usize,
    output: Option<PathBuf>,
) -> Result<Value> {
    let mut p = Project::load(path)?;
    let asset = p.assets.get(id).context("Unknown asset")?;
    ensure!(
        asset.kind == MediaKind::Audio,
        "Replace a separate audio asset"
    );
    let master = master.canonicalize()?;
    let old = project_root(path).join(&asset.path).canonicalize()?;
    let mut updated = video_editor::probe(&master, Some(MediaKind::Audio))?;
    updated.path = master.clone();
    let (shift, confidence, worst) = offset(&audio(&old)?, &audio(&master)?, ms)?;
    let mut ops = vec![Edit::RelinkAsset {
        id: id.into(),
        asset: updated,
    }];
    for c in p.clips.iter().filter(|c| c.asset == id) {
        ensure!(
            !p.track_locked(c.track) && !p.caption_links.values().any(|l| l.clip_id == c.id),
            "Locked or linked clip. Resolve timing manually."
        );
        let mut clip = c.clone();
        clip.source_in = clip
            .source_in
            .checked_add(shift)
            .context("Offset overflow")?;
        ops.push(Edit::RemoveClip { id: c.id.clone() });
        ops.push(Edit::AddClip { clip });
    }
    if let Some(out) = output {
        ensure!(
            confidence >= 0.85 && worst >= 0.70,
            "Match too weak or drifting. No replacement written"
        );
        p.apply(&ops)?;
        write_new(&out, &ops)?;
    }
    Ok(
        json!({"offset_ticks":shift,"correlation":confidence,"lowest_quarter_correlation":worst,"affected_clips":(ops.len()-1)/2}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recover_offset() -> Result<()> {
        let a = (0..20000)
            .map(|i| ((i as f32 * 0.1723).sin() * (i as f32 * 0.00024).cos()).powi(3))
            .collect::<Vec<_>>();
        let mut b = vec![0.; 3200];
        b.extend_from_slice(&a);
        let (s, c, w) = offset(&a, &b, 1000)?;
        assert_eq!(s, 96000);
        assert!(c > 0.99 && w > 0.99);
        assert_eq!(offset(&b, &a, 1000)?.0, -96000);
        Ok(())
    }
    #[test]
    fn cue_and_span_boundaries() {
        let pts = [0, 8000, 16000, 24000];
        assert_eq!(spans(&[false, true, true, true], &pts, 3)[0]["frames"], 3);
        assert_eq!(
            nearest(
                &[Cue {
                    tick: 16000,
                    kind: CueKind::Beat,
                    label: String::new()
                }],
                8000
            ),
            Some(-8000)
        );
        assert_eq!(nearest(&[], 10), None);
    }
}

pub fn reconstruct(file: &Path, out: &Path, threshold: f64) -> Result<Value> {
    use video_editor::{Clip, Rate};
    let report = inspect(file, 3, threshold, None)?;
    let src = video_editor::probe(file, Some(MediaKind::Video))?;
    let meta = video_editor::native_media::probe(file)?;
    let rate = report["avg_frame_rate"]
        .as_str()
        .and_then(|s| s.split_once('/'))
        .and_then(|(n, d)| {
            Some(Rate {
                num: n.parse().ok()?,
                den: d.parse().ok()?,
            })
        })
        .filter(|r| r.den > 0 && r.num >= r.den && u64::from(r.num) <= 240 * u64::from(r.den))
        .unwrap_or(Rate { num: 30, den: 1 });
    let end = src.duration.min(
        report["video_ticks"]
            .as_i64()
            .context("Missing picture duration")?,
    );
    let mut p = Project::new(meta.width.try_into()?, meta.height.try_into()?, rate, end);
    let gap = rate.frame_tick(2)?;
    let mut start = 0;
    for t in report["cut_candidates"]
        .as_array()
        .context("Missing cut list")?
        .iter()
        .filter_map(|c| c["tick"].as_i64())
        .chain([end])
    {
        if t != end && (t - start < gap || end - t < gap) {
            continue;
        }
        if t <= start {
            continue;
        }
        let mut c = Clip::new(
            format!("shot-{:03}", p.clips.len() + 1),
            "source".into(),
            start,
            start,
            t - start,
            1,
        );
        c.gain = 0.;
        p.clips.push(c);
        if t < end {
            p.markers.push(Cue {
                tick: t,
                kind: CueKind::Cut,
                label: format!("Cut {}", p.clips.len()),
            });
        }
        start = t;
    }
    let shots = p.clips.len();
    if src.has_audio {
        p.clips.push(Clip::new(
            "soundtrack".into(),
            "source".into(),
            0,
            0,
            end,
            0,
        ));
        p.tracks.entry(0).or_default().visible = false;
    }
    p.assets.insert("source".into(), src);
    p.validate()?;
    ensure!(
        draft::digest(file)?
            == report["file_sha256"]
                .as_str()
                .context("Missing source hash")?,
        "Source changed"
    );
    write_new(out, &p)?;
    Ok(json!({"shots":shots,"project":out,"analysis":report}))
}
