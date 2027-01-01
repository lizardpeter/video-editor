//! Read the rendered composition around known cuts. Motion is measured on
//! each side independently, never across the discontinuity itself.
use super::*;
use video_editor::{cuts::Style, Clip};
const SIZE: usize = 96 * 54;
pub struct Options {
    pub track: i32,
    pub frames: u64,
    pub tolerance_ms: u32,
    pub spacing_ms: u32,
    pub strength: f64,
}

fn direction(a: &[u8], b: &[u8]) -> Option<Style> {
    let (dx, dy, scale, err) = study::motion(a, b);
    let mut base = 0.;
    for y in (7..47).step_by(5) {
        for x in (10..86).step_by(5) {
            base += a[y * 96 + x].abs_diff(b[y * 96 + x]) as f64;
        }
    }
    base /= 128.;
    if base < 2.0 || err > base * 0.84 {
        return None;
    }
    if (scale - 1.).abs() > 0.03 && dx.abs() + dy.abs() <= 1 {
        return Some(if scale > 1. {
            Style::PushIn
        } else {
            Style::PullOut
        });
    }
    if dy.abs() * 96 > dx.abs() * 54 {
        Some(if dy < 0 { Style::Rise } else { Style::Fall })
    } else if dx != 0 {
        Some(if dx < 0 {
            Style::WhipLeft
        } else {
            Style::WhipRight
        })
    } else {
        None
    }
}

fn choose(before: Option<Style>, after: Option<Style>) -> Option<Style> {
    match (before, after) {
        (Some(a), Some(b)) if a != b => None,
        (Some(a), _) | (_, Some(a)) => Some(a),
        _ => None,
    }
}

fn guard(c: &Clip) -> Edit {
    Edit::AssertClipWindow {
        id: c.id.clone(),
        asset: c.asset.clone(),
        start: c.start,
        source_in: c.source_in,
        duration: c.duration,
        track: c.track,
    }
}

pub fn suggest(path: &Path, draft: &Path, dest: &Path, opt: Options) -> Result<Value> {
    let mut p = Project::load(path)?;
    ensure!(
        p.duration <= 240000 * 900
            && opt.frames >= 2
            && opt.frames <= 120
            && opt.tolerance_ms <= 500
            && (0.01..=1.).contains(&opt.strength),
        "Check project length, frames, tolerance and strength"
    );
    ensure!(
        p.track_visible(opt.track) && !p.track_locked(opt.track),
        "Choose a visible unlocked picture track"
    );
    let ticks = p.fps.frame_tick(opt.frames)?;
    let mut shots = p
        .clips
        .iter()
        .filter(|c| c.track == opt.track && p.assets[&c.asset].kind != MediaKind::Audio)
        .collect::<Vec<_>>();
    shots.sort_by_key(|c| c.start);
    ensure!(shots.len() >= 2, "Need two or more shots");
    let draft = draft.canonicalize()?;
    let expected = video_editor::diagnostics::project_summary(&p)?["frame_count"]
        .as_u64()
        .context("No frame count")?;
    ensure!(expected <= 60000, "Analyze at most 60000 frames");
    let hash = draft::digest(&draft)?;
    let pts = study::times(&draft, "v:0")?;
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
    let data = study::raw(
        &draft,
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
        pts.len() * SIZE,
    )?;
    ensure!(
        data.len() == pts.len() * SIZE && draft::digest(&draft)? == hash,
        "Draft decoding mismatch or file changed"
    );
    let frame = |idx: usize| &data[idx * SIZE..(idx + 1) * SIZE];
    let mix = mix(&p, path)?;
    let mut ops = vec![];
    let mut choices = vec![];
    let mut last = None;
    let mut last_style = None;
    for pair in shots.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let t = b.start;
        // Use the project's exact frame clock to avoid timestamp rounding at NTSC cuts.
        let i = ((i128::from(t) * i128::from(p.fps.num) + 240000 * i128::from(p.fps.den) - 1)
            / (240000 * i128::from(p.fps.den))) as usize;
        let delta = study::nearest(&mix.cues, t);
        let mut before = None;
        let mut after = None;
        let existing = a.effects.iter().chain(&b.effects).any(|f| f.edge.is_some());
        let reason = if a.end() != Some(t) {
            "gap or overlap"
        } else if existing {
            "existing transition"
        } else if a.duration.min(b.duration) < ticks.max(p.fps.frame_tick(3)?)
            || i < 3
            || i + 2 >= pts.len()
        {
            "short shot"
        } else if a.effects.len() >= 8 || b.effects.len() >= 8 {
            "effect limit"
        } else if delta.is_none_or(|v| v.unsigned_abs() > u64::from(opt.tolerance_ms) * 240) {
            "no nearby hit"
        } else if last.is_some_and(|s| t - s < (i64::from(opt.spacing_ms) * 240).max(2 * ticks)) {
            "spacing"
        } else {
            before = direction(frame(i - 3), frame(i - 1));
            after = direction(frame(i), frame(i + 2));
            let proposed = choose(before, after);
            if proposed.is_some()
                && proposed == last_style
                && last.is_some_and(|s| t - s < 3 * 240000)
            {
                "repeated move"
            } else if let Some(style) = proposed {
                last_style = Some(style);
                ops.extend([
                    guard(a),
                    guard(b),
                    Edit::CutTransition {
                        left: a.id.clone(),
                        right: b.id.clone(),
                        style: Some(style),
                        ticks,
                        strength: opt.strength,
                    },
                ]);
                last = Some(t);
                "proposed"
            } else {
                "weak or conflicting motion"
            }
        };
        choices.push(json!({"frame":i,"tick":t,"left":a.id,"right":b.id,"cut_minus_hit_ticks":delta,"before":before,"after":after,"decision":reason}));
    }
    p.apply(&ops)?;
    write_new(dest, &ops)?;
    Ok(
        json!({"draft_sha256":hash,"ticks_per_second":240000,"suggestions":ops.len()/3,"cuts":choices}),
    )
}
#[test]
fn direction_requires_evidence() {
    let a: Vec<_> = (0..SIZE)
        .map(|i| ((i * 7387 + i * i * 97) % 251) as u8)
        .collect();
    assert_eq!(direction(&a, &a), None);
    let mut b = a.clone();
    b.rotate_left(3);
    assert_eq!(direction(&a, &b), Some(Style::WhipLeft));
    assert_eq!(direction(&b, &a), Some(Style::WhipRight));
    assert_eq!(choose(direction(&a, &b), direction(&b, &a)), None);
}
