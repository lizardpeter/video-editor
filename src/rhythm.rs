//! Shared offline transient detection and reversible edit plans. One hop = 10 ms.
use crate::{
    animation::{Easing, Keyframe, LayerMode, LayerSettings},
    *,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const HOP: i64 = 2400;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueKind {
    Beat,
    Bass,
    Drop,
    Attack,
    Word,
    Cut,
    Manual,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub tick: i64,
    pub kind: CueKind,
    #[serde(default)]
    pub label: String,
}
pub fn validate(cues: &[Cue], duration: i64) -> Result<()> {
    ensure!(cues.len() <= 8192, "Too many markers");
    ensure!(
        cues.windows(2).all(|w| w[0].tick < w[1].tick),
        "Use one marker per tick in ascending order"
    );
    for m in cues {
        ensure!(
            (0..duration).contains(&m.tick)
                && m.label.len() <= 160
                && !m.label.chars().any(char::is_control),
            "Invalid marker at {}",
            m.tick
        );
    }
    Ok(())
}
#[derive(Debug, Serialize)]
pub struct Analysis {
    pub bpm: Option<f64>,
    pub confidence: f64,
    pub cues: Vec<Cue>,
    pub waveform: Vec<f32>,
    pub waveform_hop: i64,
    pub peak: f32,
    pub overload_samples: usize,
}
pub fn analyze(pcm: &[f32], channels: usize, rate: usize) -> Result<Analysis> {
    ensure!(
        (1..=2).contains(&channels)
            && matches!(rate, 8000 | 48000)
            && pcm.len() % channels == 0
            && pcm.len() <= rate * channels * 900,
        "Expected at most 15 minutes of aligned PCM"
    );
    let hop = rate / 100;
    let mut lo = [0.; 2];
    let mut hi = [0.; 2];
    let mut prev = [0f64; 3];
    let mut energy = vec![];
    let mut bass = vec![];
    let mut transient = vec![];
    let mut peaks = vec![];
    let mut peak = 0f32;
    let mut overload = 0;
    for chunk in pcm.chunks(channels * hop) {
        let mut e = [0.; 3];
        let mut top = 0f32;
        for (i, &x) in chunk.iter().enumerate() {
            ensure!(x.is_finite(), "Non-finite audio");
            if x.abs() > 1. {
                overload += 1
            }
            top = top.max(x.abs());
            let c = i % channels;
            let v = x as f64;
            lo[c] += (v - lo[c]) * (1. - (-900. / rate as f64).exp());
            hi[c] += (v - hi[c]) * (1. - (-10000. / rate as f64).exp());
            e[0] += lo[c] * lo[c];
            e[1] += (hi[c] - lo[c]).powi(2);
            e[2] += (v - hi[c]).powi(2);
        }
        peak = peak.max(top);
        peaks.push(top);
        let mut onset = 0.;
        for i in 0..3 {
            e[i] = (e[i] / (channels * hop) as f64).sqrt();
            onset += (e[i] - prev[i]).max(0.) * [1., 1., 1.4][i];
            prev[i] = prev[i] * 0.35 + e[i] * 0.65;
        }
        transient.push(onset);
        energy.push(e.iter().sum::<f64>());
        bass.push(e[0]);
    }
    let n = energy.len();
    let mut hits = Vec::new();
    for i in 0..n {
        let a = &transient[i.saturating_sub(20)..(i + 21).min(n)];
        if transient[i] < 0.003 || transient[i] < a.iter().sum::<f64>() / a.len() as f64 * 2.1 {
            continue;
        }
        let r = i.saturating_sub(7)..(i + 8).min(n);
        if r.clone()
            .any(|j| transient[j] > transient[i] || (j < i && transient[j] == transient[i]))
        {
            continue;
        }
        hits.push(i);
    }
    // Score intervals on the sparse onset envelope. Favor an observed period over its multiples.
    let mut best = (0., 0);
    let mut env = vec![0f64; n];
    for &i in &hits {
        for j in i.saturating_sub(2)..(i + 3).min(n) {
            env[j] = [1., 0.8, 0.4][i.abs_diff(j)];
        }
    }
    if hits.len() >= 4 {
        for lag in 30..=100 {
            let s = hits.iter().filter_map(|i| env.get(i + lag)).sum::<f64>() / hits.len() as f64;
            if s > best.0 {
                best = (s, lag)
            }
        }
    }
    let period = best.1;
    let bpm = (best.0 >= 0.28).then(|| 6000. / period as f64);
    let phase = if bpm.is_some() {
        (0..period)
            .max_by_key(|&j| (env.iter().skip(j).step_by(period).sum::<f64>() * 1000.) as usize)
            .unwrap()
    } else {
        0
    };
    let mut cues = Vec::new();
    let mut last_drop = None;
    for i in hits {
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len().max(1) as f64;
        let after = mean(&energy[i..n.min(i + 20)]);
        let before = mean(&energy[i.saturating_sub(50)..i]);
        let low = mean(&bass[i..n.min(i + 8)]);
        let on_grid = bpm.is_some() && ((i + period - phase + 3) % period <= 6);
        let kind = if i >= 50
            && after > 0.06
            && after > before * 2.6
            && low > 0.025
            && last_drop.is_none_or(|j| i - j > 100)
        {
            last_drop = Some(i);
            CueKind::Drop
        } else if low > 0.04 && low > after * 0.48 {
            CueKind::Bass
        } else if on_grid {
            CueKind::Beat
        } else {
            CueKind::Attack
        };
        cues.push(Cue {
            tick: i as i64 * HOP,
            kind,
            label: String::new(),
        });
    }
    let step = n.div_ceil(1600).max(1);
    Ok(Analysis {
        bpm,
        confidence: best.0,
        cues,
        waveform: peaks
            .chunks(step)
            .map(|w| w.iter().copied().fold(0., f32::max))
            .collect(),
        waveform_hop: HOP * step as i64,
        peak,
        overload_samples: overload,
    })
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    Punch,
    Flash,
    Shake,
    Spin,
}
pub fn accent(c: &Clip, cues: &[Cue], effect: Accent, strength: f64, layer: &str) -> Result<Edit> {
    ensure!(
        (0.01..=2.).contains(&strength),
        "Strength must be 0.01 to 2"
    );
    let mut times = BTreeMap::new();
    for m in cues {
        let t = m.tick - c.start;
        if t < 0 || t >= c.duration {
            continue;
        }
        times.entry((t - 9600).max(0)).or_insert(0.);
        times.insert(t, 1.);
        times.entry((t + 36000).min(c.duration)).or_insert(0.);
    }
    ensure!(
        times.len() >= 2 && times.len() <= 1024,
        "Select 1 to 340 hits inside this clip"
    );
    let track = |property, mode, amount: f64| MotionLayerTrack {
        property,
        mode,
        keys: times
            .iter()
            .map(|(&tick, &v)| Keyframe {
                tick,
                value: if mode == LayerMode::Multiply {
                    1. + strength * amount * v
                } else {
                    strength * amount * v
                },
                easing: if v > 0. {
                    Easing::PowerOut { exponent: 3. }
                } else {
                    Easing::EaseIn
                },
            })
            .collect(),
    };
    use LayerMode::*;
    use Property::*;
    let tracks = match effect {
        Accent::Punch => vec![track(ScaleX, Multiply, 0.09), track(ScaleY, Multiply, 0.09)],
        Accent::Flash => vec![track(Exposure, Add, 1.4)],
        Accent::Shake => vec![
            track(X, Add, 18.),
            track(Y, Add, -12.),
            track(Rotation, Add, 1.3),
            track(ScaleX, Multiply, 0.06),
            track(ScaleY, Multiply, 0.06),
        ],
        Accent::Spin => vec![
            track(Rotation, Add, 7.),
            track(ScaleX, Multiply, 0.2),
            track(ScaleY, Multiply, 0.2),
        ],
    };
    Ok(Edit::AddMotionLayer {
        id: c.id.clone(),
        layer_id: layer.into(),
        settings: LayerSettings {
            name: format!("Rhythm {effect:?}"),
            ..Default::default()
        },
        tracks,
    })
}
/// The new track takes in-points from the selected shots. No holds, repeats or source stretching.
pub fn montage(
    p: &Project,
    ids: &[String],
    ticks: &[i64],
    track: i32,
    prefix: &str,
) -> Result<Vec<Edit>> {
    ensure!(
        !ids.is_empty()
            && ids.len() <= 1024
            && ticks.len() == ids.len() + 1
            && ticks.windows(2).all(|w| w[0] < w[1])
            && ticks[0] >= 0
            && ticks[ids.len()] <= p.duration,
        "Provide one more boundary than shots, in timeline order"
    );
    ensure!(
        !p.clips
            .iter()
            .any(|c| c.track == track && c.start < ticks[ids.len()] && c.end().unwrap() > ticks[0]),
        "Destination occupied"
    );
    let mut ops = vec![];
    for (i, id) in ids.iter().enumerate() {
        let src = p
            .clips
            .iter()
            .find(|c| c.id == *id)
            .context("Unknown shot")?;
        let asset = &p.assets[&src.asset];
        let len = ticks[i + 1] - ticks[i];
        ensure!(
            asset.kind != MediaKind::Audio
                && (asset.kind == MediaKind::Image || len <= src.duration),
            "Shot {id} lacks frames for interval {i}"
        );
        let mut clip = src.clone();
        clip.id = format!("{prefix}-{i}");
        clip.start = ticks[i];
        clip.duration = len;
        clip.track = track;
        clip.gain = 0.;
        clip.fade_window = None;
        clip.fade_in = 0;
        clip.fade_out = 0;
        ops.push(Edit::AddClip { clip });
    }
    let mut check = p.clone();
    check.apply(&ops)?;
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn off_phase_pulses() {
        let mut x = vec![0.; 8000 * 5];
        for i in (800..x.len()).step_by(4000) {
            x[i..i + 50].fill(0.8);
        }
        let r = analyze(&x, 1, 8000).unwrap();
        assert_eq!(r.bpm, Some(120.));
        assert_eq!(r.cues.len(), 10);
        assert_eq!(r.cues[0].tick, 24000);
        assert!(r.confidence > 0.8);
    }
    #[test]
    fn silence_and_invalid_input() {
        assert!(analyze(&vec![0.; 8000], 1, 8000).unwrap().cues.is_empty());
        assert!(analyze(&[f32::NAN], 1, 8000).is_err());
        assert!(analyze(&[0.], 2, 48000).is_err());
    }
    #[test]
    fn invalid_markers_are_atomic() {
        let mut p = Project::new(100, 100, Rate { num: 30, den: 1 }, 240000);
        let c = Cue {
            tick: 1000,
            kind: CueKind::Manual,
            label: "cue".into(),
        };
        assert!(p
            .apply(&[Edit::SetMarkers {
                markers: vec![c.clone(), c.clone()]
            }])
            .is_err());
        assert!(p.markers.is_empty());
        p.apply(&[Edit::SetMarkers { markers: vec![c] }]).unwrap();
        let copy: Project = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(copy.markers, p.markers);
    }
}
