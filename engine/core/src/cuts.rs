//! Two-sided cut accents built from ordinary source effects. No retiming,
//! extra media handles, overlapping clips, duplicated frames or audio edits.
use crate::{
    animation::{Curve, Easing, Keyframe},
    effects::{Effect, Kind},
    Clip, MediaKind, Project,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    WhipLeft,
    WhipRight,
    Rise,
    Fall,
    PushIn,
    PullOut,
    Spin,
    Flash,
    Prism,
    Ripple,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    In,
    Out,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub side: Side,
    pub style: Style,
    pub ticks: i64,
    pub strength: f64,
}
impl Edge {
    pub fn kind(self) -> Kind {
        let entering = self.side == Side::In;
        match self.style {
            Style::WhipLeft => {
                if entering {
                    Kind::SlideRight
                } else {
                    Kind::SlideLeft
                }
            }
            Style::WhipRight => {
                if entering {
                    Kind::SlideLeft
                } else {
                    Kind::SlideRight
                }
            }
            Style::Rise => {
                if entering {
                    Kind::SlideDown
                } else {
                    Kind::SlideUp
                }
            }
            Style::Fall => {
                if entering {
                    Kind::SlideUp
                } else {
                    Kind::SlideDown
                }
            }
            Style::PushIn => {
                if entering {
                    Kind::ZoomOut
                } else {
                    Kind::ZoomIn
                }
            }
            Style::PullOut => {
                if entering {
                    Kind::ZoomIn
                } else {
                    Kind::ZoomOut
                }
            }
            Style::Spin => {
                if entering {
                    Kind::TurnLeft
                } else {
                    Kind::TurnRight
                }
            }
            Style::Flash => Kind::Flash,
            Style::Prism => Kind::Prism,
            Style::Ripple => Kind::Ripple,
        }
    }
    pub fn valid(self) -> bool {
        self.ticks > 0 && (0.01..=1.).contains(&self.strength)
    }
    fn effect(self, duration: i64) -> Effect {
        let mut amount = Curve::constant(0.);
        let (from, a, b, easing) = match self.side {
            Side::Out => (
                duration - self.ticks,
                0.,
                self.strength,
                Easing::PowerIn { exponent: 2.4 },
            ),
            Side::In => (0, self.strength, 0., Easing::PowerOut { exponent: 2.4 }),
        };
        amount.set_key(Keyframe {
            tick: from,
            value: a,
            easing,
        });
        amount.set_key(Keyframe {
            tick: from + self.ticks,
            value: b,
            easing: Easing::Linear,
        });
        Effect {
            kind: self.kind(),
            amount,
            phase: 0,
            edge: Some(self),
        }
    }
}

fn visual<'a>(p: &'a Project, id: &str) -> Result<&'a Clip> {
    let c = p
        .clips
        .iter()
        .find(|c| c.id == id)
        .context("Missing shot")?;
    ensure!(!p.track_locked(c.track), "Track is locked");
    ensure!(
        c.includes_video() && p.assets
            .get(&c.asset)
            .is_some_and(|a| a.kind != MediaKind::Audio),
        "Choose a visual clip"
    );
    Ok(c)
}

/// Attach one end of a pair to each clip, replacing only a previous accent at this cut.
pub(crate) fn transition(
    p: &mut Project,
    left: &str,
    right: &str,
    style: Option<Style>,
    ticks: i64,
    strength: f64,
) -> Result<()> {
    let a = visual(p, left)?;
    let b = visual(p, right)?;
    ensure!(
        left != right && a.track == b.track && a.end() == Some(b.start),
        "Choose adjacent shots on the same track"
    );
    if style.is_some() {
        ensure!(
            ticks >= p.fps.frame_tick(2)? && ticks > 0 && ticks <= a.duration.min(b.duration),
            "Choose at least two frames per side within both shots"
        );
        ensure!(
            (0.01..=1.).contains(&strength),
            "Cut strength must be 0.01 to 1"
        );
    }
    for (id, side) in [(left, Side::Out), (right, Side::In)] {
        let c = p
            .clips
            .iter_mut()
            .find(|c| c.id == id)
            .context("Missing shot")?;
        c.effects
            .retain(|fx| fx.edge.is_none_or(|e| e.side != side));
        if let Some(style) = style {
            ensure!(
                c.effects
                    .iter()
                    .filter_map(|fx| fx.edge)
                    .all(|e| e.ticks <= c.duration - ticks),
                "Shorten the transition to avoid overlap with another cut"
            );
            c.effects.push(
                Edge {
                    side,
                    style,
                    ticks,
                    strength,
                }
                .effect(c.duration),
            );
        }
    }
    Ok(())
}

/// A picture swap is clip-local even when the timeline reuses one source many times.
pub(crate) fn replace(p: &mut Project, id: &str, asset: &str, source_in: i64) -> Result<()> {
    let c = visual(p, id)?;
    ensure!(
        !p.caption_links.values().any(|l| l.clip_id == id),
        "Keep linked narration separate"
    );
    ensure!(
        !c.includes_audio() || c.gain == 0. || !p.assets[&c.asset].has_audio,
        "Separate or mute the original sound before replacing picture"
    );
    let new = p.assets.get(asset).context("Missing replacement source")?;
    ensure!(
        new.kind != MediaKind::Audio && source_in >= 0,
        "Expected a visual source and nonnegative in point"
    );
    let (offset, length) = c
        .ramp
        .as_ref()
        .map_or((0, c.duration), |r| (r.offset, r.length));
    ensure!(
        c.ramp.is_none() || new.kind == MediaKind::Video,
        "Remove the speed ramp before using a still"
    );
    ensure!(
        new.kind == MediaKind::Image
            || (source_in >= offset
                && (source_in - offset)
                    .checked_add(length)
                    .is_some_and(|end| end <= new.duration)),
        "Insufficient source media for shot and speed ramp"
    );
    let c = p
        .clips
        .iter_mut()
        .find(|c| c.id == id)
        .context("Missing shot")?;
    if c.asset != asset { c.roto = None; }
    if new.kind==MediaKind::Image { c.streams=crate::Streams::All; }
    c.asset = asset.into();
    c.source_in = source_in;
    if new.has_audio {
        c.gain = 0.;
    }
    Ok(())
}
