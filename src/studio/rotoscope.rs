//! Offline object selection. Rust owns media timing and the edit transaction.
//! One isolated CPU worker receives a frame at a time, never the project.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    time::Instant,
};
use video_editor::{
    diagnostics::fingerprint,
    native_render::Source,
    roto::{self, Frame, Matte},
    Clip, Rate,
};

#[derive(clap::Args)]
pub struct Request {
    project: PathBuf,
    edits: PathBuf,
    #[arg(long)]
    source: String,
    /// Zero-based timeline frame where selection starts.
    #[arg(long)]
    first: u64,
    /// Number of frames including the first (1–300).
    #[arg(long)]
    frames: u64,
    #[arg(long)]
    backward: bool,
    /// Normalized x,y in the untransformed source image.
    #[arg(long, value_parser = parse_point)]
    point: Point,
    /// JSON array of timeline frame corrections.
    #[arg(long)]
    guides: Option<PathBuf>,
    #[arg(long)]
    model: PathBuf,
    #[arg(long, default_value = "python3")]
    python: PathBuf,
    /// Make a silent foreground copy on this higher track.
    #[arg(long, requires = "id")]
    track: Option<i32>,
    #[arg(long, requires = "track")]
    id: Option<String>,
    #[arg(long)]
    invert: bool,
    #[arg(long, default_value_t = 0.35)]
    stability: f32,
}

type Point = [f64; 2];

fn valid(p: &Point) -> bool {
    p.iter().all(|v| (0.0..1.0).contains(v))
}

