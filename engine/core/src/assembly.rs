//! Track-local source edits. Executed inside Project's atomic edit transaction.
use crate::{Clip, MediaKind, Project};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    Insert,
    Overwrite,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trim {
    #[default]
    Slip,
    Roll,
    Slide,
}

fn end(c: &Clip) -> Result<i64> {
    c.end().context("Clip end overflow")
}
fn add(t: i64, d: i64) -> Result<i64> {
    t.checked_add(d).context("Edit time overflow")
}

impl Project {
    // A/B layers are fine on separate tracks. Never guess which stack a cut belongs to.
    fn lane(&self, track: i32) -> Result<Vec<usize>> {
        ensure!(!self.track_locked(track), "Track is locked");
        let mut lane: Vec<_> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.track == track)
            .map(|(i, _)| i)
            .collect();
        lane.sort_unstable_by_key(|&i| self.clips[i].start);
        for pair in lane.windows(2) {
            ensure!(
                end(&self.clips[pair[0]])? <= self.clips[pair[1]].start,
                "Resolve overlapping clips on this track first"
            );
        }
        Ok(lane)
    }

    pub(crate) fn place_shot(&mut self, clip: &Clip, mode: Placement) -> Result<()> {
        ensure!(
            clip.start >= 0 && clip.duration > 0,
            "Invalid source interval"
        );
        let stop = end(clip)?;
        let lane = self.lane(clip.track)?;
        let mut duration = self.duration.max(stop);
        let mut removed = std::collections::BTreeSet::new();
        // Iterate backwards so a split never invalidates the remaining indices.
        for &i in lane.iter().rev() {
            let c = &self.clips[i];
            let old_end = end(c)?;
            if old_end <= clip.start {
                continue;
            }
            let insert = mode == Placement::Insert;
            if insert && c.start >= clip.start {
                duration = duration.max(add(old_end, clip.duration)?);
                self.clips[i].start = add(c.start, clip.duration)?;
                continue;
            }
            if !insert && c.start >= stop {
                continue;
            }
            if c.start < clip.start && (insert || old_end > stop) {
                let id = c.id.clone();
                let right = (1..)
                    .map(|n| format!("tail-{n}"))
                    .find(|key| {
                        key != &clip.id
                            && !self.clips.iter().any(|v| &v.id == key)
                            && !self.caption_links.contains_key(key)
                            && !self.captions.iter().any(|v| &v.id == key)
                    })
                    .unwrap();
                self.split_clip(&id, &right, clip.start)?;
                self.copy_caption_links(&id, &right)?;
                let tail = &mut self.clips[i + 1];
                if insert {
                    tail.start = stop;
                    duration = duration.max(end(tail)?);
                } else {
                    *tail = crate::timeline::trim_window(tail, stop, old_end)?;
                }
            } else if c.start < clip.start {
                self.clips[i] = crate::timeline::trim_window(c, c.start, clip.start)?;
            } else if old_end > stop {
                self.clips[i] = crate::timeline::trim_window(c, stop, old_end)?;
            } else {
                removed.insert(c.id.clone());
            }
        }
        if !removed.is_empty() {
            self.clips.retain(|c| !removed.contains(&c.id));
            let links = &mut self.caption_links;
            self.captions.retain(|c| {
                !links
                    .get(&c.id)
                    .is_some_and(|l| removed.contains(&l.clip_id))
            });
            links.retain(|_, l| !removed.contains(&l.clip_id));
        }
        self.duration = duration;
        self.clips.push(clip.clone());
        Ok(())
    }

    pub(crate) fn precision_trim(&mut self, id: &str, kind: Trim, delta: i64) -> Result<()> {
        ensure!(delta != 0, "Trim must move at least one tick");
        let idx = self
            .clips
            .iter()
            .position(|c| c.id == id)
            .context("Select a clip")?;
        let c = &self.clips[idx];
        let lane = self.lane(c.track)?;
        let at = lane
            .iter()
            .position(|&i| i == idx)
            .context("Missing track")?;
        let start = c.start;
        let stop = end(c)?;
        if kind == Trim::Slip {
            ensure!(
                self.assets.get(&c.asset).context("Unknown asset")?.kind != MediaKind::Image,
                "Select video or audio to slip"
            );
            let offset = add(c.source_in, delta)?;
            ensure!(
                offset >= 0 && add(offset, c.duration)? <= self.assets[&c.asset].duration,
                "Not enough source media for slip"
            );
            self.clips[idx].source_in = offset;
            return Ok(());
        }
        let right = *lane
            .get(at + 1)
            .context("No following clip on this track")?;
        ensure!(
            self.clips[right].start == stop,
            "Following clip must touch the cut"
        );
        let new_stop = add(stop, delta)?;
        let next =
            crate::timeline::resize_window(&self.clips[right], new_stop, end(&self.clips[right])?)?;
        if kind == Trim::Roll {
            self.clips[idx] = crate::timeline::resize_window(c, start, new_stop)?;
        } else {
            ensure!(at > 0, "Slide needs a preceding clip");
            let left = lane[at - 1];
            let prev = &self.clips[left];
            ensure!(end(prev)? == start, "Preceding clip must touch the cut");
            let new_start = add(start, delta)?;
            self.clips[left] = crate::timeline::resize_window(prev, prev.start, new_start)?;
            self.clips[idx].start = new_start;
        }
        self.clips[right] = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Asset, Caption, Edit, Rate, Word};
    fn example() -> Project {
        let mut p = Project::new(320, 180, Rate::STANDARD, 120000);
        p.assets.insert(
            "v".into(),
            Asset {
                path: "v.mov".into(),
                kind: MediaKind::Video,
                duration: 180000,
                has_audio: true,
                generator: None,
            },
        );
        for (id, start, track) in [
            ("a", 0, 2),
            ("b", 40000, 2),
            ("c", 80000, 2),
            ("music", 0, 1),
        ] {
            p.clips
                .push(Clip::new(id.into(), "v".into(), start, 20000, 40000, track));
        }
        p.apply(&[Edit::AddLinkedCaption {
            clip_id: "b".into(),
            caption: Caption {
                id: "speech".into(),
                font_id: None,
                style: Default::default(),
                words: vec![Word {
                    text: "Hi".into(),
                    start: 25000,
                    end: 55000,
                }],
            },
        }])
        .unwrap();
        p
    }
    fn place(start: i64, duration: i64, mode: Placement) -> Edit {
        Edit::PlaceShot {
            clip: Clip::new("new".into(), "v".into(), start, 1000, duration, 2),
            mode,
        }
    }
    fn trace(p: &Project, t: i64) -> Option<(&str, i64)> {
        p.clips
            .iter()
            .find(|c| c.track == 2 && c.start <= t && t < c.end().unwrap())
            .map(|c| (c.asset.as_str(), t - c.start + c.source_in))
    }
    #[test]
    fn insert_and_overwrite_preserve_every_outside_sample() {
        for mode in [Placement::Insert, Placement::Overwrite] {
            for start in [0, 20000, 40000, 51000, 79000, 80000, 118000, 120000, 124000] {
                for duration in [4000, 40000, 64000, 120000] {
                    let mut p = example();
                    let before = p
                        .apply_with_history(&[place(start, duration, mode)])
                        .unwrap();
                    let stop = start + duration;
                    assert_eq!(
                        p.duration,
                        if mode == Placement::Insert {
                            120000.max(start) + duration
                        } else {
                            120000.max(stop)
                        }
                    );
                    for t in (0..p.duration).step_by(1000) {
                        let expect = if t < start {
                            trace(&before, t)
                        } else if t < stop {
                            Some(("v", 1000 + t - start))
                        } else {
                            trace(
                                &before,
                                t - if mode == Placement::Insert {
                                    duration
                                } else {
                                    0
                                },
                            )
                        };
                        assert_eq!(trace(&p, t), expect, "{mode:?} {start} {duration} {t}");
                    }
                    assert_eq!(p.clips.iter().find(|c| c.id == "music").unwrap().start, 0);
                    p.lane(2).unwrap();
                }
            }
        }
    }
    #[test]
    fn linked_words_split_and_rejoin_their_source() {
        let mut p = example();
        p.apply(&[place(60000, 8000, Placement::Insert)]).unwrap();
        let mut words: Vec<_> = p
            .captions
            .iter()
            .map(|c| (c.words[0].start, c.words[0].end))
            .collect();
        words.sort();
        assert_eq!(words, [(45000, 60000), (68000, 83000)]);
        let mut p = example();
        p.apply(&[place(40000, 40000, Placement::Overwrite)])
            .unwrap();
        assert!(p.captions.is_empty() && p.caption_links.is_empty());
    }
    fn trim(kind: Trim, delta: i64) -> Edit {
        Edit::PrecisionTrim {
            id: "b".into(),
            kind,
            delta,
        }
    }
    #[test]
    fn trim_invariants_and_reversibility() {
        for kind in [Trim::Slip, Trim::Slide, Trim::Roll] {
            for delta in [-4000, 4000] {
                let mut p = example();
                let snapshot = serde_json::to_string(&p).unwrap();
                p.apply(&[trim(kind, delta)]).unwrap();
                let [a, b, c, _] = p.clips.as_slice() else {
                    panic!()
                };
                assert_eq!(a.end(), Some(b.start));
                assert_eq!(b.end(), Some(c.start));
                assert_eq!(c.end(), Some(120000));
                assert_eq!(p.duration, 120000);
                match kind {
                    Trim::Slip => {
                        assert_eq!(
                            (b.start, b.duration, b.source_in),
                            (40000, 40000, 20000 + delta)
                        );
                        assert_eq!(p.captions[0].words[0].start, 45000 - delta);
                    }
                    Trim::Slide => assert_eq!(
                        (b.start, b.duration, b.source_in),
                        (40000 + delta, 40000, 20000)
                    ),
                    Trim::Roll => assert_eq!(
                        (b.start, b.duration, c.source_in),
                        (40000, 40000 + delta, 20000 + delta)
                    ),
                }
                p.apply(&[trim(kind, -delta)]).unwrap();
                assert_eq!(serde_json::to_string(&p).unwrap(), snapshot);
            }
        }
    }
    #[test]
    fn failed_edits_are_atomic() {
        let mut p = example();
        for op in [
            trim(Trim::Roll, 40000),
            trim(Trim::Slide, -24000),
            trim(Trim::Slip, -24000),
            place(i64::MAX, 1, Placement::Insert),
        ] {
            let before = serde_json::to_string(&p).unwrap();
            assert!(p.apply(&[op]).is_err());
            assert_eq!(serde_json::to_string(&p).unwrap(), before);
        }
        p.tracks.entry(2).or_default().locked = true;
        assert!(p.apply(&[place(0, 8000, Placement::Overwrite)]).is_err());
        assert!(p.apply(&[trim(Trim::Slip, 4000)]).is_err());
        p.tracks.clear();
        p.clips[1].start = 39000;
        assert!(p.apply(&[place(0, 8000, Placement::Insert)]).is_err());
        p.clips[1].duration = 38000;
        p.clips[1].start = 41000;
        assert!(p.apply(&[trim(Trim::Slide, 4000)]).is_err());
    }
}
