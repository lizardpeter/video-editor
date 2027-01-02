//! Target-independent command planning. Platform adapters only collect user
//! input, call these functions and apply the resulting transaction.
use anyhow::{ensure, Context, Result};
use editor_core::{
    cuts::{Side, Style},
    roto::Matte,
    Clip, Edit, MediaKind, Project,
};
use serde::{Deserialize, Serialize};

pub const TRANSITIONS: [(Style, &str); 10] = [
    (Style::WhipLeft, "Whip left"),
    (Style::WhipRight, "Whip right"),
    (Style::Rise, "Rise"),
    (Style::Fall, "Fall"),
    (Style::PushIn, "Push in"),
    (Style::PullOut, "Pull out"),
    (Style::Spin, "Spin"),
    (Style::Flash, "Flash"),
    (Style::Prism, "RGB split"),
    (Style::Ripple, "Ripple"),
];

#[derive(Serialize, Debug)]
pub struct Join<'a> {
    pub right: &'a str,
    pub frame: u64,
    pub max_frames: u64,
    pub frames: u64,
    pub strength: f64,
    pub style: Option<Style>,
    pub clearable: bool,
}

pub fn outgoing<'a>(p: &'a Project, c: &Clip) -> Option<Join<'a>> {
    let end = c.end()?;
    let mut candidates = p.clips.iter().filter(|r| {
        r.track == c.track && r.start == end && r.includes_video() && p.assets[&r.asset].kind != MediaKind::Audio
    });
    let right = candidates.next()?;
    if candidates.next().is_some() || !c.includes_video() || p.assets[&c.asset].kind == MediaKind::Audio {
        return None;
    }
    let edge = c
        .effects
        .iter()
        .filter_map(|f| f.edge)
        .find(|e| e.side == Side::Out);
    let other = right
        .effects
        .iter()
        .any(|f| f.edge.is_some_and(|e| e.side == Side::In));
    let max_frames = (2..=120)
        .rev()
        .find(|&i| {
            p.fps
                .frame_tick(i)
                .is_ok_and(|t| t <= c.duration.min(right.duration))
        })
        .unwrap_or(0);
    let rate = u128::from(p.fps.num);
    let den = u128::from(p.fps.den) * editor_core::TICKS_PER_SECOND as u128;
    Some(Join {
        right: &right.id,
        frame: (end as u128 * rate).div_ceil(den) as u64,
        max_frames,
        frames: edge.map_or(max_frames.min(5), |e| {
            ((e.ticks as u128 * rate + den / 2) / den) as u64
        }),
        strength: edge.map_or(0.55, |e| e.strength),
        style: edge.map(|e| e.style),
        clearable: edge.is_some() || other,
    })
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Split {
        frame: u64,
        new_id: String,
    },
    Duplicate {
        new_id: String,
    },
    Remove,
    Transition {
        style: Option<Style>,
        frames: u64,
        strength: f64,
    },
    Mask {
        new_id: Option<String>,
        matte: Matte,
    },
    ClearMask,
}

fn next_track(p: &Project, c: &Clip, gap: i32) -> Result<i32> {
    let above = p.clips.iter().map(|x| x.track).max().unwrap_or(c.track);
    let mut t = above
        .checked_add(1)
        .context("Track overflow")?
        .max(c.track.checked_add(gap).context("Track overflow")?);
    while p.track_locked(t) || !p.track_visible(t) {
        t = t.checked_add(1).context("Track overflow")?;
    }
    Ok(t)
}

