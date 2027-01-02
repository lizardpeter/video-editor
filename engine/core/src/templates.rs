//! Expand reusable shot and text bindings into ordinary, editable timeline operations.
use crate::{
    animation::{Curve, CurveLayer, Easing, Keyframe, LayerMode, LayerSettings},
    effects::{Effect, Kind},
    fonts,
    generator::Generator,
    title::{Title, TitleRaster},
    Asset, Clip, Edit, MediaKind, Project, TICKS_PER_SECOND,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "template", rename_all = "snake_case")]
pub enum Recipe {
    SubjectSwitch(SubjectSwitch),
}

impl Recipe {
    pub fn plan(&self, p: &Project) -> Result<Plan> {
        match self {
            Self::SubjectSwitch(s) => s.plan(p),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubjectSwitch {
    pub outgoing: String,
    pub incoming: String,
    pub headline: String,
    pub accent: String,
    pub overlap_ticks: i64,
    /// Absolute program tick of peak background distortion.
    #[serde(default)]
    pub peak_tick: Option<i64>,
}

pub struct Plan {
    pub start: i64,
    pub peak: i64,
    pub end: i64,
    pub edits: Vec<Edit>,
}

fn keys(points: &[(i64, f64)]) -> Vec<Keyframe> {
    points
        .iter()
        .map(|&(tick, value)| Keyframe {
            tick,
            value,
            easing: Easing::Smootherstep,
        })
        .collect()
}

// Multiply after the source's animation, leaving the original curves editable.
fn dissolve(clip: &mut Clip, from: i64, until: i64, prefix: &str) -> Result<()> {
    let id = format!("{prefix}-fade");
    ensure!(
        !clip.motion_layers().iter().any(|l| l.id == id),
        "Fade layer already exists"
    );
    clip.opacity.layers.push(CurveLayer {
        id,
        priority: clip
            .motion_layers()
            .iter()
            .map(|l| l.priority)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .context("Reorder motion layers first")?,
        settings: LayerSettings {
            name: "Subject switch fade".into(),
            hold_after: true,
            ..Default::default()
        },
        mode: LayerMode::Multiply,
        keys: keys(&[(from, 1.), (until, 0.)]),
    });
    Ok(())
}

fn line(p: &Project, text: &str, accent: bool) -> Result<Generator> {
    let text = text.trim();
    ensure!(
        !text.is_empty() && text.chars().count() <= 80 && !text.chars().any(char::is_control),
        "Each title slot needs one line of up to 80 characters"
    );
    let width = p.width.min(4096);
    let height = (p.height * width / p.width / 6).min(4096);
    ensure!(
        height >= 24 && width >= 64,
        "Canvas too small for stacked type"
    );
    let bytes = fonts::BUNDLED_FONTS
        .first()
        .context("No bundled typeface")?
        .1;
    let mut title = Title {
        text: text.into(),
        font_id: fonts::info(bytes)?.id,
        font_px: (height as f64 * 0.68).min(512.).floor(),
        padding: (height / 16).clamp(2, 32),
        outline_px: (height / 64).clamp(1, 6),
        fill: if accent {
            [255, 209, 23, 255]
        } else {
            [255; 4]
        },
        ..Default::default()
    };
    // Shape with the renderer itself. A character count cannot predict the ink bounds.
    loop {
        match TitleRaster::new(&title, width, height, bytes) {
            Ok(_) => break,
            Err(e) if title.font_px <= 10. => {
                return Err(e).context("Shorten the line or use supported glyphs")
            }
            Err(_) => title.font_px = (title.font_px * 0.85).floor().max(10.),
        }
    }
    Ok(Generator {
        width,
        height,
        title: Some(title),
        ..Default::default()
    })
}

impl SubjectSwitch {
    pub fn plan(&self, p: &Project) -> Result<Plan> {
        p.validate()?;
        let lookup = |id: &str| -> Result<&Clip> {
            let c = p
                .clips
                .iter()
                .find(|c| c.id == id)
                .with_context(|| format!("Choose a timeline clip for slot '{id}'"))?;
            ensure!(
                p.assets[&c.asset].kind == MediaKind::Video,
                "Choose two video clips"
            );
            Ok(c)
        };
        ensure!(
            self.outgoing != self.incoming,
            "Choose two different video clips"
        );
        let a = lookup(&self.outgoing)?;
        let b = lookup(&self.incoming)?;
        let matte = a.roto.as_ref().context("Mask the outgoing subject first")?;
        ensure!(!matte.invert, "Use a foreground mask on the outgoing shot");
        let mut covered = a.visual_tick(0);
        for f in &matte.frames {
            if f.start > covered {
                break;
            }
            covered = covered.max(f.end);
        }
        ensure!(
            covered > a.visual_tick(a.duration - 1),
            "Mask the entire outgoing trim without gaps"
        );
        ensure!(
            a.effects.len() < 8,
            "Leave one effect slot for the background ripple"
        );
        let overlap = self.overlap_ticks;
        let frame = p.fps.frame_tick(1)?.max(1);
        ensure!(overlap >= frame*4 && overlap <= b.duration && overlap <= a.duration-frame*4,
            "Allow four frames for type, then at least four frames of overlap covered by both shots");
        let lead = a.duration - overlap;
        let half = overlap / 2;
        let start = match self.peak_tick {
            Some(t) => t
                .checked_sub(lead + half)
                .filter(|&v| v >= 0)
                .context("Choose a later beat or trim the outgoing shot")?,
            None => p
                .clips
                .iter()
                .filter(|c| c.includes_video() && p.assets[&c.asset].kind != MediaKind::Audio)
                .filter_map(Clip::end)
                .max()
                .unwrap_or(0),
        };
        let incoming = start.checked_add(lead).context("Timeline overflow")?;
        let end = incoming
            .checked_add(b.duration)
            .context("Timeline overflow")?;
        let peak = incoming + half;
        let top = p
            .clips
            .iter()
            .map(|c| c.track)
            .chain(p.tracks.keys().copied())
            .chain(p.track_audio.keys().copied())
            .max()
            .unwrap_or(0)
            .max(0);
        top.checked_add(5).context("No room for five tracks")?;
        let prefix = (1u64..)
            .map(|n| format!("switch-{n}-"))
            .find(|s| {
                !p.clips.iter().any(|c| c.id.starts_with(s))
                    && !p.assets.keys().any(|k| k.starts_with(s))
            })
            .context("No free template identifier")?;
        let mut edits = Vec::new();
        if end > p.duration {
            edits.push(Edit::SetDuration { duration: end });
        }
        let copy = |source: &Clip, suffix: &str, offset: i32, at: i64| {
            let mut clip = source.clone();
            clip.id = format!("{prefix}{suffix}");
            clip.start = at;
            clip.track = top + offset;
            clip.gain = 0.;
            clip
        };
        edits.push(Edit::AddClip {
            clip: copy(b, "incoming", 1, incoming),
        });
        let mut plate = copy(a, "plate", 2, start);
        plate.roto = None;
        plate.effects.push(Effect {
            kind: Kind::Ripple,
            phase: 0,
            edge: None,
            amount: Curve {
                keys: keys(&[(lead, 0.), (lead + half, 0.85), (a.duration, 0.)]),
                ..Curve::constant(0.)
            },
        });
        dissolve(&mut plate, lead, lead + (overlap - half / 2), &prefix)?;
        edits.push(Edit::AddClip { clip: plate });
        let rise = (lead / 3).min(TICKS_PER_SECOND / 4);
        for (suffix, text, offset, accent) in [
            ("headline", &self.headline, 3, false),
            ("accent", &self.accent, 4, true),
        ] {
            let id = format!("{prefix}{suffix}");
            let generator = line(p, text, accent).with_context(|| format!("Check {suffix}"))?;
            let y = p.height as f64 * if accent { -0.13 } else { -0.29 };
            let delay = if accent { rise / 2 } else { 0 };
            let mut clip = Clip::new(id.clone(), id.clone(), start, 0, lead + half, top + offset);
            clip.y.keys = keys(&[(delay, y + p.height as f64 * 0.035), (delay + rise, y)]);
            clip.opacity.keys = keys(&[
                (delay, 0.),
                (delay + rise, 1.),
                (lead, 1.),
                (lead + half, 0.),
            ]);
            edits.push(Edit::AddAsset {
                id: id.clone(),
                asset: Asset::generated(id, clip.duration, generator),
            });
            edits.push(Edit::AddClip { clip });
        }
        let mut subject = copy(a, "subject", 5, start);
        dissolve(&mut subject, lead + half, a.duration, &prefix)?;
        edits.push(Edit::AddClip { clip: subject });
        Ok(Plan {
            start,
            peak,
            end,
            edits,
        })
    }
}
