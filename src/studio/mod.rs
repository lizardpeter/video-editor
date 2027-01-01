use anyhow::{ensure, Context, Result};
use clap::Subcommand;
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use video_editor::{
    compositor::Acceleration,
    project_root,
    rhythm::{self, Analysis, Cue, CueKind},
    Edit, MediaKind, Project,
};
mod draft;
mod joins;
mod track;
mod rotoscope;
mod ramp;
mod library;
mod review;
mod study;
#[derive(Subcommand)]
pub enum Tool {
    /// Bake a motion-interpolated ramp into a new shot and propose a picture swap.
    SmoothRamp(ramp::Request),
    /// Track a detail in a full draft and propose an editable overlay or follow layer.
    TrackSubject(track::Request),
    /// Track an object on CPU and propose a source mask or foreground layer.
    Rotoscope(rotoscope::Request),
    /// Suggest paired transitions from motion and audio in a full-length, same-rate draft.
    SuggestCuts {
        project: PathBuf,
        draft: PathBuf,
        edits: PathBuf,
        #[arg(long)]
        track: i32,
        #[arg(long, default_value_t = 5)]
        frames: u64,
        #[arg(long, default_value_t = 90)]
        tolerance_ms: u32,
        #[arg(long, default_value_t = 700)]
        spacing_ms: u32,
        #[arg(long, default_value_t = 0.55)]
        strength: f64,
    },
    /// Split a reference into editable picture shots over one continuous soundtrack.
    Reconstruct {
        file: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 32.)]
        threshold: f64,
    },
    /// Reveal bottom, top and middle panels, then fill the frame with the middle shot.
    Panels {
        project: PathBuf,
        edits: PathBuf,
        #[arg(long, value_delimiter = ',', required = true)]
        shots: Vec<String>,
        #[arg(long, value_delimiter = ',', required = true)]
        ticks: Vec<i64>,
        #[arg(long)]
        track: i32,
    },
    /// Check a full-length encode against its project and flag suspect joins and captions.
    Review { project: PathBuf, file: PathBuf },
    /// Save a versioned file snapshot with tags and review notes.
    LibraryAdd {
        root: PathBuf,
        file: PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        kind: String,
        #[arg(long, value_delimiter = ',')]
        tags: Vec<String>,
        #[arg(long, default_value = "")]
        notes: String,
    },
    /// Find local snapshots by name, hash, tags or review notes. Restore a unique match.
    LibraryFind {
        root: PathBuf,
        #[arg(default_value = "")]
        query: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        restore: Option<PathBuf>,
    },
    /// Inspect a reference or delivered video for visual changes, sync, cadence and audio.
    Study {
        file: PathBuf,
        #[arg(long, default_value_t = 3)]
        holds: usize,
        #[arg(long, default_value_t = 32.)]
        threshold: f64,
        #[arg(long)]
        edits: Option<PathBuf>,
    },
    /// Compare a replacement master and propose a verified timing correction.
    MatchSound {
        project: PathBuf,
        asset: String,
        master: PathBuf,
        #[arg(long, default_value_t = 3000)]
        search_ms: usize,
        #[arg(long)]
        edits: Option<PathBuf>,
    },
    /// Make a cached draft MP4, or a PNG with --frame. Originals stay untouched.
    Draft {
        project: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 360)]
        edge: u32,
        #[arg(long)]
        frame: Option<u64>,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "cpu")]
        acceleration: Acceleration,
    },
    /// Measure the project mix or import word starts. Optionally write a checkable edit batch.
    Rhythm {
        project: PathBuf,
        #[arg(long)]
        edits: Option<PathBuf>,
        #[arg(long, default_value = "all")]
        kind: String,
        #[arg(long, default_value_t = 1)]
        every: usize,
        #[arg(long)]
        replace: bool,
    },
    /// Assemble muted picture copies on a new track between timeline markers.
    Montage {
        project: PathBuf,
        edits: PathBuf,
        #[arg(long, value_delimiter = ',', required = true)]
        shots: Vec<String>,
        #[arg(long)]
        track: i32,
        #[arg(long, default_value = "sync")]
        prefix: String,
    },
}
pub fn write_new(path: &Path, val: &impl serde::Serialize) -> Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(project_root(path))?;
    serde_json::to_writer_pretty(&mut f, val)?;
    f.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn mix(p: &Project, path: &Path) -> Result<Analysis> {
    ensure!(p.duration <= 900 * 240000, "Analyze at most 15 minutes");
    let mut session = video_editor::native_audio::Session::new(p, path)?;
    let mut pcm = Vec::new();
    let frames = ((p.duration + 4) / 5) as usize;
    for i in (0..frames).step_by(video_editor::audio::BLOCK) {
        pcm.extend(
            session
                .block_unclamped(i as u64, (frames - i).min(video_editor::audio::BLOCK))?
                .into_iter()
                .map(|x| x as f32),
        );
    }
    rhythm::analyze(&pcm, 2, 48000)
}
pub fn run(tool: Tool) -> Result<Value> {
    match tool {
        Tool::TrackSubject(req) => track::run(req),
        Tool::Rotoscope(req) => rotoscope::run(req),
        Tool::SmoothRamp(req) => ramp::run(req),
        Tool::SuggestCuts {
            project,
            draft,
            edits,
            track,
            frames,
            tolerance_ms,
            spacing_ms,
            strength,
        } => joins::suggest(
            &project,
            &draft,
            &edits,
            joins::Options {
                track,
                frames,
                tolerance_ms,
                spacing_ms,
                strength,
            },
        ),
        Tool::Review { project, file } => review::review(&project, &file),
        Tool::Reconstruct {
            file,
            output,
            threshold,
        } => study::reconstruct(&file, &output, threshold),
        Tool::Panels {
            project,
            edits,
            shots,
            ticks,
            track,
        } => review::panels(&project, &shots, &ticks, track, &edits),
        Tool::LibraryAdd {
            root,
            file,
            name,
            kind,
            tags,
            notes,
        } => library::save(&root, &file, name, kind, tags, notes),
        Tool::LibraryFind {
            root,
            query,
            kind,
            restore,
        } => library::search(&root, &query, kind, restore),
        Tool::Study {
            file,
            holds,
            threshold,
            edits,
        } => study::inspect(&file, holds, threshold, edits),
        Tool::MatchSound {
            project,
            asset,
            master,
            search_ms,
            edits,
        } => study::replace(&project, &asset, &master, search_ms, edits),
        Tool::Draft {
            project,
            output,
            edge,
            frame,
            cache,
            acceleration,
        } => draft::run(&project, &output, edge, frame, cache, acceleration),
        Tool::Rhythm {
            project,
            edits,
            kind,
            every,
            replace,
        } => {
            let mut p = Project::load(&project)?;
            ensure!(
                every >= 1 && matches!(kind.as_str(), "all" | "bass" | "drops" | "words" | "beats"),
                "Use all, bass, drops, words or beats and a positive stride"
            );
            let a = mix(&p, &project)?;
            let mut markers = std::collections::BTreeMap::new();
            if !replace {
                for m in &p.markers {
                    markers.insert(m.tick, m.clone());
                }
            }
            let mut candidates = if kind == "words" {
                p.captions
                    .iter()
                    .flat_map(|c| c.words.iter())
                    .map(|w| Cue {
                        tick: w.start,
                        kind: CueKind::Word,
                        label: w
                            .text
                            .chars()
                            .take(40)
                            .filter(|c| !c.is_control())
                            .collect(),
                    })
                    .collect::<Vec<_>>()
            } else {
                a.cues
                    .iter()
                    .filter(|m| match kind.as_str() {
                        "bass" => matches!(m.kind, CueKind::Bass | CueKind::Drop),
                        "drops" => m.kind == CueKind::Drop,
                        "beats" => m.kind == CueKind::Beat,
                        _ => true,
                    })
                    .cloned()
                    .collect()
            };
            candidates.sort_by_key(|m| m.tick);
            for m in candidates.into_iter().step_by(every) {
                markers.entry(m.tick).or_insert(m);
            }
            let ops = [Edit::SetMarkers {
                markers: markers.into_values().collect(),
            }];
            p.apply(&ops)?;
            if let Some(path) = edits {
                write_new(&path, &ops)?;
            }
            Ok(json!({"analysis":a,"markers":p.markers,"ticks_per_second":240000}))
        }
        Tool::Montage {
            project,
            edits,
            shots,
            track,
            prefix,
        } => {
            let p = Project::load(&project)?;
            let ticks = p.markers.iter().map(|m| m.tick).collect::<Vec<_>>();
            let ops = rhythm::montage(&p, &shots, &ticks, track, &prefix)?;
            write_new(&edits, &ops)?;
            Ok(json!({"track":track,"shots":ops.len()}))
        }
    }
}