pub fn plan(p: &Project, id: &str, action: Action) -> Result<Vec<Edit>> {
    let c = p
        .clips
        .iter()
        .find(|c| c.id == id)
        .context("Select a clip")?;
    ensure!(!p.track_locked(c.track), "Track is locked");
    let id = c.id.clone();
    let op = match action {
        Action::Split { frame, new_id } => {
            let tick = p.fps.frame_tick(frame)?;
            ensure!(
                tick > c.start && tick < c.end().context("Invalid clip")?,
                "Split inside the clip"
            );
            Edit::SplitClip { id, new_id, tick }
        }
        Action::Duplicate { new_id } => Edit::DuplicateClip {
            id,
            new_id,
            start: c.start,
            track: next_track(p, c, 1)?,
        },
        Action::Remove => Edit::RemoveClip { id },
        Action::ClearMask => Edit::SetRoto { id, roto: None },
        Action::Mask { new_id, matte } => {
            let dest = if let Some(ref new_id) = new_id {
                Some((next_track(p, c, 2)?, new_id.as_str()))
            } else {
                None
            };
            return Ok(mask_edits(c, dest, matte));
        }
        Action::Transition {
            style,
            frames,
            strength,
        } => {
            let join = outgoing(p, c).context("Choose a single adjacent picture shot")?;
            ensure!(
                style.is_none() || (2..=join.max_frames).contains(&frames),
                "Transition exceeds the shots"
            );
            Edit::CutTransition {
                left: id,
                right: join.right.to_owned(),
                style,
                ticks: if style.is_some() {
                    p.fps.frame_tick(frames)?
                } else {
                    0
                },
                strength,
            }
        }
    };
    Ok(vec![op])
}

pub fn mask_edits(c: &Clip, dest: Option<(i32, &str)>, matte: Matte) -> Vec<Edit> {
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
pub mod palette;

#[cfg(test)]
mod tests {
    use super::*;
    use editor_core::{roto, Asset, Rate, TrackSettings};

    fn timeline() -> Project {
        let mut p = Project::new(
            1280,
            720,
            Rate {
                num: 30000,
                den: 1001,
            },
            160160,
        );
        p.apply(&[
            Edit::AddAsset {
                id: "v".into(),
                asset: Asset {
                    path: "source.mp4".into(),
                    kind: MediaKind::Video,
                    duration: 160160,
                    has_audio: false,
                    generator: None,
                },
            },
            Edit::AddClip {
                clip: Clip::new("left".into(), "v".into(), 0, 0, 160160, 0),
            },
        ])
        .unwrap();
        let split = plan(
            &p,
            "left",
            serde_json::from_str(r#"{"action":"split","frame":10,"new_id":"right"}"#).unwrap(),
        )
        .unwrap();
        p.apply(&split).unwrap();
        p
    }

    #[test]
    fn ntsc_pairs_and_clears_use_one_timing_contract() {
        let mut p = timeline();
        let j = outgoing(&p, &p.clips[0]).unwrap();
        assert_eq!((j.right, j.frame, j.max_frames), ("right", 10, 10));
        for (style, _) in TRANSITIONS {
            let set = plan(
                &p,
                "left",
                Action::Transition {
                    style: Some(style),
                    frames: 4,
                    strength: 0.65,
                },
            )
            .unwrap();
            p.apply(&set).unwrap();
            let j = outgoing(&p, &p.clips[0]).unwrap();
            assert_eq!((j.style, j.frames), (Some(style), 4));
            let clear = plan(
                &p,
                "left",
                Action::Transition {
                    style: None,
                    frames: 0,
                    strength: 1.,
                },
            )
            .unwrap();
            p.apply(&clear).unwrap();
            assert!(!outgoing(&p, &p.clips[0]).unwrap().clearable);
        }
    }

    #[test]
    fn skip_reserved_tracks_and_keep_a_silent_foreground() {
        let mut p = timeline();
        p.tracks.insert(
            2,
            TrackSettings {
                locked: true,
                ..Default::default()
            },
        );
        p.tracks.insert(
            3,
            TrackSettings {
                visible: false,
                ..Default::default()
            },
        );
        let m = Matte {
            width: 1,
            height: 1,
            frames: vec![roto::Frame {
                start: 0,
                end: 8008,
                alpha: roto::encode(&[255]).unwrap(),
            }],
            invert: false,
            passthrough: false,
        };
        let ops = plan(
            &p,
            "left",
            Action::Mask {
                new_id: Some("subject".into()),
                matte: m,
            },
        )
        .unwrap();
        p.apply(&ops).unwrap();
        let copy = p.clips.iter().find(|c| c.id == "subject").unwrap();
        assert_eq!((copy.track, copy.gain), (4, 0.));
        assert!(copy.roto.is_some() && p.clips[0].roto.is_none());
        let clear = plan(&p, "subject", Action::ClearMask).unwrap();
        p.apply(&clear).unwrap();
        assert!(p.clips.iter().all(|c| c.roto.is_none()));
    }
}
