//! The application, including the actual widgets, compiles for both targets.
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod performance;
mod bin;
mod paint;
mod panels;
mod surface;
mod widgets;
mod templates;
use crate::compositor::Acceleration;
use crate::{seconds, Clip, Edit, MediaKind, Project, Rate, TICKS_PER_SECOND};
#[cfg(target_arch = "wasm32")]
use browser::*;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2};
#[cfg(not(target_arch = "wasm32"))]
use native::*;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
enum Job {
    Preview(u64, Result<egui::ColorImage, String>),
    Export(Result<(), String>),
}
struct Editor {
    paint: Option<paint::Studio>,
    revision: u64,
    #[cfg(target_arch = "wasm32")]
    host: BrowserHost,
    scope_mode: crate::scopes::Scope,
    scope_texture: Option<egui::TextureHandle>,
    last_image: Option<std::sync::Arc<egui::ColorImage>>,
    media_tab: u8,
    inspector_tab: u8,
    template: crate::templates::SubjectSwitch,
    bin: bin::Bin,
    media_search: String,
    timeline_zoom: f32,
    timeline_snap: bool,
    timeline_drag: Option<(String, crate::timeline::DragKind, Pos2)>,
    generator: crate::generator::Generator,
    title_draft: Option<(String, String, crate::generator::Generator)>,
    presets: crate::presets::Catalog,
    preset_id: String,
    preset_ms: u32,
    preset_place: u8,
    preset_replace: bool,
    preset_layer: bool,
    preset_weight: f64,
    preset_hold_before: bool,
    preset_hold_after: bool,
    stack_id: String,
    stack_ms: u32,
    stack_fit: bool,
    stack_capture_id: String,
    stack_capture_name: String,
    curve_property: crate::Property,
    curve_ease: String,
    custom_bezier: [f64; 4],
    custom_temporal: [f64; 4],
    custom_spring: [f64; 2],
    speed_graph: bool,
    fonts: Vec<crate::fonts::FontInfo>,
    metrics: performance::Metrics,
    inspector_clip: Option<(u64, std::sync::Arc<Clip>)>,
    #[cfg(not(target_arch = "wasm32"))]
    imports: Option<FileWorker>,
    #[cfg(not(target_arch = "wasm32"))]
    next_scan: web_time::Instant,
    #[cfg(not(target_arch = "wasm32"))]
    font_scan: Option<Receiver<anyhow::Result<Vec<crate::fonts::FontInfo>>>>,
    #[cfg(feature = "native-media")]
    preview_tx: mpsc::Sender<PreviewRequest>,
    #[cfg(feature = "native-media")]
    preview_key: Option<(u64, Acceleration)>,
    playing: Option<(web_time::Instant, u64)>,
    #[cfg(feature = "native-media")]
    audio_prepare: Option<crate::playback::Preparation>,
    #[cfg(feature = "native-media")]
    audio_playback: Option<crate::playback::Playback>,
    #[cfg(feature = "native-media")]
    audio_cache: Option<crate::playback::Prepared>,
    audio_enabled: bool,
    displayed: Option<u64>,
    requested: Option<u64>,
    acceleration: Acceleration,
    p: Project,
    path: PathBuf,
    selected: Option<String>,
    frame: u64,
    media: String,
    output: String,
    status: String,
    undo: Vec<Project>,
    redo: Vec<Project>,
    texture: Option<egui::TextureHandle>,
    pending: Option<Receiver<Job>>,
    exporting: bool,
    disk: Option<Vec<u8>>,
}
impl Editor {
    fn new(path: PathBuf) -> anyhow::Result<Self> {
        #[cfg(not(target_arch = "wasm32"))]
        let disk = if path.exists() {
            Some(std::fs::read(&path)?)
        } else {
            None
        };
        #[cfg(target_arch = "wasm32")]
        let disk = None;
        #[cfg(not(target_arch = "wasm32"))]
        let p = if let Some(bytes) = &disk {
            let project: Project = serde_json::from_slice(bytes)?;
            project.validate()?;
            project
        } else {
            Project::new(1920, 1080, Rate::STANDARD, 10 * TICKS_PER_SECOND)
        };
        #[cfg(target_arch = "wasm32")]
        let p = Project::new(1920, 1080, Rate::STANDARD, 10 * TICKS_PER_SECOND);
        Ok(Self {
            paint: None,
            revision: 0,
            #[cfg(target_arch = "wasm32")]
            host: Default::default(),
            scope_mode: Default::default(),
            scope_texture: None,
            last_image: None,
            media_tab: 0,
            inspector_tab: 0,
            template: crate::templates::SubjectSwitch { overlap_ticks: 256000, ..Default::default() },
            bin: Default::default(),
            media_search: String::new(),
            timeline_zoom: 1.0,
            timeline_snap: true,
            timeline_drag: None,
            generator: Default::default(),
            title_draft: None,
            presets: preset_catalog()?,
            preset_id: "pop-in".into(),
            preset_ms: 600,
            preset_place: 0,
            preset_replace: false,
            preset_layer: true,
            preset_weight: 1.0,
            preset_hold_before: false,
            preset_hold_after: false,
            stack_id: "studio.title-sequence".into(),
            stack_ms: 2400,
            stack_fit: true,
            stack_capture_id: "custom.my-stack".into(),
            stack_capture_name: "My motion stack".into(),
            curve_property: crate::Property::X,
            curve_ease: "studio.fast-settle".into(),
            custom_bezier: [0.2, 0.0, 0.3, 1.0],
            custom_temporal: [0.12, 0.85, 0.0, 0.0],
            custom_spring: [0.72, 2.0],
            speed_graph: true,
            fonts: list_fonts()?,
            metrics: Default::default(),
            inspector_clip: None,
            #[cfg(not(target_arch = "wasm32"))]
            imports: None,
            #[cfg(not(target_arch = "wasm32"))]
            next_scan: web_time::Instant::now(),
            #[cfg(not(target_arch = "wasm32"))]
            font_scan: None,
            #[cfg(feature = "native-media")]
            preview_tx: preview_worker(),
            #[cfg(feature = "native-media")]
            preview_key: None,
            playing: None,
            #[cfg(feature = "native-media")]
            audio_prepare: None,
            #[cfg(feature = "native-media")]
            audio_playback: None,
            #[cfg(feature = "native-media")]
            audio_cache: None,
            audio_enabled: cfg!(any(feature = "native-media", target_arch = "wasm32")),
            displayed: None,
            requested: None,
            acceleration: Acceleration::Auto,
            p,
            path,
            selected: None,
            frame: 0,
            media: String::new(),
            output: "output.mp4".into(),
            status: "Ready".into(),
            undo: vec![],
            redo: vec![],
            texture: None,
            pending: None,
            exporting: false,
            disk,
        })
    }
    fn restore_history(&mut self, redo: bool) {
        let Some(p) = (if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        }) else {
            return;
        };
        self.revision += 1;
        self.bin = Default::default();
        self.invalidate_audio();
        self.frame = self.p.fps.convert_frame(self.frame, p.fps);
        let current = std::mem::replace(&mut self.p, p);
        if redo {
            self.undo.push(current);
        } else {
            self.redo.push(current);
        }
        self.texture = None;
        self.requested = None;
        self.displayed = None;
    }
    fn shortcuts(&mut self, ctx: &egui::Context, idle: bool, max: u64) {
        if ctx.wants_keyboard_input() {
            return;
        }
        use egui::Key;
        let pressed = |key| ctx.input(|i| i.key_pressed(key));
        let m = ctx.input(|i| i.modifiers);
        if m.command {
            if pressed(Key::S) {
                self.save();
            }
            if idle && (pressed(Key::Z) || pressed(Key::Y)) {
                self.restore_history(m.shift || pressed(Key::Y));
            }
            return;
        }
        if m.alt || m.ctrl {
            return;
        }
        if pressed(Key::Space) {
            if self.is_playing() {
                self.stop_playback();
            } else {
                if self.frame >= max {
                    self.frame = 0;
                }
                self.start_playback();
            }
        }
        if pressed(Key::ArrowLeft)
            || pressed(Key::ArrowRight)
            || pressed(Key::Home)
            || pressed(Key::End)
        {
            self.stop_playback();
            self.frame = if pressed(Key::Home) {
                0
            } else if pressed(Key::End) {
                max
            } else if pressed(Key::ArrowLeft) {
                self.frame.saturating_sub(1)
            } else {
                self.frame.saturating_add(1).min(max)
            };
        }
        if idle && (pressed(Key::B) || pressed(Key::Delete)) {
            if let Some(id) = self.selected.clone() {
                let op = if pressed(Key::B) {
                    editor_interface::Action::Split {
                        frame: self.frame,
                        new_id: self.unique("clip"),
                    }
                } else {
                    editor_interface::Action::Remove
                };
                self.action(&id, op);
            }
        }
    }
    fn edit(&mut self, ops: &[Edit]) {
        self.invalidate_audio();
        match self.p.apply_with_history(ops) {
            Ok(before) => {
                for op in ops { if let Edit::RelinkAsset{id,..}=op {self.bin.invalidate(id);} }
                self.frame = before.fps.convert_frame(self.frame, self.p.fps);
                self.revision += 1;
                self.undo.push(before);
                if self.undo.len() > 64 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                // Retain the last good texture during continuous property edits.
                self.requested = None;
                self.displayed = None;
                self.status = "Edited".into()
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    fn is_playing(&self) -> bool {
        #[cfg(feature = "native-media")]
        if self.audio_prepare.is_some() || self.audio_playback.is_some() {
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        if self.host.audio_active {
            return true;
        }
        self.playing.is_some()
    }
    fn stop_playback(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.stop_audio();
        self.playing = None;
        #[cfg(feature = "native-media")]
        {
            self.audio_prepare = None;
            self.audio_playback = None;
        }
    }
    fn invalidate_audio(&mut self) {
        self.stop_playback();
        #[cfg(feature = "native-media")]
        {
            self.audio_cache = None;
        }
    }
    fn start_playback(&mut self) {
        #[cfg(feature = "native-media")]
        if self.audio_enabled && crate::playback::has_audio(&self.p) {
            if let Some(pcm) = self.audio_cache.clone() {
                self.start_audio_device(pcm);
            } else {
                self.audio_prepare = Some(crate::playback::Preparation::start(
                    self.p.clone(),
                    self.path.clone(),
                ));
                self.status = "Preparing audio mix…".into();
            }
            return;
        }
        #[cfg(target_arch = "wasm32")]
        if self.audio_enabled && self.start_audio() {
            return;
        }
        self.playing = Some((web_time::Instant::now(), self.frame));
    }
    #[cfg(feature = "native-media")]
    fn start_audio_device(&mut self, pcm: crate::playback::Prepared) {
        let result = (|| -> anyhow::Result<_> {
            let tick = self.p.fps.frame_tick(self.frame)?;
            let start = crate::audio::sample_floor(tick)?;
            crate::playback::Playback::start(pcm, start)
        })();
        match result {
            Ok(p) => {
                self.status = format!(
                    "Audio playback · {} Hz · {} channels",
                    p.device_rate, p.channels
                );
                self.audio_playback = Some(p);
            }
            Err(e) => {
                self.status =
                    format!("Audio playback unavailable: {e:#}. Disable audio for silent preview.")
            }
        }
    }
    fn unique(&self, prefix: &str) -> String {
        (1..)
            .map(|i| format!("{prefix}-{i}"))
            .find(|id| !self.p.assets.contains_key(id) && !self.p.clips.iter().any(|c| &c.id == id))
            .unwrap()
    }
}
impl eframe::App for Editor {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        self.poll_browser(ctx);
        self.metrics.update(self.is_playing());
        let done = self.pending.as_ref().and_then(|r| match r.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Job::Export(Err("Worker disconnected".into())))
            }
            _ => None,
        });
        if let Some(job) = done {
            self.pending = None;
            self.exporting = false;
            match job {
                Job::Preview(frame, _) if self.requested != Some(frame) => {
                    // The user edited the project while this request was in flight.
                    // Never publish either a stale image or its error.
                    #[cfg(feature = "native-media")]
                    {self.preview_key = None;}
                }
                Job::Preview(frame, Ok(_)) if !self.is_playing() && frame != self.frame => {
                    self.requested = None;
                }
                Job::Preview(frame, Ok(img)) => {
                    self.metrics.accept(self.is_playing());
                    self.displayed = Some(frame);
                    if self.media_tab == 3 {
                        self.scope_texture = widgets::scope_texture(ctx, self.scope_mode, &img);
                    }
                    let img = std::sync::Arc::new(img);
                    self.last_image = Some(img.clone());
                    if let Some(tex) = &mut self.texture {
                        tex.set(img, egui::TextureOptions::LINEAR);
                    } else {
                        self.texture =
                            Some(ctx.load_texture("preview", img, egui::TextureOptions::LINEAR));
                    }
                }
                Job::Export(Ok(())) => self.status = "Export complete".into(),
                Job::Preview(_, Err(e)) | Job::Export(Err(e)) => {
                    #[cfg(feature = "native-media")]
                    {
                        self.preview_key = None;
                    }
                    self.status = e;
                    self.stop_playback();
                }
            }
        }
        if self.paint.is_some() {
            self.paint_window(ctx);
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_files(ctx);
        // An export owns the output. A replaceable preview never owns the editor.
        let idle = !self.exporting;
        let max = ((i128::from(self.p.duration) * i128::from(self.p.fps.num) - 1)
            / (i128::from(TICKS_PER_SECOND) * i128::from(self.p.fps.den)))
        .min(i128::from(u64::MAX)) as u64;
        #[cfg(feature = "native-media")]
        {
            if let Some(result) = self.audio_prepare.as_ref().and_then(|p| p.poll()) {
                self.audio_prepare = None;
                match result {
                    Ok(pcm) => {
                        self.audio_cache = Some(pcm.clone());
                        self.start_audio_device(pcm);
                    }
                    Err(e) => self.status = e,
                }
            }
            if self.audio_prepare.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(30));
            }
            if let Some(play) = &self.audio_playback {
                let sample = play.sample();
                let frames = u128::from(sample) * u128::from(self.p.fps.num)
                    / (48000u128 * u128::from(self.p.fps.den));
                self.frame = (frames.min(u128::from(max))) as u64;
                let failed = play.failed();
                let ended = play.ended();
                if failed || ended {
                    self.stop_playback();
                    if failed {
                        self.status = "Audio device disconnected or failed".into();
                    } else {
                        self.frame = max;
                    }
                }
                ctx.request_repaint();
            }
        }
        if let Some((start, base)) = self.playing {
            let elapsed =
                start.elapsed().as_secs_f64() * self.p.fps.num as f64 / self.p.fps.den as f64;
            self.frame = base.saturating_add(elapsed.floor() as u64).min(max);
            if self.frame == max {
                self.playing = None;
            }
            ctx.request_repaint();
        }
        let previous_mode = self.acceleration;
        #[cfg(not(target_arch = "wasm32"))]
        if idle {
            let files = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect::<Vec<_>>()
            });
            for path in files {
                if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                {
                    self.open_project(path);
                    break;
                }
                self.import_path(ctx,path);
            }
        }
        self.shortcuts(ctx, idle, max);
        self.header(ctx, idle);
        egui::TopBottomPanel::bottom("timeline")
            .frame(widgets::panel())
            .resizable(true)
            .default_height(232.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Timeline");
                    ui.checkbox(&mut self.timeline_snap, "Snap").on_hover_text("Hold Shift to bypass snapping");
                    ui.label("Zoom");
                    ui.add(egui::Slider::new(&mut self.timeline_zoom, 1.0..=8.0).show_value(false));
                    if ui.button("Fit").clicked() {
                        self.timeline_zoom = 1.0;
                    }
                    ui.weak(self.metrics.label()).on_hover_text("UI updates and accepted preview frames per second during playback. When paused, time from request to a received image. Excludes monitor presentation.");
                    if let Some(track) = self
                        .selected
                        .as_ref()
                        .and_then(|id| self.p.clips.iter().find(|c| &c.id == id))
                        .map(|c| c.track)
                    {
                        let mut s = self.p.track(track);
                        let old = s.clone();
                        ui.separator();
                        ui.label(format!("Track {track}"));
                        ui.checkbox(&mut s.visible, "V");
                        ui.checkbox(&mut s.muted, "M");
                        ui.checkbox(&mut s.solo, "S");
                        ui.checkbox(&mut s.locked, "L");
                        if s != old && idle {
                            self.edit(&[Edit::SetTrack { track, settings: s }]);
                        }
                    }
                });
                let max = ((i128::from(self.p.duration) * i128::from(self.p.fps.num) - 1)
                    / (i128::from(TICKS_PER_SECOND) * i128::from(self.p.fps.den)))
                .min(i128::from(u64::MAX)) as u64;
                self.frame = self.frame.min(max);

                let mut tracks: Vec<_> = self
                    .p
                    .clips
                    .iter()
                    .map(|c| c.track)
                    .chain(self.p.tracks.keys().copied())
                    .collect();
                tracks.sort_unstable_by(|a, b| b.cmp(a));
                tracks.dedup();
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        use crate::timeline::DragKind;
                        let (r, response) = ui.allocate_exact_size(
                            Vec2::new(
                                ui.available_width().max(20.0) * self.timeline_zoom,
                                (tracks.len().max(1) * 42 + 34) as f32,
                            ),
                            Sense::click_and_drag(),
                        );
                        let paint = ui.painter_at(r);
                        paint.rect_filled(r, 1.0, widgets::rgb(0x141518));
                        let duration = self.p.duration;
                        let width = (r.width() - 84.0).max(1.0);
                        let x =
                            |t: i64| r.left() + 84.0 + width * (t as f64 / duration as f64) as f32;
                        widgets::timeline_grid(&paint, r, &tracks, duration);
                        if let Some(range)=self.p.timeline_range {
                            paint.rect_filled(Rect::from_min_max(Pos2::new(x(range.start),r.top()+25.),Pos2::new(x(range.end),r.top()+28.)),0.,widgets::rgb(0x69bee8));
                        }
                        for marker in &self.p.markers {
                            let mx=x(marker.tick);
                            paint.vline(mx,r.top()+14.0..=r.top()+26.,egui::Stroke::new(2_f32, widgets::rgb(0xf1b15a)));
                        }
                        if tracks.is_empty() {
                            paint.text(
                                r.center() + Vec2::new(40., 14.),
                                egui::Align2::CENTER_CENTER,
                                "Import media, then insert a clip to start editing.",
                                egui::FontId::proportional(13.),
                                widgets::rgb(0xa3a8b1),
                            );
                        }
                        // Borrow heavy clip data only inside hit testing and painting.
                        let clips = &self.p.clips;
                        let playhead = self.p.fps.frame_tick(self.frame).unwrap_or(0);
                        let hit = |pos: Pos2| {
                            clips.iter().rev().find_map(|c| {
                                let top = r.top()
                                    + 30.0
                                    + tracks.binary_search_by(|v| c.track.cmp(v)).unwrap() as f32
                                        * 42.0
                                    + 2.0;
                                let rect = Rect::from_min_max(
                                    Pos2::new(x(c.start), top),
                                    Pos2::new(x(c.end().unwrap()), top + 36.0),
                                );
                                if rect.contains(pos) {
                                    let edge = (rect.width() / 3.0).min(7.0);
                                    Some((
                                        c.id.clone(),
                                        if pos.x - rect.left() < edge {
                                            DragKind::TrimStart
                                        } else if rect.right() - pos.x < edge {
                                            DragKind::TrimEnd
                                        } else {
                                            DragKind::Move
                                        },
                                    ))
                                } else {
                                    None
                                }
                            })
                        };
                        let pressed = ui.input(|i| i.pointer.press_origin());
                        let hit_now = if response.drag_started() { pressed.and_then(hit) }
                            else if response.clicked() { response.interact_pointer_pos().and_then(hit) }
                            else { None };
                        if (response.dragged() || response.drag_stopped()) && pressed.is_some_and(|pos|pos.y<r.top()+30. && pos.x>=r.left()+84.) {
                            if let Some(pos)=response.interact_pointer_pos(){
                                self.stop_playback();
                                self.frame=(((pos.x-r.left()-84.)/width).clamp(0.,1.) as f64 * max as f64).round() as u64;
                            }
                        }
                        if response.drag_started() {
                            self.timeline_drag = None;
                            if idle {
                                if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
                                    self.timeline_drag =
                                        hit_now.clone().map(|(id, kind)| (id, kind, origin));
                                    if let Some((id, _, _)) = &self.timeline_drag {
                                        self.selected = Some(id.clone());
                                        self.stop_playback();
                                    }
                                }
                            } else {
                                self.status =
                                    "Finish the current render before dragging clips".into();
                            }
                        }
                        if response.clicked() {
                            if let Some(pos) = response.interact_pointer_pos() {
                                if let Some((id, _)) = hit_now {
                                    self.selected = Some(id);
                                    self.inspector_tab = 0;
                                } else if pos.y < r.top() + 30.0 && pos.x >= r.left() + 84.0 {
                                    self.stop_playback();
                                    self.frame =
                                        (((pos.x - r.left() - 84.0) / width).clamp(0.0, 1.0)
                                            * max as f32)
                                            .round() as u64;
                                }
                            }
                        }
                        let mut preview = None;
                        if let Some((id, kind, origin)) = self.timeline_drag.clone() {
                            if let Some(c) = self.p.clips.iter().find(|c| c.id == id) {
                                let base = if kind == DragKind::TrimEnd {
                                    c.end().unwrap()
                                } else {
                                    c.start
                                };
                                let pos = response
                                    .interact_pointer_pos()
                                    .or_else(|| ui.input(|i| i.pointer.latest_pos()))
                                    .unwrap_or(origin);
                                let desired = base.saturating_add(
                                    ((pos.x - origin.x) as f64 * duration as f64 / width as f64)
                                        .round() as i64,
                                );
                                let track = if kind == DragKind::Move {
                                    tracks
                                        .get(((pos.y - r.top() - 30.0) / 42.0).floor().max(0.0)
                                            as usize)
                                        .copied()
                                        .unwrap_or(c.track)
                                } else {
                                    c.track
                                };
                                let threshold =
                                    (8.0 * duration as f64 / width as f64).round() as i64;
                                let snap = self.timeline_snap && !ui.input(|i| i.modifiers.shift);
                                if let Ok(v) = crate::timeline::drag(
                                    &self.p, &id, kind, desired, track, threshold, playhead, snap,
                                ) {
                                    preview = Some((id, v));
                                }
                            }
                        }
                        for c in &self.p.clips {
                            let (start, end, track) = if let Some((id, v)) = &preview {
                                if id == &c.id {
                                    (v.start, v.start + v.duration, v.track)
                                } else {
                                    (c.start, c.end().unwrap(), c.track)
                                }
                            } else {
                                (c.start, c.end().unwrap(), c.track)
                            };
                            let top = r.top()
                                + 30.0
                                + tracks.binary_search_by(|v| track.cmp(v)).unwrap_or(0) as f32
                                    * 42.0
                                + 2.0;
                            let rect = Rect::from_min_max(
                                Pos2::new(x(start), top),
                                Pos2::new(x(end), top + 36.0),
                            );
                            if !rect.intersects(paint.clip_rect()) { continue; }
                            let asset = &self.p.assets[&c.asset];
                            let selected = self.selected.as_ref() == Some(&c.id);
                            widgets::clip(&paint, rect, asset, selected);
                            if !selected && !response.hover_pos().is_some_and(|pos|rect.contains(pos)) { continue; }
                            let edge = (rect.width() / 3.0).min(3.0);
                            for left in [rect.left(), rect.right() - edge] {
                                paint.rect_filled(
                                    Rect::from_min_size(
                                        Pos2::new(left, rect.top()),
                                        Vec2::new(edge, rect.height()),
                                    ),
                                    1.0,
                                    widgets::rgb(if selected{0xf6c96c}else{0xd9dee5}),
                                );
                            }
                        }
                        if response.drag_stopped() {
                            self.timeline_drag = None;
                            if let Some((_, v)) = preview {
                                if idle {
                                    self.edit(&[v.edit]);
                                } else {
                                    self.status =
                                        "Timeline drag cancelled: render in progress".into();
                                }
                            }
                        }
                        let play = x(self.p.fps.frame_tick(self.frame).unwrap_or(playhead));
                        let top=r.top();
                        paint.add(egui::Shape::convex_polygon(vec![egui::pos2(play-5.,top),egui::pos2(play+5.,top),egui::pos2(play+5.,top+7.),egui::pos2(play,top+12.),egui::pos2(play-5.,top+7.)],widgets::rgb(0xff685e),egui::Stroke::NONE));
                        paint.line_segment(
                            [Pos2::new(play, r.top()), Pos2::new(play, r.bottom())],
                            egui::Stroke::new(1.5_f32, widgets::rgb(0xff685e)),
                        );
                    });
            });
        egui::SidePanel::left("media").frame(widgets::panel()).resizable(true).default_width(274.0).width_range(255.0..=460.0).show(ctx,|ui|{
            ui.heading("Media pool");widgets::tabs(ui,&mut self.media_tab,&["Media","Generators","Project","Scopes"]);ui.add_space(4.);
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
            if self.media_tab==3{
                let old=self.scope_mode;egui::ComboBox::from_id_salt("scope-mode").selected_text(old.label()).show_ui(ui,|ui|{for s in crate::scopes::Scope::ALL{ui.selectable_value(&mut self.scope_mode,s,s.label());}});
                if old!=self.scope_mode||self.scope_texture.is_none(){if let Some(img)=&self.last_image{self.scope_texture=widgets::scope_texture(ctx,self.scope_mode,img);}}
                if let Some(t)=&self.scope_texture{let size=t.size_vec2();let scale=(ui.available_width()/size.x).min(2.0);ui.image((t.id(),size*scale));}else{ui.label("Render a frame to inspect its scopes.");}
                ui.label("SDR program output");
            }else if self.media_tab==2{
            ui.collapsing("Project format",|ui|{
                // Apply each atomic canvas change; invalid intermediate values are rejected.
                let(mut w,mut h,mut fps)=(self.p.width,self.p.height,self.p.fps);let mut changed=false;
                ui.add_enabled_ui(idle,|ui|{
                    ui.horizontal(|ui|{ui.label("Width");changed|=ui.add(egui::DragValue::new(&mut w).range(2..=16384).speed(2)).changed();});
                    ui.horizontal(|ui|{ui.label("Height");changed|=ui.add(egui::DragValue::new(&mut h).range(2..=16384).speed(2)).changed();});
                    let current=Rate::PRESETS.iter().find(|(_,r)|*r==fps)
                        .map(|(name,_)|format!("{name} fps"))
                        .unwrap_or_else(||format!("{}/{} fps",fps.num,fps.den));
                    egui::ComboBox::from_id_salt("project-rate").selected_text(current)
                        .width(ui.available_width()).show_ui(ui,|ui|{
                            for &(name,rate) in Rate::PRESETS {
                                changed |= ui.selectable_value(&mut fps,rate,format!("{name} fps")).changed();
                            }
                        });
                    ui.horizontal(|ui|{ui.label("FPS numerator");changed|=ui.add(egui::DragValue::new(&mut fps.num).range(1..=240000)).changed();});
                    ui.horizontal(|ui|{ui.label("FPS denominator");changed|=ui.add(egui::DragValue::new(&mut fps.den).range(1..=100000)).changed();});
                });
                if changed{w=w.max(2)&!1;h=h.max(2)&!1;self.edit(&[Edit::SetCanvas{width:w,height:h,fps}]);}
                if ui.add_enabled(idle,egui::Button::new("Fit duration to content")).clicked(){self.edit(&[Edit::FitDurationToContent]);}
                let mut duration=seconds(self.p.duration);if ui.add_enabled(idle,egui::DragValue::new(&mut duration).range(0.01..=86400.0).speed(0.1).suffix(" s")).changed(){self.edit(&[Edit::SetDuration{duration:(duration*TICKS_PER_SECOND as f64).round() as i64}]);}
            });
            ui.collapsing("Timeline in/out",|ui|{
                let prior=self.p.timeline_range;
                let mut range=prior.unwrap_or(crate::TimelineRange{start:0,end:self.p.duration});
                ui.add_enabled_ui(idle,|ui|{
                    let mut start=seconds(range.start);let mut end=seconds(range.end);
                    let a=ui.add(egui::DragValue::new(&mut start).range(0.0..=seconds(self.p.duration)).speed(0.01).prefix("In ").suffix(" s")).changed();
                    let b=ui.add(egui::DragValue::new(&mut end).range(0.0..=seconds(self.p.duration)).speed(0.01).prefix("Out ").suffix(" s")).changed();
                    if a||b{range.start=(start*TICKS_PER_SECOND as f64).round() as i64;range.end=(end*TICKS_PER_SECOND as f64).round() as i64;self.edit(&[Edit::SetTimelineRange{range:Some(range)}]);}
                    ui.horizontal(|ui|{
                        if ui.button("Mark in").clicked(){range.start=self.p.fps.frame_tick(self.frame).unwrap_or(0);self.edit(&[Edit::SetTimelineRange{range:Some(range)}]);}
                        if ui.button("Mark out").clicked(){range.end=self.p.fps.frame_tick(self.frame.saturating_add(1)).unwrap_or(self.p.duration).min(self.p.duration);self.edit(&[Edit::SetTimelineRange{range:Some(range)}]);}
                        if ui.button("Clear").clicked(){self.edit(&[Edit::SetTimelineRange{range:None}]);}
                    });
                });
                ui.label("Saved project markers; use Export marked MP4 to render only this range.");
            });
            ui.collapsing("Narration ducking",|ui|{
                let mut rules=self.p.ducking.clone();let mut remove=None;
                ui.add_enabled_ui(idle,|ui|{
                    for (i,rule) in rules.iter_mut().enumerate(){
                        ui.push_id(("ducking",i),|ui|{
                            ui.label(format!("Rule {}",i+1));
                            ui.checkbox(&mut rule.enabled,"Enabled");
                            ui.add(egui::DragValue::new(&mut rule.source_track).prefix("Narration track "));
                            ui.add(egui::DragValue::new(&mut rule.target_track).prefix("Music track "));
                            ui.horizontal(|ui|{ui.selectable_value(&mut rule.source,crate::DuckSource::Words,"Linked words");ui.selectable_value(&mut rule.source,crate::DuckSource::Clips,"Whole clips");});
                            ui.add(egui::Slider::new(&mut rule.reduction_db,0.0..=60.0).text("Reduction dB"));
                            for (name,ticks) in [("Attack",&mut rule.attack_ticks),("Hold",&mut rule.hold_ticks),("Release",&mut rule.release_ticks)]{
                                let mut ms=*ticks as f64/240.0;
                                if ui.add(egui::DragValue::new(&mut ms).range(0.0..=5000.0).prefix(name).suffix(" ms")).changed(){*ticks=(ms*240.0).round() as i64;}
                            }
                            if ui.button("Remove rule").clicked(){remove=Some(i);}
                            ui.separator();
                        });
                    }
                    if ui.add_enabled(rules.len()<32,egui::Button::new("Add ducking rule")).clicked(){
                        let target=(0..32).find(|t|!rules.iter().any(|r|r.target_track==*t)).unwrap_or(32);
                        rules.push(crate::DuckingRule{target_track:target,source_track:if target==1{0}else{1},..Default::default()});
                    }
                });
                if let Some(i)=remove{rules.remove(i);}
                if rules!=self.p.ducking{self.edit(&[Edit::SetDucking{rules}]);}
                ui.label("Linked word timings follow narration edits. Whole clip mode ducks during the entire clip.");
            });
            let effect_tracks:std::collections::BTreeSet<i32>=self.p.clips.iter().map(|c|c.track).chain(self.p.tracks.keys().copied()).chain(self.p.track_audio.keys().copied()).collect();
            let clip_targets:Vec<_>=self.p.clips.iter().filter(|c|{let a=&self.p.assets[&c.asset];a.kind==MediaKind::Audio||a.has_audio}).map(|c|c.id.clone()).collect();
            for (target,clip_id) in std::iter::once((None,None)).chain(effect_tracks.into_iter().map(|t|(Some(t),None))).chain(clip_targets.into_iter().map(|id|(None,Some(id)))){
            ui.push_id(("audio-effects",target,&clip_id),|ui|{ui.collapsing(if let Some(id)=&clip_id{format!("Clip {id} audio effects")}else{target.map_or_else(||"Master audio effects".to_owned(),|t|format!("Track {t} audio effects"))},|ui|{
                let original=if let Some(id)=&clip_id{self.p.clips.iter().find(|c|&c.id==id).unwrap().audio_effects.clone()}else{target.map_or_else(||self.p.master_audio.clone(),|t|self.p.track_audio.get(&t).cloned().unwrap_or_default())};
                let locked=target.is_some_and(|t|self.p.track_locked(t))||clip_id.as_ref().is_some_and(|id|self.p.clips.iter().find(|c|&c.id==id).is_some_and(|c|self.p.track_locked(c.track)));
                let mut settings=original.clone();let mut remove=None;
                ui.add_enabled_ui(idle&&!locked,|ui|{
                    ui.add(egui::DragValue::new(&mut settings.filters.highpass_hz).range(0.0..=20000.0).prefix("High-pass ").suffix(" Hz (0=bypass)"));
                    ui.add(egui::DragValue::new(&mut settings.filters.lowpass_hz).range(0.0..=20000.0).prefix("Low-pass ").suffix(" Hz (0=bypass)"));
                    for (i,b) in settings.eq.iter_mut().enumerate(){ui.push_id(("master-eq",i),|ui|{
                        ui.add(egui::DragValue::new(&mut b.hz).range(20.0..=20000.0).suffix(" Hz"));
                        ui.add(egui::DragValue::new(&mut b.q).range(0.1..=12.0).speed(0.1).prefix("Q "));
                        ui.add(egui::DragValue::new(&mut b.gain_db).range(-24.0..=24.0).speed(0.1).suffix(" dB"));
                        if ui.button("Remove EQ band").clicked(){remove=Some(i);}
                    });}
                    if ui.add_enabled(settings.eq.len()<8,egui::Button::new("Add EQ band")).clicked(){settings.eq.push(Default::default());}
                    let g=&mut settings.gate;ui.checkbox(&mut g.enabled,"Noise gate");
                    ui.add(egui::DragValue::new(&mut g.threshold_db).range(-100.0..=0.0).prefix("Gate threshold ").suffix(" dBFS"));
                    ui.add(egui::DragValue::new(&mut g.hysteresis_db).range(0.0..=24.0).prefix("Hysteresis ").suffix(" dB"));
                    ui.add(egui::DragValue::new(&mut g.range_db).range(0.0..=100.0).prefix("Attenuation ").suffix(" dB"));
                    ui.add(egui::DragValue::new(&mut g.attack_ms).range(0.1..=500.0).prefix("Gate attack ").suffix(" ms"));
                    ui.add(egui::DragValue::new(&mut g.hold_ms).range(0.0..=2000.0).prefix("Gate hold ").suffix(" ms"));
                    ui.add(egui::DragValue::new(&mut g.release_ms).range(1.0..=5000.0).prefix("Gate release ").suffix(" ms"));
                    let d=&mut settings.deesser;ui.checkbox(&mut d.enabled,"De-esser");
                    ui.add(egui::DragValue::new(&mut d.hz).range(2000.0..=16000.0).prefix("Cutoff ").suffix(" Hz"));
                    ui.add(egui::DragValue::new(&mut d.threshold_db).range(-80.0..=0.0).prefix("De-esser threshold ").suffix(" dBFS"));
                    ui.add(egui::DragValue::new(&mut d.ratio).range(1.0..=20.0).speed(0.1).prefix("De-esser ratio "));
                    ui.add(egui::DragValue::new(&mut d.max_reduction_db).range(0.0..=24.0).prefix("Max reduction ").suffix(" dB"));
                    ui.add(egui::DragValue::new(&mut d.attack_ms).range(0.1..=500.0).prefix("De-esser attack ").suffix(" ms"));
                    ui.add(egui::DragValue::new(&mut d.release_ms).range(1.0..=5000.0).prefix("De-esser release ").suffix(" ms"));
                    let c=&mut settings.compressor;
                    ui.checkbox(&mut c.enabled,"Compressor");
                    ui.add(egui::DragValue::new(&mut c.threshold_db).range(-80.0..=0.0).prefix("Threshold ").suffix(" dBFS"));
                    ui.add(egui::DragValue::new(&mut c.ratio).range(1.0..=20.0).speed(0.1).prefix("Ratio "));
                    ui.add(egui::DragValue::new(&mut c.attack_ms).range(0.1..=500.0).prefix("Attack ").suffix(" ms"));
                    ui.add(egui::DragValue::new(&mut c.release_ms).range(1.0..=5000.0).prefix("Release ").suffix(" ms"));
                    ui.add(egui::DragValue::new(&mut c.makeup_db).range(-24.0..=24.0).prefix("Makeup ").suffix(" dB"));
                    ui.add(egui::DragValue::new(&mut settings.output_gain_db).range(-60.0..=24.0).prefix("Output gain ").suffix(" dB"));
                    let l=&mut settings.limiter;ui.checkbox(&mut l.enabled,"Sample-peak limiter");
                    ui.add(egui::DragValue::new(&mut l.ceiling_db).range(-24.0..=0.0).prefix("Ceiling ").suffix(" dBFS"));
                    ui.add(egui::DragValue::new(&mut l.release_ms).range(1.0..=5000.0).prefix("Release ").suffix(" ms"));
                });
                if let Some(i)=remove{settings.eq.remove(i);}
                if settings!=original{let op=if let Some(id)=&clip_id{Edit::SetClipAudio{id:id.clone(),settings}}else{match target{None=>Edit::SetMasterAudio{settings},Some(track)=>Edit::SetTrackAudio{track,settings}}};self.edit(&[op]);}
                ui.label("Post-mix stereo effects. Limiter is sample-peak, not true-peak.");
            });
            });}
            ui.collapsing("Render quality",|ui|{
                let mut settings=self.p.motion_blur;
                ui.add_enabled_ui(idle,|ui|{ui.add(egui::Slider::new(&mut settings.samples,1..=16).text("Shutter samples"));ui.add(egui::Slider::new(&mut settings.shutter_angle,0..=360).text("Shutter angle"));});
                if settings!=self.p.motion_blur{self.edit(&[Edit::SetMotionBlur{settings}]);}
                ui.label("1 sample disables temporal motion blur. More samples increase render cost.");
            });
            }else if self.media_tab==1{ui.collapsing("Generated media",|ui|{
                use crate::generator::{Shape,FillKind};
                let mut text=self.generator.title.is_some();if ui.checkbox(&mut text,"Text / title").changed(){if text{let mut title=crate::title::Title::default();if let Some(f)=self.fonts.first(){title.font_id=f.id.clone();}self.generator.title=Some(title);self.generator.width=1280;self.generator.height=360;}else{self.generator.title=None;}}
                if self.generator.title.is_some(){widgets::title_controls(ui,&mut self.generator,&self.fonts,&self.presets);}
                else{
                egui::ComboBox::from_id_salt("generate-shape").selected_text(self.generator.shape.label()).show_ui(ui,|ui|{for s in Shape::ALL{ui.selectable_value(&mut self.generator.shape,s,s.label());}});
                egui::ComboBox::from_id_salt("generate-fill").selected_text(self.generator.fill.label()).show_ui(ui,|ui|{for f in FillKind::ALL{ui.selectable_value(&mut self.generator.fill,f,f.label());}});
                ui.horizontal(|ui|{ui.label("Width");ui.add(egui::DragValue::new(&mut self.generator.width).range(1..=4096));});ui.horizontal(|ui|{ui.label("Height");ui.add(egui::DragValue::new(&mut self.generator.height).range(1..=4096));});
                ui.horizontal(|ui|{ui.label("Color A");ui.color_edit_button_srgba_unmultiplied(&mut self.generator.color_a);});ui.horizontal(|ui|{ui.label("Color B");ui.color_edit_button_srgba_unmultiplied(&mut self.generator.color_b);});
                ui.add(egui::Slider::new(&mut self.generator.radius.default,0.0..=0.5).text("Corner radius"));ui.add(egui::Slider::new(&mut self.generator.angle.default,-180.0..=180.0).text("Gradient angle"));ui.add(egui::Slider::new(&mut self.generator.ring_width.default,0.0..=0.5).text("Ring width"));}
                if ui.add_enabled(idle,egui::Button::new(if text{"Create title asset"}else{"Create generated asset"})).clicked(){
                    match widgets::validate_generator(&self.generator){Ok(())=>{let id=self.unique("generated");let name=if let Some(t)=&self.generator.title{format!("Title: {}",t.text.replace('\n'," ").chars().take(72).collect::<String>())}else{format!("{} / {}",self.generator.shape.label(),self.generator.fill.label())};let asset=crate::Asset::generated(name,5*TICKS_PER_SECOND,self.generator.clone());self.edit(&[Edit::AddAsset{id,asset}]);},Err(e)=>self.status=format!("{e:#}")}
                }
            });
            }else{
            if ui.add_enabled_ui(idle,|ui|ui.add_sized([ui.available_width(),34.],widgets::primary("+   Import media"))).inner.clicked(){
                self.pick_media(ctx,None);
            }
            ui.collapsing("Templates", |ui| self.template_controls(ui,idle));
            ui.add(egui::TextEdit::singleline(&mut self.media_search).desired_width(f32::INFINITY).hint_text("Search media"));
            if self.p.assets.is_empty(){ui.add_space(14.);ui.vertical_centered(|ui|{ui.label("Drop media files here");ui.weak("Originals stay on your device.");});}
            #[cfg(not(target_arch="wasm32"))]
ui.collapsing("Import by path",|ui|{
                ui.text_edit_singleline(&mut self.media);
                if ui.add_enabled(idle,egui::Button::new("Import")).clicked(){self.import_path(ctx,PathBuf::from(&self.media))}
            });
            self.media_rows(ui,idle);
            }
            });
        });
        egui::SidePanel::right("inspector").frame(widgets::panel()).resizable(true).default_width(328.0).width_range(255.0..=460.0).show(ctx,|ui|{
            ui.heading("Inspector");widgets::tabs(ui,&mut self.inspector_tab,&["Clip","Captions"]);ui.add_space(4.);
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
            if self.inspector_tab==0{
            if self.inspector_clip.as_ref().is_none_or(|(rev,c)|*rev!=self.revision || Some(&c.id)!=self.selected.as_ref()) {
                self.inspector_clip=self.selected.as_ref().and_then(|id|self.p.clips.iter().find(|c|&c.id==id)).map(|c|(self.revision,std::sync::Arc::new(c.clone())));
            }
            if let Some((_,c))=self.inspector_clip.clone(){ui.add(egui::Label::new(self.p.assets[&c.asset].path.file_name().unwrap_or_default().to_string_lossy()).truncate()).on_hover_text(self.p.assets[&c.asset].path.display().to_string());let local=(self.p.fps.frame_tick(self.frame).unwrap_or(c.start)-c.start).clamp(0,c.duration);
                if self.p.assets[&c.asset].kind!=MediaKind::Audio && self.p.assets[&c.asset].generator.is_none() {
                    if ui.add_enabled(idle&&!self.p.track_locked(c.track),widgets::primary("Paint mask")).clicked(){self.open_paint(ctx,&c);}
                }
                if let Some(original)=self.p.assets[&c.asset].generator.as_ref().filter(|g|g.title.is_some()).cloned(){
                    let sig=serde_json::to_string(&original).unwrap_or_default();
                    if self.title_draft.as_ref().is_none_or(|(id,s,_)|id!=&c.asset||s!=&sig){self.title_draft=Some((c.asset.clone(),sig,original.clone()));}
                    let mut apply=None;
                    ui.add_enabled_ui(idle&&!self.p.track_locked(c.track),|ui|{egui::CollapsingHeader::new("Title source").default_open(true).show(ui,|ui|{
                        let draft=&mut self.title_draft.as_mut().unwrap().2;widgets::title_controls(ui,draft,&self.fonts,&self.presets);
                        ui.label("Changes affect all clips using this title asset.");
                        if ui.button("Apply title changes").clicked(){apply=Some(draft.clone());}
                        if ui.button("Reset draft").clicked(){*draft=original.clone();}
                    });});
                    if let Some(generator)=apply{match widgets::validate_generator(&generator){Ok(())=>self.edit(&[Edit::SetGenerator{id:c.asset.clone(),generator}]),Err(e)=>self.status=format!("{e:#}")}}
                }
                if idle&&!self.p.track_locked(c.track){self.shot_tools(ui,&c);let ops=widgets::properties(ui,&c,local);if !ops.is_empty(){self.edit(&ops);}}
                let (mut start,mut source,mut dur,mut track)=(seconds(c.start),seconds(c.source_in),seconds(c.duration),c.track);
                ui.add_enabled_ui(idle&&!self.p.track_locked(c.track),|ui|{let mut m=false;ui.horizontal(|ui|{ui.label("Start (s)");m|=ui.add(egui::DragValue::new(&mut start).speed(0.01)).changed();});ui.horizontal(|ui|{ui.label("Track");m|=ui.add(egui::DragValue::new(&mut track)).changed();});if m{self.edit(&[Edit::MoveClip{id:c.id.clone(),start:(start*TICKS_PER_SECOND as f64).round() as i64,track}]);}
                let mut t=false;ui.horizontal(|ui|{ui.label("Source in (s)");t|=ui.add(egui::DragValue::new(&mut source).speed(0.01)).changed();});ui.horizontal(|ui|{ui.label("Length (s)");t|=ui.add(egui::DragValue::new(&mut dur).speed(0.01)).changed();});if t{self.edit(&[Edit::TrimClip{id:c.id.clone(),source_in:(source*TICKS_PER_SECOND as f64).round() as i64,duration:(dur*TICKS_PER_SECOND as f64).round() as i64}]);}let mut gain=c.gain;if ui.add(egui::Slider::new(&mut gain,0.0..=4.0).text("Audio gain")).changed(){self.edit(&[Edit::SetGain{id:c.id.clone(),gain}]);}
                let (mut fade_in,mut fade_out)=(seconds(c.fade_in.min(c.duration)),seconds(c.fade_out.min(c.duration)));let mut fades=false;
                fades|=ui.add(egui::Slider::new(&mut fade_in,0.0..=seconds(c.duration)).text("Fade in (s)")).changed();
                fades|=ui.add(egui::Slider::new(&mut fade_out,0.0..=seconds(c.duration)).text("Fade out (s)")).changed();
                if fades{self.edit(&[Edit::SetAudioFades{id:c.id.clone(),fade_in:(fade_in*TICKS_PER_SECOND as f64).round() as i64,fade_out:(fade_out*TICKS_PER_SECOND as f64).round() as i64}]);}
                let (mut ax,mut ay)=(c.anchor_x,c.anchor_y);let mut anchor=false;
                anchor|=ui.add(egui::Slider::new(&mut ax,0.0..=1.0).text("Anchor X")).changed();
                anchor|=ui.add(egui::Slider::new(&mut ay,0.0..=1.0).text("Anchor Y")).changed();
                if anchor{self.edit(&[Edit::SetAnchor{id:c.id.clone(),x:ax,y:ay}]);}
                let mut blend=c.blend;
                egui::ComboBox::from_id_salt("blend-mode").selected_text(blend.label()).show_ui(ui,|ui|{
                    for m in crate::color::BlendMode::ALL{ui.selectable_value(&mut blend,m,m.label());}
                });
                if blend!=c.blend{self.edit(&[Edit::SetBlend{id:c.id.clone(),blend}]);}
                let mut sampling=c.sampling;egui::ComboBox::from_id_salt("sampling").selected_text(sampling.label()).show_ui(ui,|ui|{for m in crate::raster::Sampling::ALL{ui.selectable_value(&mut sampling,m,m.label());}});
                if sampling!=c.sampling{self.edit(&[Edit::SetSampling{id:c.id.clone(),sampling}]);}
                let mut kind=c.mask.kind;let mut invert=c.mask.invert;egui::ComboBox::from_id_salt("mask-shape").selected_text(kind.label()).show_ui(ui,|ui|{for m in crate::raster::MaskKind::ALL{ui.selectable_value(&mut kind,m,m.label());}});
                ui.checkbox(&mut invert,"Invert mask");if kind!=c.mask.kind||invert!=c.mask.invert{self.edit(&[Edit::SetMask{id:c.id.clone(),kind,invert}]);}
                if self.p.assets[&c.asset].kind!=MediaKind::Audio {
                    if let Some(op)=surface::inspector(ui,&c,local){self.edit(&[op]);}
                }
                ui.separator();ui.heading("Animation presets");
                let previous=self.preset_id.clone();
                egui::ComboBox::from_id_salt("animation-preset").selected_text(self.presets.animations.get(&self.preset_id).map(|p|p.name.as_str()).unwrap_or("Select preset")).show_ui(ui,|ui|{
                    for (id,p) in &self.presets.animations{ui.selectable_value(&mut self.preset_id,id.clone(),format!("{} · {}",p.category,p.name));}
                });
                if previous!=self.preset_id{if let Some(p)=self.presets.animations.get(&self.preset_id){self.preset_ms=p.duration_ms;}}
                ui.add(egui::DragValue::new(&mut self.preset_ms).range(1..=600000).suffix(" ms"));
                egui::ComboBox::from_id_salt("preset-placement").selected_text(["Clip start","Playhead","Clip end"][self.preset_place as usize]).show_ui(ui,|ui|{for(i,n)in ["Clip start","Playhead","Clip end"].iter().enumerate(){ui.selectable_value(&mut self.preset_place,i as u8,*n);}});
                ui.checkbox(&mut self.preset_layer,"Independent motion layer");
                if self.preset_layer{ui.add(egui::Slider::new(&mut self.preset_weight,0.0..=1.0).text("Layer weight"));ui.checkbox(&mut self.preset_hold_before,"Hold before window");ui.checkbox(&mut self.preset_hold_after,"Hold after window");}else{ui.checkbox(&mut self.preset_replace,"Replace existing base keys");}
                let local=(self.p.fps.frame_tick(self.frame).unwrap_or(c.start)-c.start).clamp(0,c.duration);
                if ui.button("Apply animation").clicked(){let length=i64::from(self.preset_ms)*240;let offset=match self.preset_place{1=>local,2=>c.duration-length,_=>0};let ops=if self.preset_layer{
                    let groups=c.motion_layers();let id=(1..).map(|i|format!("motion-{i}")).find(|id|!groups.iter().any(|g|&g.id==id)).unwrap();
                    let name=self.presets.animations.get(&self.preset_id).map(|p|p.name.clone()).unwrap_or_else(||self.preset_id.clone());
                    self.presets.layer_edits(&self.p,&c.id,&self.preset_id,&id,offset,length,crate::animation::LayerSettings{name,enabled:true,weight:self.preset_weight,hold_before:self.preset_hold_before,hold_after:self.preset_hold_after})
                }else{self.presets.edits(&self.p,&c.id,&self.preset_id,offset,length,self.preset_replace)};
                match ops{Ok(ops)=>self.edit(&ops),Err(e)=>self.status=e.to_string()}}
                ui.separator();ui.heading("Motion stack presets");
                let previous_stack=self.stack_id.clone();
                egui::ComboBox::from_id_salt("motion-stack-preset").selected_text(self.presets.stacks.get(&self.stack_id).map(|s|s.name.as_str()).unwrap_or("Select stack")).show_ui(ui,|ui|{
                    for (id,s) in &self.presets.stacks{ui.selectable_value(&mut self.stack_id,id.clone(),format!("{} · {}",s.category,s.name));}
                });
                if previous_stack!=self.stack_id{if let Some(s)=self.presets.stacks.get(&self.stack_id){self.stack_ms=s.duration_ms;}}
                if let Some(s)=self.presets.stacks.get(&self.stack_id){ui.label(s.layers.iter().map(|l|l.settings.name.as_str()).collect::<Vec<_>>().join(" → "));}
                ui.checkbox(&mut self.stack_fit,"Fit stack to entire clip");if !self.stack_fit{ui.add(egui::DragValue::new(&mut self.stack_ms).range(1..=600000).suffix(" ms"));}
                if ui.button("Apply motion stack").clicked(){
                    let length=if self.stack_fit{c.duration}else{i64::from(self.stack_ms)*240};
                    let offset=if self.stack_fit{0}else{match self.preset_place{1=>local,2=>c.duration-length,_=>0}};
                    let groups=c.motion_layers();let prefix=(1..).map(|i|format!("stack-{i}")).find(|id|!groups.iter().any(|g|g.id.starts_with(&format!("{id}.")))).unwrap();
                    match self.presets.stack_edits(&self.p,&c.id,&self.stack_id,&prefix,offset,length){Ok(ops)=>self.edit(&ops),Err(e)=>self.status=e.to_string()}
                }
                ui.collapsing("Save motion stack as preset",|ui|{
                    ui.label("Unique ID");ui.text_edit_singleline(&mut self.stack_capture_id);ui.label("Name");ui.text_edit_singleline(&mut self.stack_capture_name);
                    if ui.button("Save preset").clicked(){
                        let result=(||->anyhow::Result<_>{
                            let pack=crate::presets::Catalog::capture_stack(&self.p,&c.id,&self.stack_capture_id,&self.stack_capture_name)?;
                            let mut next=self.presets.clone();next.merge(pack.clone())?;
                            let bytes=serde_json::to_vec_pretty(&pack)?;anyhow::ensure!(bytes.len()<=2*1024*1024,"Preset pack too large");
let path=store_pack(&self.stack_capture_id,&bytes)?;Ok((next,path))
                        })();
                        match result{Ok((next,path))=>{self.presets=next;self.stack_id=self.stack_capture_id.clone();self.status=format!("Saved {}",path.display());},Err(e)=>self.status=e.to_string()}
                    }
                });
                ui.separator();ui.heading("Motion layers");let groups=c.motion_layers();if groups.is_empty(){ui.label("No independent layers");}
                let order:Vec<String>=groups.iter().map(|g|g.id.clone()).collect();for (index,g) in groups.iter().enumerate(){ui.push_id(&g.id,|ui|{egui::CollapsingHeader::new(&g.settings.name).default_open(false).show(ui,|ui|{
                    ui.label(format!("{} properties",g.properties.len()));
                    ui.horizontal(|ui|{if ui.add_enabled(index>0,egui::Button::new("Earlier")).clicked(){let mut next=order.clone();next.swap(index,index-1);self.edit(&[Edit::ReorderMotionLayers{id:c.id.clone(),order:next}]);}if ui.add_enabled(index+1<order.len(),egui::Button::new("Later")).clicked(){let mut next=order.clone();next.swap(index,index+1);self.edit(&[Edit::ReorderMotionLayers{id:c.id.clone(),order:next}]);}});
                    widgets::layer_strip(ui,c.duration,g.start,g.end,g.settings.enabled,g.settings.weight);
                    let mut s=g.settings.clone();let mut changed=false;changed|=ui.checkbox(&mut s.enabled,"Enabled").changed();changed|=ui.add(egui::Slider::new(&mut s.weight,0.0..=1.0).text("Weight")).changed();changed|=ui.checkbox(&mut s.hold_before,"Hold before").changed();changed|=ui.checkbox(&mut s.hold_after,"Hold after").changed();
                    if changed{self.edit(&[Edit::SetMotionLayer{id:c.id.clone(),layer_id:g.id.clone(),settings:s}]);}
                    let mut start=seconds(g.start);let mut end=seconds(g.end);let time_changed=ui.add(egui::DragValue::new(&mut start).speed(0.01).suffix(" s start")).changed()|ui.add(egui::DragValue::new(&mut end).speed(0.01).suffix(" s end")).changed();
                    if time_changed{self.edit(&[Edit::RetimeMotionLayer{id:c.id.clone(),layer_id:g.id.clone(),start:(start*240000.0).round() as i64,end:(end*240000.0).round() as i64}]);}
                    if let Some(op)=widgets::layer_tracks(ui,&c,g,local,&self.presets){self.edit(&[op]);}
                    if ui.button("Remove layer").clicked(){self.edit(&[Edit::RemoveMotionLayer{id:c.id.clone(),layer_id:g.id.clone()}]);}
                });});}
                if ui.button("Refresh presets").clicked(){match preset_catalog(){Ok(p)=>{self.presets=p;self.status="Preset library refreshed".into()},Err(e)=>self.status=e.to_string()}}
                ui.separator();ui.heading("Curve editor");
                use crate::{Property,animation::{Easing,Keyframe}};
                egui::ComboBox::from_id_salt("curve-property").selected_text(format!("{:?}",self.curve_property)).show_ui(ui,|ui|{for p in Property::ALL{ui.selectable_value(&mut self.curve_property,p,format!("{p:?}"));}});
                egui::ComboBox::from_id_salt("curve-easing").selected_text(self.presets.easings.get(&self.curve_ease).map(|e|e.name.as_str()).unwrap_or("Custom Bézier")).show_ui(ui,|ui|{for(id,e)in &self.presets.easings{ui.selectable_value(&mut self.curve_ease,id.clone(),&e.name);}ui.selectable_value(&mut self.curve_ease,"custom".into(),"Custom Bézier");ui.selectable_value(&mut self.curve_ease,"temporal".into(),"Custom temporal handles");ui.selectable_value(&mut self.curve_ease,"physical".into(),"Custom physical spring");});
                if self.curve_ease=="custom"{for(i,name)in ["X1","Y1","X2","Y2"].iter().enumerate(){ui.add(egui::Slider::new(&mut self.custom_bezier[i],if i%2==0{0.0..=1.0}else{-2.0..=3.0}).text(*name));}}
                let [x1,y1,x2,y2]=self.custom_bezier;
                if self.curve_ease=="temporal"{
                    for (i,name) in ["Outgoing influence %","Incoming influence %"].iter().enumerate(){let mut pct=self.custom_temporal[i]*100.0;if ui.add(egui::Slider::new(&mut pct,0.1..=100.0).text(*name)).changed(){self.custom_temporal[i]=pct/100.0;}}
                    ui.add(egui::DragValue::new(&mut self.custom_temporal[2]).range(-16.0..=16.0).speed(0.05).prefix("Outgoing velocity "));
                    ui.add(egui::DragValue::new(&mut self.custom_temporal[3]).range(-16.0..=16.0).speed(0.05).prefix("Incoming velocity "));
                }
                if self.curve_ease=="physical"{
                    ui.add(egui::Slider::new(&mut self.custom_spring[0],0.05..=2.0).text("Damping ratio"));
                    ui.add(egui::Slider::new(&mut self.custom_spring[1],0.25..=8.0).text("Natural cycles"));
                }
                let [a,b,v0,v1]=self.custom_temporal;let [z,cycles]=self.custom_spring;
                let easing=match self.curve_ease.as_str(){"temporal"=>Easing::TemporalBezier{outgoing_influence:a,incoming_influence:b,outgoing_velocity:v0,incoming_velocity:v1},"physical"=>Easing::DampedSpring{damping_ratio:z,cycles},_=>self.presets.easings.get(&self.curve_ease).map(|e|e.easing).unwrap_or(Easing::CubicBezier{x1,y1,x2,y2})};
                if ui.button("Edit selected curve parameters").clicked(){match easing{
                    Easing::TemporalBezier{outgoing_influence,incoming_influence,outgoing_velocity,incoming_velocity}=>{self.custom_temporal=[outgoing_influence,incoming_influence,outgoing_velocity,incoming_velocity];self.curve_ease="temporal".into();}
                    Easing::DampedSpring{damping_ratio,cycles}=>{self.custom_spring=[damping_ratio,cycles];self.curve_ease="physical".into();}
                    Easing::CubicBezier{x1,y1,x2,y2}=>{self.custom_bezier=[x1,y1,x2,y2];self.curve_ease="custom".into();}
                    _=>self.status="Choose a custom temporal, physical spring or Bézier curve".into(),
                }}
                ui.checkbox(&mut self.speed_graph,"Speed graph (normalized velocity)");
                let speed=easing.speed_samples(100);
                let peak=speed.iter().enumerate().max_by(|a,b|a.1.total_cmp(b.1)).map(|(i,v)|(i,*v)).unwrap_or((0,0.0));
                ui.label(format!("Peak {:.2}× at {}% · {:.0}% halfway",peak.1,peak.0,100.0*easing.sample(0.5)));
                let samples:Vec<_>=if self.speed_graph{speed}else{(0..=100).map(|i|easing.sample(i as f64/100.0)).collect()};
                let low=samples.iter().fold(if self.speed_graph{-0.1_f64}else{-0.15_f64},|a,&b|a.min(b));let high=samples.iter().fold(1.15_f64,|a,&b|a.max(b))*if self.speed_graph{1.1}else{1.0};
                let (r,_)=ui.allocate_exact_size(egui::vec2(ui.available_width().max(50.0),95.0),egui::Sense::hover());
                let paint=ui.painter();paint.rect_filled(r,4.0,Color32::from_gray(25));
                let points=samples.iter().enumerate().map(|(i,&v)|egui::pos2(r.left()+r.width()*i as f32/(samples.len()-1).max(1) as f32,r.bottom()-r.height()*((v-low)/(high-low)) as f32)).collect();
                paint.add(egui::Shape::line(points,egui::Stroke::new(2.0_f32,Color32::from_rgb(110,180,255))));
                ui.label("Property over time");if let Some(op)=widgets::value_graph(ui,&c,self.curve_property,local){self.edit(&[op]);}
                let mut value=self.curve_property.get(&c).base_sample(local);
                // Dragging creates or updates a key, while preserving other properties.
                if ui.add(egui::DragValue::new(&mut value).speed(0.02)).changed(){self.edit(&[Edit::SetKeyframe{id:c.id.clone(),property:self.curve_property,key:Keyframe{tick:local,value,easing}}]);}
                if ui.button("Set key at playhead").clicked(){self.edit(&[Edit::SetKeyframe{id:c.id.clone(),property:self.curve_property,key:Keyframe{tick:local,value,easing}}]);}
                if ui.button("Remove key at playhead").clicked(){self.edit(&[Edit::RemoveKeyframe{id:c.id.clone(),property:self.curve_property,tick:local}]);}
                if ui.add_enabled(local>0&&local<c.duration,egui::Button::new("Split at playhead")).clicked(){self.action(&c.id,editor_interface::Action::Split{new_id:self.unique("clip"),frame:self.frame});}
                if ui.button("Duplicate on new track").clicked(){self.action(&c.id,editor_interface::Action::Duplicate{new_id:self.unique("clip")});}
                if ui.button("Remove clip").clicked(){self.action(&c.id,editor_interface::Action::Remove);}});
            }else{ui.add_space(48.);ui.vertical_centered(|ui|{ui.heading("Select a clip");ui.weak("Choose a clip in the timeline to edit its properties.");});}
            }else{ui.separator();ui.heading("Caption fonts");
            ui.label(format!("{} fonts available",self.fonts.len()));
            let mut caps=self.p.captions.clone();
            for (id,link) in &self.p.caption_links{if !caps.iter().any(|c|&c.id==id){caps.push(link.source.clone());}}
            for cap in caps{
                ui.label(&cap.id);
                let mut selected=cap.font_id.clone();
                let label=self.fonts.iter().find(|f|Some(&f.id)==selected.as_ref()).map(|f|format!("{} {}",f.family,f.style)).unwrap_or_else(||if selected.is_some(){"Missing font".into()}else{"Default".into()});
                ui.add_enabled_ui(idle,|ui|{egui::ComboBox::from_id_salt(("caption-font",&cap.id)).selected_text(label).show_ui(ui,|ui|{
                    for f in &self.fonts{ui.selectable_value(&mut selected,Some(f.id.clone()),format!("{} {}",f.family,f.style));}
                });});
                if selected!=cap.font_id{if let Some(font_id)=selected{self.edit(&[Edit::SetCaptionFont{id:cap.id.clone(),font_id}]);}}
                let mut style=cap.style.clone();let mut changed=false;
                ui.add_enabled_ui(idle,|ui|{changed|=ui.add(egui::Slider::new(&mut style.size_ratio,0.01..=0.15).text("Font size")).changed();changed|=ui.add(egui::Slider::new(&mut style.word_pop,0.0..=0.5).text("Word pop")).changed();changed|=ui.add(egui::Slider::new(&mut style.outline_em,0.0..=0.30).text("Outline")).changed();changed|=ui.add(egui::Slider::new(&mut style.shadow_opacity,0..=255).text("Shadow")).changed();changed|=ui.add(egui::Slider::new(&mut style.offset_x,-1.0..=1.0).text("Horizontal position")).changed();changed|=ui.add(egui::Slider::new(&mut style.offset_y,-1.0..=1.0).text("Vertical position")).changed();changed|=ui.add(egui::Slider::new(&mut style.pop_ticks,1..=240000).text("Pop duration ticks")).changed();ui.horizontal(|ui|{ui.label("Fill");changed|=ui.color_edit_button_srgb(&mut style.fill).changed();ui.label("Highlight");changed|=ui.color_edit_button_srgb(&mut style.highlight).changed();});});
                ui.add_enabled_ui(idle,|ui|{
                    ui.horizontal(|ui|{ui.label("Word animation");egui::ComboBox::from_id_salt(("caption-pulse",&cap.id)).selected_text(style.pop_mode.label()).show_ui(ui,|ui|{for mode in crate::CaptionPop::ALL{changed|=ui.selectable_value(&mut style.pop_mode,mode,mode.label()).changed();}});});
                    ui.horizontal(|ui|{ui.label("Outline");changed|=ui.color_edit_button_srgb(&mut style.outline).changed();ui.label("Shadow");changed|=ui.color_edit_button_srgb(&mut style.shadow).changed();});
                    changed|=ui.add(egui::Slider::new(&mut style.shadow_x_em,-0.5..=0.5).text("Shadow X")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.shadow_y_em,-0.5..=0.5).text("Shadow Y")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.shadow_blur_em,0.0..=0.5).text("Shadow softness")).changed();
                    ui.horizontal(|ui|{ui.label("Glow");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.glow).changed();});
                    changed|=ui.add(egui::Slider::new(&mut style.glow_blur_em,0.0..=0.5).text("Glow softness")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.glow_strength,0..=400).text("Glow strength %")).changed();
                    ui.collapsing("Neon layers",|ui|{
                        ui.horizontal(|ui|{ui.label("Tight halo");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.core_glow).changed();});
                        changed|=ui.add(egui::Slider::new(&mut style.core_glow_blur_em,0.0..=0.25).text("Tight halo softness")).changed();
                        changed|=ui.add(egui::Slider::new(&mut style.core_glow_strength,0..=400).text("Tight halo strength %")).changed();
                        changed|=ui.add(egui::Slider::new(&mut style.active_glow_boost,0..=200).text("Spoken-word glow boost %")).changed();
                        changed|=ui.add(egui::Slider::new(&mut style.glow_flicker,0.0..=0.5).text("Neon flicker amount")).changed();
                        changed|=ui.add(egui::Slider::new(&mut style.spill_strength,0..=200).text("Light spill %")).changed();
                        changed|=ui.add(egui::Slider::new(&mut style.spill_blur_em,0.0..=0.5).text("Light spill softness")).changed();
                        ui.label("Zero opacity disables a layer; zero flicker keeps the glow steady. Light spill uses linear-light addition.");
                    });
                    ui.collapsing("Keyword colors",|ui|{
                        let words=self.p.caption_links.get(&cap.id).map(|l|&l.source.words).unwrap_or(&cap.words);
                        for token in words.iter().map(|w|w.text.as_str()).collect::<std::collections::BTreeSet<_>>(){
                            ui.push_id(token,|ui|{ui.horizontal(|ui|{
                                ui.label(token);let mut color=style.word_colors.get(token).copied().unwrap_or(style.fill);
                                if ui.color_edit_button_srgb(&mut color).changed(){style.word_colors.insert(token.into(),color);changed=true;}
                                if ui.button("Reset").clicked(){changed|=style.word_colors.remove(token).is_some();}
                            });});
                        }
                    });
                    changed|=ui.add(egui::Slider::new(&mut style.tracking_em,-0.1..=0.5).text("Letter spacing (em)")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.word_spacing_em,0.0..=1.0).text("Word spacing (em)")).changed();
                    changed|=ui.checkbox(&mut style.auto_fit,"Auto fit").changed();
                    changed|=ui.checkbox(&mut style.center_lines,"Center each line").changed();
                    changed|=ui.add(egui::Slider::new(&mut style.max_lines,0..=8).text("Maximum lines (0 = unlimited)")).changed();
                    ui.horizontal(|ui|{ui.label("Active word background");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.active_background).changed();});
                    changed|=ui.add(egui::Slider::new(&mut style.background_pad_em,0.0..=0.5).text("Pill padding")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.background_radius_em,0.0..=0.5).text("Pill radius")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.enter_ticks,0..=240000).text("Entrance ticks")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.exit_ticks,0..=240000).text("Exit ticks")).changed();
                    changed|=ui.add(egui::Slider::new(&mut style.transition_slide_em,-1.0..=1.0).text("Transition slide (em)")).changed();
                });
                if changed{self.edit(&[Edit::SetCaptionStyle{id:cap.id.clone(),style:style.clone()}]);}
                ui.add_enabled_ui(idle,|ui|{
                    ui.collapsing("Caption presets",|ui|{
                        for preset in crate::CaptionPreset::ALL{ui.horizontal(|ui|{
                            if ui.button(preset.label()).clicked(){self.edit(&[Edit::ApplyCaptionPreset{preset,id:Some(cap.id.clone())}]);}
                            if ui.button("All").on_hover_text("Apply preset to all captions").clicked(){self.edit(&[Edit::ApplyCaptionPreset{preset,id:None}]);}
                        });}
                    });
                });
                if ui.add_enabled(idle,egui::Button::new("Apply style to all captions")).clicked(){self.edit(&[Edit::SetAllCaptionStyles{style}]);}
                if ui.add_enabled(idle,egui::Button::new("Remove caption")).clicked(){self.edit(&[Edit::RemoveCaption{id:cap.id}]);}
            }
            }
            });
        });
        self.program(ctx, idle, max);
        if previous_mode != self.acceleration {
            self.stop_playback();
            self.requested = None;
            self.displayed = None;
            self.texture = None;
        }
        #[cfg(target_arch = "wasm32")]
        self.sync_browser();
        if self.p.clips.is_empty() && self.p.captions.is_empty() {
            self.texture=None;
            self.last_image=None;
            self.scope_texture=None;
        }
        if self.paint.is_none()
            && (!self.p.clips.is_empty() || !self.p.captions.is_empty())
            && self.timeline_drag.is_none()
            && self.pending.is_none()
            && self.requested != Some(self.frame)
        {
            self.launch(ctx, true, false);
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> eframe::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("project.json"));
    let editor = match Editor::new(path) {
        Ok(e) => e,
        Err(e) => {
            rfd::MessageDialog::new()
                .set_title("Could not open the editor")
                .set_description(format!("{e:#}"))
                .show();
            std::process::exit(1)
        }
    };
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1380.0, 850.0])
            .with_min_inner_size([1040.0, 660.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Video Editor",
        options,
        Box::new(move |cc| {
            widgets::theme(&cc.egui_ctx);
            Ok(Box::new(editor))
        }),
    )
}
