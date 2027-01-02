//! Non-destructive editing plans shared by interactive and automated clients.
use crate::{
    rhythm::{Cue, CueKind},
    Edit, Project, Rate, TimelineRange, TICKS_PER_SECOND,
};
use anyhow::{ensure, Context, Result};

/// First frame at or after an edit point. The last frame is the final valid seek.
pub fn frame_at(rate: Rate, tick: i64, last: u64) -> u64 {
    let n = i128::from(tick.max(0)) * i128::from(rate.num);
    let d = i128::from(TICKS_PER_SECOND) * i128::from(rate.den);
    ((n + d - 1) / d.max(1)).clamp(0, i128::from(last)) as u64
}

pub fn adjacent(p: &Project, current: u64, last: u64, forward: bool, markers: bool) -> Option<u64> {
    let choose = |best: Option<u64>, tick| {
        let f = frame_at(p.fps, tick, last);
        if forward && f > current {
            Some(best.unwrap_or(f).min(f))
        } else if !forward && f < current {
            Some(best.unwrap_or(f).max(f))
        } else {
            best
        }
    };
    if markers {
        p.markers.iter().map(|m| m.tick).fold(None, choose)
    } else {
        p.clips
            .iter()
            .flat_map(|c| [c.start, c.start + c.duration])
            .fold(None, choose)
    }
}

pub fn mark(p: &Project, frame: u64, out: bool) -> Result<Edit> {
    let mut range = p.timeline_range.unwrap_or(TimelineRange {
        start: 0,
        end: p.duration,
    });
    if out {
        range.end = p.fps.frame_tick(frame.saturating_add(1))?.min(p.duration);
        if range.end <= range.start {
            range.start = 0;
        }
    } else {
        range.start = p.fps.frame_tick(frame)?;
        if range.start >= range.end {
            range.end = p.duration;
        }
    }
    ensure!(range.start < range.end, "Playhead is outside the project");
    Ok(Edit::SetTimelineRange { range: Some(range) })
}

pub fn toggle_marker(p: &Project, frame: u64) -> Result<Edit> {
    let tick = p.fps.frame_tick(frame)?;
    ensure!(tick < p.duration, "Playhead is outside the project");
    let mut markers = p.markers.clone();
    match markers.binary_search_by_key(&tick, |m| m.tick) {
        Ok(i) => {
            ensure!(
                markers[i].kind == CueKind::Manual,
                "There is already an analysis marker here"
            );
            markers.remove(i);
        }
        Err(i) => markers.insert(
            i,
            Cue {
                tick,
                kind: CueKind::Manual,
                label: String::new(),
            },
        ),
    }
    Ok(Edit::SetMarkers { markers })
}

/// Close the selected clip's interval on its own track. Never displace music
/// or unrelated layers. Ambiguous overlaps require an explicit edit.
pub fn ripple_delete(p: &Project, id: &str) -> Result<Vec<Edit>> {
    let c = p
        .clips
        .iter()
        .find(|c| c.id == id)
        .context("Select a clip")?;
    ensure!(!p.track_locked(c.track), "Track is locked");
    let end = c.end().context("Clip end overflow")?;
    let mut ops = vec![Edit::RemoveClip { id: id.into() }];
    for other in p.clips.iter().filter(|v| v.id != id && v.track == c.track) {
        if other.start >= end {
            ops.push(Edit::MoveClip {
                id: other.id.clone(),
                track: c.track,
                start: other.start - c.duration,
            });
        } else {
            ensure!(
                other.end().is_some_and(|e| e <= c.start),
                "Resolve overlapping clips before a track ripple"
            );
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Asset, Clip, MediaKind, TrackSettings};
    fn test_project() -> Project {
        let mut p = Project::new(160, 90, Rate::STANDARD, 240000);
        let asset = Asset {
            path: "image.png".into(),
            kind: MediaKind::Image,
            duration: 240000,
            has_audio: false,
            generator: None,
        };
        p.apply(&[Edit::AddAsset {
            id: "a".into(),
            asset,
        }])
        .unwrap();
        for (name, start, t) in [
            ("first", 0, 0),
            ("second", 40000, 0),
            ("third", 90000, 0),
            ("other", 40000, 1),
        ] {
            p.apply(&[Edit::AddClip {
                clip: Clip::new(name.into(), "a".into(), start, 0, 40000, t),
            }])
            .unwrap();
        }
        p
    }
    #[test]
    fn track_ripple_preserves_gaps_and_other_tracks() {
        let mut p = test_project();
        let before = p
            .apply_with_history(&ripple_delete(&p, "second").unwrap())
            .unwrap();
        assert_eq!(
            p.clips.iter().find(|c| c.id == "third").unwrap().start,
            50000
        );
        assert_eq!(
            p.clips.iter().find(|c| c.id == "other").unwrap().start,
            40000
        );
        assert_eq!(before.clips.len(), 4);
        assert_eq!(p.duration, 240000);
    }
    #[test]
    fn reject_locked_or_overlapping_ripple() {
        let mut p = test_project();
        p.tracks.insert(
            0,
            TrackSettings {
                locked: true,
                ..Default::default()
            },
        );
        assert!(ripple_delete(&p, "second").is_err());
        p.tracks.clear();
        p.clips[2].start = 79000;
        assert!(ripple_delete(&p, "second").is_err());
    }
    #[test]
    fn seek_and_mark_at_fractional_and_high_rates() {
        for rate in [
            Rate::STANDARD,
            Rate::HIGH,
            Rate {
                num: 24000,
                den: 1001,
            },
            Rate {
                num: 2997,
                den: 100,
            },
        ] {
            let mut p = test_project();
            p.fps = rate;
            let at = rate.frame_tick(7).unwrap();
            assert_eq!(frame_at(rate, at, 99), 7);
            assert_eq!(frame_at(rate, at + 1, 99), 8);
            p.apply(&[mark(&p, 7, false).unwrap()]).unwrap();
            p.apply(&[mark(&p, 7, true).unwrap()]).unwrap();
            assert_eq!(p.timeline_range.unwrap().start, at);
            assert_eq!(p.timeline_range.unwrap().end, rate.frame_tick(8).unwrap());
            p.apply(&[mark(&p, 3, true).unwrap()]).unwrap();
            assert_eq!(p.timeline_range.unwrap().start, 0);
        }
    }
    #[test]
    fn marker_navigation_and_snap_on_both_edges() {
        use crate::timeline::{drag, DragKind};
        let mut p = test_project();
        p.apply(&[toggle_marker(&p, 31).unwrap()]).unwrap();
        assert_eq!(adjacent(&p, 0, 59, true, true), Some(31));
        assert_eq!(adjacent(&p, 31, 59, false, true), None);
        assert_eq!(adjacent(&p, 10, 59, true, false), Some(20));
        for target in [124000, 84000] {
            let preview = drag(&p, "first", DragKind::Move, target + 400, 0, 500, 0, true).unwrap();
            assert_eq!(preview.start, target);
            assert!(preview.snapped);
        }
        p.markers[0].kind = CueKind::Beat;
        assert!(toggle_marker(&p, 31).is_err());
        p.markers[0].kind = CueKind::Manual;
        p.apply(&[toggle_marker(&p, 31).unwrap()]).unwrap();
        assert!(p.markers.is_empty());
    }
}