fn parse_point(s: &str) -> Result<Point> {
    let (x, y) = s.split_once(',').context("Expected x,y")?;
    let p = [x.parse()?, y.parse()?];
    ensure!(valid(&p), "Coordinates must be in [0,1)");
    Ok(p)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Stroke {
    keep: bool,
    radius: u32,
    points: Vec<Point>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Guide {
    frame: u64,
    point: Option<Point>,
    #[serde(default)]
    strokes: Vec<Stroke>,
}

fn guides(
    entries: Vec<Guide>,
    first: u64,
    last: u64,
    point: Point,
) -> Result<BTreeMap<u64, Guide>> {
    let mut map = BTreeMap::new();
    for g in entries {
        let f = g.frame;
        ensure!(
            (first.min(last)..=first.max(last)).contains(&f),
            "Guide outside range at {f}"
        );
        ensure!(
            g.point.is_some() || !g.strokes.is_empty(),
            "Empty guide at {f}"
        );
        if let Some(p) = g.point {
            ensure!(valid(&p) && f != first, "Invalid or duplicate point at {f}");
        }
        ensure!(
            g.strokes.len() <= 128
                && g.strokes.iter().all(|s| (1..=64).contains(&s.radius)
                    && (1..=2048).contains(&s.points.len())
                    && s.points.iter().all(valid)),
            "Invalid brush at {f}"
        );
        ensure!(map.insert(f, g).is_none(), "Duplicate guide at {f}");
    }
    map.entry(first)
        .or_insert_with(|| Guide {
            frame: first,
            ..Default::default()
        })
        .point = Some(point);
    Ok(map)
}

fn window(c: &Clip, fps: Rate, frame: u64) -> Result<(i64, i64)> {
    let t = fps.frame_tick(frame)?;
    let next = fps.frame_tick(frame.checked_add(1).context("Frame overflow")?)?;
    let end = c.end().context("Invalid clip")?;
    ensure!(
        (c.start..end).contains(&t),
        "Timeline frame {frame} is outside source clip"
    );
    let start = c.visual_tick(t - c.start);
    let stop = if next >= end {
        c.visual_tick(c.duration - 1) + 1
    } else {
        c.visual_tick(next - c.start)
    };
    ensure!(stop > start, "Repeated source tick at {frame}");
    Ok((start, stop))
}

fn edits(c: &Clip, dest: Option<(i32, &str)>, matte: Matte) -> Vec<Edit> {
    let action = if let Some((track, id)) = dest {
        let mut copy = c.clone();
        copy.track = track;
        copy.id = id.to_owned();
        copy.gain = 0.;
        copy.audio_effects = Default::default();
        for fx in &mut copy.effects {
            fx.edge = None;
        }
        copy.roto = Some(matte);
        Edit::AddClip { clip: copy }
    } else {
        Edit::SetRoto {
            id: c.id.clone(),
            roto: Some(matte),
        }
    };
    vec![
        Edit::AssertClipWindow {
            id: c.id.clone(),
            asset: c.asset.clone(),
            start: c.start,
            source_in: c.source_in,
            duration: c.duration,
            track: c.track,
        },
        action,
    ]
}

pub fn run(req: Request) -> Result<Value> {
    let clock = Instant::now();
    ensure!(!req.edits.try_exists()?, "Edits path already exists");
    ensure!(
        (1..=300).contains(&req.frames) && (0.0..=1.0).contains(&req.stability),
        "Expected 1–300 frames and stability in [0,1]"
    );
    let last = if req.backward {
        req.first.checked_sub(req.frames - 1)
    } else {
        req.first.checked_add(req.frames - 1)
    }
    .context("Invalid frame range")?;
    let entries = if let Some(path) = &req.guides {
        ensure!(
            path.metadata()?.len() <= 4 * 1024 * 1024,
            "Guides exceed 4 MiB"
        );
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        vec![]
    };
    let guide = guides(entries, req.first, last, req.point)?;
    let bytes = fs::read(&req.project)?;
    let mut p: Project = serde_json::from_slice(&bytes)?;
    p.validate()?;
    let c = p
        .clips
        .iter()
        .find(|c| c.id == req.source)
        .context("Unknown clip")?;
    let asset = &p.assets[&c.asset];
    ensure!(
        asset.kind == MediaKind::Video && asset.generator.is_none(),
        "Select a file-backed video clip"
    );
    ensure!(
        c.roto.is_none() && !p.track_locked(c.track),
        "Select an unlocked clip without a mask"
    );
    let dest = req.track.zip(req.id.as_deref());
    if let Some((track, id)) = dest {
        ensure!(
            track > c.track && !p.track_locked(track) && p.track_visible(track),
            "Choose a higher visible, unlocked track"
        );
        ensure!(
            !id.trim().is_empty()
                && p.clips.iter().all(|x| x.id != id
                    && (x.track != track
                        || x.start >= c.end().unwrap()
                        || c.start >= x.end().unwrap())),
            "Duplicate id or occupied track"
        );
    }
    let path = project_root(&req.project).join(&asset.path);
    ensure!(
        video_editor::animated_image::open(&path)?.is_none(),
        "Animated images unsupported"
    );
    let windows = (0..req.frames)
        .map(|i| {
            let f = if req.backward {
                req.first - i
            } else {
                req.first + i
            };
            Ok((f, window(c, p.fps, f)?))
        })
        .collect::<Result<Vec<_>>>()?;
    let hash = draft::digest(&path)?;
    let mut source = Source::open(&path, false)?;
    let first = source.at(windows[0].1 .0, false)?;
    let scale = (512.0 / f64::from(first.width().max(first.height()))).min(1.0);
    let width = (scale * f64::from(first.width())).round() as u32;
    let height = (scale * f64::from(first.height())).round() as u32;
    ensure!(
        width.min(height) >= 32,
        "Source too narrow for optical flow"
    );
    let mut child = Command::new(&req.python)
        .args([
            "-I",
            "-u",
            "-c",
            include_str!("../../scripts/roto_worker.py"),
        ])
        .arg(
            req.model
                .canonicalize()
                .context("Missing MagicTouch model")?,
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("Starting segmentation worker")?;
    let result = (|| -> Result<_> {
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        writeln!(
            input,
            "{}",
            json!({"width":width,"height":height,"stability":req.stability})
        )?;
        let mut line = String::new();
        output.read_line(&mut line)?;
        ensure!(
            line.trim() == "ready",
            "Worker initialization failed. Check model and Python dependencies"
        );
        let mut alpha = vec![0; (width * height) as usize];
        let mut frames = vec![];
        let mut samples = vec![];
        let mut size = 0;
        for (f, (start, end)) in windows {
            let frame = source.at(start, false)?;
            let (w, h) = (frame.width(), frame.height());
            let blank = Guide::default();
            writeln!(
                input,
                "{}",
                json!({"w":w,"h":h,"guide":guide.get(&f).unwrap_or(&blank)})
            )?;
            for row in frame.rgba().chunks_exact(frame.stride()) {
                input.write_all(&row[..w as usize * 4])?;
            }
            input.flush()?;
            line.clear();
            ensure!(
                output.read_line(&mut line)? > 0,
                "Worker stopped at timeline frame {f}"
            );
            let mut info: Value = serde_json::from_str(&line)?;
            if let Some(error) = info["error"].as_str() {
                anyhow::bail!("Timeline frame {f}: {error}")
            }
            output
                .read_exact(&mut alpha)
                .with_context(|| format!("Incomplete mask at frame {f}"))?;
            info["frame"] = json!(f);
            samples.push(info);
            let alpha = roto::encode(&alpha)?;
            size += alpha.len();
            ensure!(
                size <= 16 * 1024 * 1024,
                "Mask exceeds 16 MiB. Select fewer frames"
            );
            frames.push(Frame { start, end, alpha });
        }
        Ok((frames, samples))
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let (mut frames, samples) = result?;
    ensure!(status.success(), "Segmentation worker failed");
    frames.sort_by_key(|m| m.start);
    let ops = edits(
        c,
        dest,
        Matte {
            width,
            height,
            frames,
            invert: req.invert,
            passthrough: dest.is_none(),
        },
    );
    p.apply(&ops)?;
    ensure!(
        draft::digest(&path)? == hash && fs::read(&req.project)? == bytes,
        "Source or project changed during tracking"
    );
    write_new(&req.edits, &ops)?;
    Ok(
        json!({"revision":fingerprint(&bytes),"source_sha256":hash,"frames":req.frames,"width":width,"height":height,"samples":samples,"elapsed_ms":clock.elapsed().as_millis()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip() -> Clip {
        Clip::new("v".into(), "a".into(), 8000, 1234, 18000, 0)
    }
    #[test]
    fn follows_visual_clock_and_trims_final_window() {
        let fps = Rate { num: 30, den: 1 };
        let mut c = clip();
        assert!(window(&c, fps, 0).is_err());
        assert_eq!(window(&c, fps, 1).unwrap(), (1234, 9234));
        assert_eq!(window(&c, fps, 3).unwrap(), (17234, 19234));
        assert!(window(&c, fps, 4).is_err());
        c.ramp = Some(video_editor::effects::Ramp {
            bias: 0.45,
            length: c.duration,
            offset: 0,
        });
        let a = window(&c, fps, 1).unwrap();
        let b = window(&c, fps, 2).unwrap();
        assert_eq!(a.1, b.0);
        assert_eq!(a.1, c.visual_tick(8000));
        assert_ne!(a.1, 9234);
    }

    #[test]
    fn corrections_are_bounded_and_unambiguous_in_reverse() {
        for bad in ["NaN,0.2", "0.1,1", "1,2,3", "inf,-0.1"] {
            assert!(parse_point(bad).is_err());
        }
        let read = |s: &str| guides(serde_json::from_str(s).unwrap(), 9, 4, [0.4, 0.5]);
        let m=read(r#"[{"frame":9,"strokes":[{"keep":true,"points":[[0,0]],"radius":2}]},{"frame":4,"point":[0.1,0.2]}]"#).unwrap();
        assert_eq!(m[&9].point, Some([0.4, 0.5]));
        assert_eq!(m[&9].strokes.len(), 1);
        for bad in [
            r#"[{"frame":9,"point":[0,0]}]"#,
            r#"[{"frame":5,"point":[0,0]},{"frame":5,"point":[0,0]}]"#,
            r#"[{"frame":3,"point":[0,0]}]"#,
            r#"[{"frame":8,"strokes":[{"keep":false,"points":[],"radius":0}]}]"#,
        ] {
            assert!(read(bad).is_err());
        }
    }

    #[test]
    fn foreground_copy_retains_source_window_and_mutes_audio() {
        let c = clip();
        let m = Matte {
            width: 1,
            height: 1,
            frames: vec![Frame {
                start: 1234,
                end: 9234,
                alpha: roto::encode(&[255]).unwrap(),
            }],
            invert: false,
            passthrough: false,
        };
        let ops = edits(&c, Some((3, "front")), m);
        assert!(matches!(ops[0], Edit::AssertClipWindow { .. }));
        let Edit::AddClip { clip: x } = &ops[1] else {
            panic!()
        };
        assert_eq!(
            (x.source_in, x.duration, x.start),
            (c.source_in, c.duration, c.start)
        );
        assert_eq!(x.gain, 0.);
        assert_eq!(x.track, 3);
        assert!(c.roto.is_none() && !x.roto.as_ref().unwrap().passthrough);
    }
}
