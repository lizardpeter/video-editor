use super::*;
use video_editor::{
    animation::{Curve, Easing, Keyframe},
    Clip,
};

/// Three editable masks. The reveal ends at each requested cue, with the last shot expanding.
pub fn panels(
    project: &Path,
    shots: &[String],
    ticks: &[i64],
    track: i32,
    dest: &Path,
) -> Result<Value> {
    let mut p = Project::load(project)?;
    ensure!(
        shots.len() == 3
            && ticks.len() == 4
            && ticks
                .windows(2)
                .all(|t| t[1].checked_sub(t[0]).is_some_and(|v| v >= 8000))
            && ticks[0] >= 0
            && ticks[3] < p.duration
            && track <= i32::MAX - 2,
        "Choose three clips and four ascending cue ticks, at least 8000 ticks apart"
    );
    ensure!(
        !p.clips
            .iter()
            .any(|c| (track..=track + 2).contains(&c.track)),
        "Choose three empty tracks"
    );
    let mut edits = vec![];
    for (i, shot) in shots.iter().enumerate() {
        let src = p
            .clips
            .iter()
            .find(|s| s.id == *shot)
            .context("Missing panel source")?;
        let asset = &p.assets[&src.asset];
        let start = (ticks[i] - 48000).max(if i == 0 { 0 } else { ticks[i - 1] });
        let length = p.duration - start;
        ensure!(
            asset.kind != MediaKind::Audio
                && (asset.kind == MediaKind::Image || length <= src.duration),
            "Insufficient source frames for panel {}",
            i + 1
        );
        let mut c = Clip::new(
            format!("panel-{}-{track}", i + 1),
            src.asset.clone(),
            start,
            src.source_in,
            length,
            track + i as i32,
        );
        c.gain = 0.;
        let top = [2. / 3., 0., 1. / 3.][i];
        let bottom = top + 1. / 3.;
        let build = |from: f64, to: f64, last: f64| {
            let mut keys = vec![];
            if ticks[i] > start {
                keys.push(Keyframe {
                    tick: 0,
                    value: from,
                    easing: Easing::Smootherstep,
                });
            }
            keys.push(Keyframe {
                tick: ticks[i] - start,
                value: to,
                easing: Easing::Linear,
            });
            if i == 2 {
                let lift = (ticks[3] - 72000).max(ticks[i]);
                if lift > ticks[i] {
                    keys.push(Keyframe {
                        tick: lift - start,
                        value: to,
                        easing: Easing::Smootherstep,
                    });
                }
                keys.push(Keyframe {
                    tick: ticks[3] - start,
                    value: last,
                    easing: Easing::Linear,
                });
            }
            Curve {
                default: to,
                keys,
                layers: vec![],
            }
        };
        c.mask.top = build((top + bottom) / 2., top, 0.);
        c.mask.bottom = build((top + bottom) / 2., bottom, 1.);
        edits.push(Edit::AddClip { clip: c });
    }
    p.apply(&edits)?;
    write_new(dest, &edits)?;
    Ok(json!({"layers":3,"land":ticks[3]}))
}
pub fn review(path: &Path, file: &Path) -> Result<Value> {
    let p = Project::load(path)?;
    let encoded = study::inspect(file, 3, 32., None)?;
    let expected = video_editor::diagnostics::project_summary(&p)?["frame_count"]
        .as_u64()
        .unwrap();
    let mut risks = vec![];
    let library = video_editor::fonts::Library::portable()?;
    for caption in &p.captions {
        let r = video_editor::text::CaptionRaster::new(caption, &library, p.width, p.height)?;
        let (x, y) = caption.style.position(p.width, p.height, r.width, r.height);
        if x < p.width as i32 / 20
            || y < p.height as i32 / 20
            || x as u32 + r.width > p.width * 95 / 100
            || y as u32 + r.height > p.height * 92 / 100
        {
            risks.push(json!({"caption":caption.id,"box":[x,y,r.width,r.height],"suggestion":"Check device safe area and caption padding"}));
        }
    }
    let mix = mix(&p, path)?;
    let frame_match = encoded["frames"] == expected;
    let mut problems = vec![];
    if !frame_match {
        problems.push("Frame count differs from full project");
    }
    if mix.overload_samples > 0 {
        problems.push("Over-range audio before sample clamping");
    }
    if encoded["audio"].is_null() && mix.peak > 0.001 {
        problems.push("Missing soundtrack");
    }
    if !risks.is_empty() {
        problems.push("Caption safe-area review");
    }
    let mut near_cuts = vec![];
    for span in encoded["review"]["repeat_intervals"]
        .as_array()
        .context("Missing review")?
    {
        let end = p.fps.frame_tick(span["last_frame"].as_u64().unwrap() + 1)?;
        for c in &p.clips {
            if c.start > 0 && c.start.abs_diff(end) <= p.fps.frame_tick(2)? as u64 {
                near_cuts.push(json!({"clip":c.id,"tick":c.start,"run":span}));
            }
        }
    }
    Ok(
        json!({"review_needed":!problems.is_empty()||!encoded["review"]["warnings"].as_array().unwrap().is_empty(),"warnings":problems,"expected_frames":expected,"frame_count_matches":frame_match,"pre_clamp_overloads":mix.overload_samples,"caption_risks":risks,"holds_near_edits":near_cuts,"encoded":encoded}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_land() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let out = dir.path().join("ops.json");
        let path = Path::new("examples/surface-pin.json");
        panels(
            path,
            &["panel".into(), "stage".into(), "panel".into()],
            &[48000, 150000, 270000, 390000],
            2,
            &out,
        )?;
        let mut p = Project::load(path)?;
        p.apply(&serde_json::from_slice::<Vec<Edit>>(&fs::read(out)?)?)?;
        let c = p.clips.last().unwrap();
        assert!(c.mask.top.sample(270000 - c.start) > 0.3);
        assert_eq!(c.mask.bottom.sample(390000 - c.start), 1.);
        assert_eq!(c.mask.top.sample(390000 - c.start), 0.);
        Ok(())
    }
}
