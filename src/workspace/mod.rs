//! The application, including the actual widgets, compiles for both targets.
mod bin;
#[cfg(target_arch = "wasm32")]
mod browser;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod paint;
mod panels;
mod performance;
mod source;
mod surface;
mod templates;
mod waveform;
mod widgets;
use crate::compositor::Acceleration;
use crate::{seconds, Clip, Edit, MediaKind, Project, Rate, TICKS_PER_SECOND};
#[cfg(target_arch = "wasm32")]
use browser::*;
mod design;
mod field;
mod form;
mod timeline;
mod view;
#[cfg(not(target_arch = "wasm32"))]
pub use view::run;
use view::{Texture, Wake};

#[cfg(not(target_arch = "wasm32"))]
use native::*;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Edit,
    Create,
    Color,
}

enum Preview {
    Pixels(image::RgbaImage),
    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
    Device(
        std::sync::Arc<gpui_renderer_wgpu::resident::Frame>,
        std::sync::Weak<wgpu::Device>,
    ),
}
enum Job {
    Preview(u64, Result<Preview, String>, Option<std::time::Duration>),
    Export(Result<(), String>),
}
struct Editor {
    paint: Option<paint::Studio>,
    monitor: Option<source::Monitor>,
    trim_mode: crate::assembly::Trim,
    #[cfg(feature = "native-media")]
    source_cache: Option<crate::playback::Prepared>,
    revision: u64,
    scrub_revision: Option<u64>,
    #[cfg(target_arch = "wasm32")]
    host: BrowserHost,
    scope_mode: crate::scopes::Scope,
    scope_texture: Option<Texture>,
    last_image: Option<image::RgbaImage>,
    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
    preview_device: std::sync::Weak<wgpu::Device>,
    device_preview: bool,
    page: Page,
    create_tab: u8,
    media_tab: u8,
    inspector_tab: u8,
    template: crate::templates::SubjectSwitch,
    bin: bin::Bin,
    waves: waveform::Cache,
    media_search: String,
    timeline_zoom: f32,
    timeline_pan: f32,
    last_head: u64,
    timeline_snap: bool,
    transition: std::collections::HashMap<String, (usize, u64, f64)>,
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
    quality: performance::Quality,
    cache: performance::Cache,
    prefetch: bool,
    cached: bool,
    playback_end: Option<u64>,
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
    texture: Option<Texture>,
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
            monitor: None,
            trim_mode: Default::default(),
            #[cfg(feature = "native-media")]
            source_cache: None,
            revision: 0,
            scrub_revision: None,
            #[cfg(target_arch = "wasm32")]
            host: Default::default(),
            scope_mode: Default::default(),
            scope_texture: None,
            last_image: None,
            #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
            preview_device: Default::default(),
            device_preview: false,
            page: Page::Edit,
            create_tab: 0,
            media_tab: 0,
            inspector_tab: 0,
            template: crate::templates::SubjectSwitch {
                overlap_ticks: 256000,
                ..Default::default()
            },
            bin: Default::default(),
            waves: Default::default(),
            media_search: String::new(),
            timeline_zoom: 1.0,
            timeline_pan: 0.,
            last_head: 0,
            timeline_snap: true,
            transition: Default::default(),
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
            cache: Default::default(),
            prefetch: false,
            cached: false,
            playback_end: None,
            metrics: Default::default(),
            quality: Default::default(),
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
        for (id, asset) in &self.p.assets {
            if p.assets.get(id).is_none_or(|other| {
                asset.path != other.path
                    || asset.duration != other.duration
                    || asset.has_audio != other.has_audio
            }) {
                self.bin.invalidate(id);
                self.waves.invalidate(id);
            }
        }
        self.invalidate_audio();
        self.frame = self.p.fps.convert_frame(self.frame, p.fps);
        let current = std::mem::replace(&mut self.p, p);
        if redo {
            self.undo.push(current);
        } else {
            self.redo.push(current);
        }
        self.texture = None;
        self.clear_previews();
    }
    fn edit(&mut self, ops: &[Edit]) {
        let metadata_only = ops
            .iter()
            .all(|op| matches!(op, Edit::SetMarkers { .. } | Edit::SetTimelineRange { .. }));
        match self.p.apply_with_history(ops) {
            Ok(before) => {
                for op in ops {
                    if let Edit::RelinkAsset { id, .. } = op {
                        self.bin.invalidate(id);
                        self.waves.invalidate(id);
                        if self.monitor.as_ref().is_some_and(|m| &m.id == id) {
                            self.monitor = None;
                            self.clear_source_cache();
                        }
                    }
                }
                self.frame = before.fps.convert_frame(self.frame, self.p.fps);
                let merged = self
                    .scrub_revision
                    .is_some_and(|first| self.revision > first);
                self.revision += 1;
                if !merged {
                    self.undo.push(before);
                }
                if self.undo.len() > 64 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                // Reuse only a renderer that already matched the pre-edit project.
                #[cfg(feature = "native-media")]
                if metadata_only {
                    if let Some((revision, _)) = &mut self.preview_key {
                        if *revision == self.revision - 1 {
                            *revision = self.revision;
                        }
                    }
                }
                if !metadata_only {
                    self.invalidate_audio();
                    self.clear_previews();
                }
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
        self.playback_end = None;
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
    fn transport_frame(&self) -> u64 {
        self.monitor.as_ref().map_or(self.frame, |m| m.frame)
    }
    fn set_transport_frame(&mut self, f: u64) {
        if let Some(m) = &mut self.monitor {
            m.frame = f.min(m.last)
        } else {
            self.frame = f
        }
    }
    fn clear_source_cache(&mut self) {
        #[cfg(feature = "native-media")]
        {
            self.source_cache = None;
        }
    }
    fn start_playback(&mut self) {
        self.cache.warm = None;
        #[cfg(feature = "native-media")]
        if let Some(m) = &self.monitor {
            let asset = &self.p.assets[&m.id];
            if self.audio_enabled && (asset.has_audio || asset.kind == MediaKind::Audio) {
                if let Some(pcm) = self.source_cache.clone() {
                    self.start_audio_device(pcm);
                } else {
                    let mut take =
                        Project::new(self.p.width, self.p.height, self.p.fps, asset.duration);
                    take.assets.insert(m.id.clone(), asset.clone());
                    take.clips.push(Clip::new(
                        "take".into(),
                        m.id.clone(),
                        0,
                        0,
                        asset.duration,
                        0,
                    ));
                    self.audio_prepare =
                        Some(crate::playback::Preparation::start(take, self.path.clone()));
                    self.status = "Preparing source audio…".into();
                }
                return;
            }
        }
        #[cfg(feature = "native-media")]
        if self.monitor.is_none() && self.audio_enabled && crate::playback::has_audio(&self.p) {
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
        self.playing = Some((web_time::Instant::now(), self.transport_frame()));
    }
    #[cfg(feature = "native-media")]
    fn start_audio_device(&mut self, pcm: crate::playback::Prepared) {
        let result = (|| -> anyhow::Result<_> {
            let tick = self.p.fps.frame_tick(self.transport_frame())?;
            let start = crate::audio::sample_ceil(tick)?;
            let end = self
                .playback_end
                .map(|f| self.p.fps.frame_tick(f).and_then(crate::audio::sample_ceil))
                .transpose()?;
            crate::playback::Playback::interval(pcm, start, end)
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

impl Editor {
    fn tick(&mut self, ctx: &Wake) {
        self.metrics.update(self.is_playing());
        let done = self.pending.as_ref().and_then(|r| match r.try_recv() {
            Ok(v) => Some(v),
            Err(mpsc::TryRecvError::Disconnected) => {
                Some(Job::Export(Err("Worker disconnected".into())))
            }
            _ => None,
        });
        if let Some(job) = done {
            let prefetch = std::mem::take(&mut self.prefetch);
            self.pending = None;
            self.exporting = false;
            if let Job::Preview(_, _, Some(elapsed)) = &job {
                self.metrics.worker(*elapsed);
            }
            match job {
                Job::Preview(frame, _, _) if self.requested != Some(frame) => {
                    // The user edited the project while this request was in flight.
                    // Never publish either a stale image or its error.
                    #[cfg(feature = "native-media")]
                    {
                        self.preview_key = None;
                    }
                }
                Job::Preview(frame, Ok(preview), _) if prefetch => {
                    self.requested = self.displayed;
                    if self.cache.warm.is_some() && self.media_tab != 3 {
                        let (image, device) = match preview {
                            Preview::Pixels(pixels) => (view::texture(pixels, ctx), false),
                            #[cfg(all(
                                feature = "native-media",
                                feature = "gpu",
                                target_os = "linux"
                            ))]
                            Preview::Device(frame, device) => {
                                self.preview_device = device;
                                if !self.current_device() {
                                    self.clear_previews();
                                    return;
                                }
                                (view::device_texture(frame, ctx), true)
                            }
                        };
                        self.cache.put(frame, image, device, self.cache_capacity());
                    }
                }
                Job::Preview(frame, Ok(_), _) if !self.is_playing() && frame != self.frame => {
                    self.requested = None;
                }
                Job::Preview(frame, Ok(img), _) => {
                    self.metrics.accept(self.is_playing());
                    self.displayed = Some(frame);
                    self.cached = false;

                    self.scope_texture = None;
                    match img {
                        Preview::Pixels(pixels) => {
                            if self.media_tab == 3 {
                                self.texture = Some(view::texture(pixels.clone(), ctx));
                                self.last_image = Some(pixels);
                            } else {
                                self.texture = Some(view::texture(pixels, ctx));
                                self.last_image = None;
                            }
                            self.device_preview = false;
                        }
                        #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
                        Preview::Device(frame, device) => {
                            self.preview_device = device;
                            if self.media_tab == 3 || !self.current_device() {
                                self.requested = None;
                                self.displayed = None;
                                self.device_preview = false;
                            } else {
                                self.texture = Some(view::device_texture(frame, ctx));
                                self.last_image = None;
                                self.device_preview = true;
                            }
                        }
                    }
                    if self.media_tab != 3
                        && self.displayed == Some(frame)
                        && self.cache.warm.is_none()
                    {
                        if let Some(tex) = &self.texture {
                            self.cache.put(
                                frame,
                                tex.clone(),
                                self.device_preview,
                                self.cache_capacity(),
                            );
                        }
                    }
                }
                Job::Export(Ok(())) => self.status = "Export complete".into(),
                Job::Preview(_, Err(e), _) | Job::Export(Err(e)) => {
                    #[cfg(feature = "native-media")]
                    {
                        self.preview_key = None;
                    }
                    self.cache.warm = None;
                    self.status = e;
                    self.stop_playback();
                }
            }
        }

        if self.paint.is_some() {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        self.poll_browser(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.poll_files(ctx);
        self.update_waveforms(ctx);
        // An export owns the output. A replaceable preview never owns the editor.
        let duration = self
            .monitor
            .as_ref()
            .map_or(self.p.duration, |m| self.p.assets[&m.id].duration);
        let max = ((i128::from(duration) * i128::from(self.p.fps.num) - 1)
            / (i128::from(TICKS_PER_SECOND) * i128::from(self.p.fps.den)))
        .min(i128::from(u64::MAX)) as u64;
        #[cfg(feature = "native-media")]
        {
            if let Some(result) = self.audio_prepare.as_ref().and_then(|p| p.poll()) {
                self.audio_prepare = None;
                match result {
                    Ok(pcm) => {
                        if self.monitor.is_some() {
                            self.source_cache = Some(pcm.clone())
                        } else {
                            self.audio_cache = Some(pcm.clone());
                        }
                        self.start_audio_device(pcm);
                    }
                    Err(e) => self.status = e,
                }
            }

            if let Some(play) = &self.audio_playback {
                let sample = play.sample();
                let frames = u128::from(sample) * u128::from(self.p.fps.num)
                    / (48000u128 * u128::from(self.p.fps.den));
                let pos = (frames.min(u128::from(max))) as u64;
                let failed = play.failed();
                let ended = play.ended();
                self.set_transport_frame(pos);
                if failed || ended {
                    let playback_end = self.playback_end;
                    self.stop_playback();
                    if failed {
                        self.status = "Audio device disconnected or failed".into();
                    } else {
                        self.set_transport_frame(
                            playback_end.map_or(max, |v| v.saturating_sub(1)).min(max),
                        );
                    }
                }
            }
        }
        if let Some((start, base)) = self.playing {
            let elapsed =
                start.elapsed().as_secs_f64() * self.p.fps.num as f64 / self.p.fps.den as f64;
            self.set_transport_frame(base.saturating_add(elapsed.floor() as u64).min(max));
            if self.transport_frame() == max {
                self.playing = None;
                if self.playback_end.is_some_and(|end| end > max) {
                    self.playback_end = None;
                }
            }
        }

        if let Some(end) = self.playback_end {
            if self.transport_frame() >= end {
                self.stop_playback();
                self.set_transport_frame(end.saturating_sub(1));
            }
        }
        self.set_transport_frame(self.transport_frame().min(max));
        if self.monitor.is_none()
            && self.paint.is_none()
            && self.media_tab != 3
            && self.pending.is_none()
            && self.requested != Some(self.frame)
        {
            if let Some((tex, device)) = self.cache.get(self.frame) {
                self.metrics.request();
                self.metrics.accept(self.is_playing());
                if tracing() {
                    self.metrics.hit();
                }
                self.texture = Some(tex);
                self.device_preview = device;
                self.scope_texture = None;
                self.last_image = None;
                self.cached = true;
                self.displayed = Some(self.frame);
                self.requested = Some(self.frame);
            }
        }
    }
    fn preview(&mut self, ctx: &Wake) {
        #[cfg(target_arch = "wasm32")]
        self.sync_browser();
        if self.p.clips.is_empty() && self.p.captions.is_empty() {
            self.texture = None;
            self.last_image = None;
            self.device_preview = false;
            self.scope_texture = None;
        }
        if self.paint.is_none()
            && self.monitor.is_none()
            && (!self.p.clips.is_empty() || !self.p.captions.is_empty())
            && self.pending.is_none()
            && self.requested != Some(self.frame)
        {
            self.launch(ctx, Some(self.frame), false);
        } else if self.pending.is_none()
            && self.monitor.is_none()
            && self.paint.is_none()
            && self.media_tab != 3
            && !self.is_playing()
        {
            self.cache_next(ctx);
        }
    }
}
impl Editor {
    fn navigate(&mut self, cmd: &str) {
        match cmd {
            "page-edit" => self.page = Page::Edit,
            "page-create" => self.page = Page::Create,
            "page-color" => self.page = Page::Color,
            "generator" => self.create_tab = 0,
            "templates" => self.create_tab = 1,
            "clip" => self.inspector_tab = 0,
            "captions" => self.inspector_tab = 1,
            "media" | "create" | "project" | "scopes" => {
                if (cmd == "scopes") != (self.media_tab == 3) {
                    self.clear_previews();
                }
                self.media_tab = match cmd {
                    "media" => 0,
                    "create" => 1,
                    "project" => 2,
                    _ => 3,
                };
            }
            _ => unreachable!("Unknown navigation command"),
        }
    }
    fn generator_controls(&mut self, ui: &mut form::Form, idle: bool) {
        form::CollapsingHeader::new("Generated media")
            .default_open(true)
            .show(ui, |ui| {
                use crate::generator::{FillKind, Shape};
                let mut text = self.generator.title.is_some();
                if ui.checkbox(&mut text, "Text / title").changed() {
                    if text {
                        let mut title = crate::title::Title::default();
                        if let Some(f) = self.fonts.first() {
                            title.font_id = f.id.clone();
                        }
                        self.generator.title = Some(title);
                        self.generator.width = 1280;
                        self.generator.height = 360;
                    } else {
                        self.generator.title = None;
                    }
                }
                if self.generator.title.is_some() {
                    widgets::title_controls(ui, &mut self.generator, &self.fonts, &self.presets);
                } else {
                    form::ComboBox::from_id_salt("generate-shape")
                        .selected_text(self.generator.shape.label())
                        .show_ui(ui, |ui| {
                            for s in Shape::ALL {
                                ui.selectable_value(&mut self.generator.shape, s, s.label());
                            }
                        });
                    form::ComboBox::from_id_salt("generate-fill")
                        .selected_text(self.generator.fill.label())
                        .show_ui(ui, |ui| {
                            for f in FillKind::ALL {
                                ui.selectable_value(&mut self.generator.fill, f, f.label());
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.label("Width");
                        ui.add(form::DragValue::new(&mut self.generator.width).range(1..=4096));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Height");
                        ui.add(form::DragValue::new(&mut self.generator.height).range(1..=4096));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Color A");
                        ui.color_edit_button_srgba_unmultiplied(&mut self.generator.color_a);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Color B");
                        ui.color_edit_button_srgba_unmultiplied(&mut self.generator.color_b);
                    });
                    ui.add(
                        form::Slider::new(&mut self.generator.radius.default, 0.0..=0.5)
                            .text("Corner radius"),
                    );
                    ui.add(
                        form::Slider::new(&mut self.generator.angle.default, -180.0..=180.0)
                            .text("Gradient angle"),
                    );
                    ui.add(
                        form::Slider::new(&mut self.generator.ring_width.default, 0.0..=0.5)
                            .text("Ring width"),
                    );
                }
                if ui
                    .add_enabled(
                        idle,
                        form::Button::new(if text {
                            "Create title asset"
                        } else {
                            "Create generated asset"
                        }),
                    )
                    .clicked()
                {
                    match widgets::validate_generator(&self.generator) {
                        Ok(()) => {
                            let id = self.unique("generated");
                            let name = if let Some(t) = &self.generator.title {
                                format!(
                                    "Title: {}",
                                    t.text
                                        .replace('\n', " ")
                                        .chars()
                                        .take(72)
                                        .collect::<String>()
                                )
                            } else {
                                format!(
                                    "{} / {}",
                                    self.generator.shape.label(),
                                    self.generator.fill.label()
                                )
                            };
                            let asset = crate::Asset::generated(
                                name,
                                5 * TICKS_PER_SECOND,
                                self.generator.clone(),
                            );
                            self.edit(&[Edit::AddAsset { id, asset }]);
                        }
                        Err(e) => self.status = format!("{e:#}"),
                    }
                }
            });
    }
    fn grade(&mut self, ui: &mut form::Form, idle: bool) {
        let Some(clip) = self.p.clips.iter().find(|c| {
            Some(&c.id) == self.selected.as_ref()
                && c.includes_video()
                && self.p.assets[&c.asset].kind != MediaKind::Audio
        }) else {
            ui.label("Select a video, image or title on the timeline to adjust its color.");
            return;
        };
        ui.strong(&clip.id);
        if !idle || self.p.track_locked(clip.track) {
            ui.label("Color controls are unavailable during export or on locked tracks.");
            return;
        }
        let local = (self.p.fps.frame_tick(self.frame).unwrap_or(clip.start) - clip.start)
            .clamp(0, clip.duration - 1);
        let ops = widgets::properties(ui, clip, local, true, true, false);
        if !ops.is_empty() {
            self.edit(&ops);
        }
    }
    fn library(&mut self, ui: &mut form::Form, ctx: &Wake, idle: bool) {
        if self.media_tab == 3 {
            let old = self.scope_mode;
            form::ComboBox::from_id_salt("scope-mode")
                .selected_text(old.label())
                .show_ui(ui, |ui| {
                    for s in crate::scopes::Scope::ALL {
                        ui.selectable_value(&mut self.scope_mode, s, s.label());
                    }
                });
            if old != self.scope_mode {
                self.scope_texture = None;
            }
            if self.scope_texture.is_none() {
                if let Some(img) = &self.last_image {
                    self.scope_texture = widgets::scope_texture(ctx, self.scope_mode, img);
                }
            }
            if let Some(img) = &self.scope_texture {
                ui.picture(img.clone(), 168.);
            } else {
                ui.label("Render a frame to inspect its scopes.");
            }
            ui.label("SDR program output");
        } else if self.media_tab == 2 {
            ui.collapsing("Project format", |ui| {
                // Apply each atomic canvas change; invalid intermediate values are rejected.
                let (mut w, mut h, mut fps) = (self.p.width, self.p.height, self.p.fps);
                let mut changed = false;
                ui.add_enabled_ui(idle, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Width");
                        changed |= ui
                            .add(form::DragValue::new(&mut w).range(2..=16384).speed(2))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Height");
                        changed |= ui
                            .add(form::DragValue::new(&mut h).range(2..=16384).speed(2))
                            .changed();
                    });
                    let current = Rate::PRESETS
                        .iter()
                        .find(|(_, r)| *r == fps)
                        .map(|(name, _)| format!("{name} fps"))
                        .unwrap_or_else(|| format!("{}/{} fps", fps.num, fps.den));
                    form::ComboBox::from_id_salt("project-rate")
                        .selected_text(current)
                        .show_ui(ui, |ui| {
                            for &(name, rate) in Rate::PRESETS {
                                changed |= ui
                                    .selectable_value(&mut fps, rate, format!("{name} fps"))
                                    .changed();
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.label("FPS numerator");
                        changed |= ui
                            .add(form::DragValue::new(&mut fps.num).range(1..=240000))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("FPS denominator");
                        changed |= ui
                            .add(form::DragValue::new(&mut fps.den).range(1..=100000))
                            .changed();
                    });
                });
                if changed {
                    w = w.max(2) & !1;
                    h = h.max(2) & !1;
                    self.edit(&[Edit::SetCanvas {
                        width: w,
                        height: h,
                        fps,
                    }]);
                }
                if ui
                    .add_enabled(idle, form::Button::new("Fit duration to content"))
                    .clicked()
                {
                    self.edit(&[Edit::FitDurationToContent]);
                }
                let mut duration = seconds(self.p.duration);
                if ui
                    .add_enabled(
                        idle,
                        form::DragValue::new(&mut duration)
                            .range(0.01..=86400.0)
                            .speed(0.1)
                            .suffix(" s"),
                    )
                    .changed()
                {
                    self.edit(&[Edit::SetDuration {
                        duration: (duration * TICKS_PER_SECOND as f64).round() as i64,
                    }]);
                }
            });
            ui.collapsing("Timeline in/out", |ui| {
                let prior = self.p.timeline_range;
                let mut range = prior.unwrap_or(crate::TimelineRange {
                    start: 0,
                    end: self.p.duration,
                });
                ui.add_enabled_ui(idle, |ui| {
                    let mut start = seconds(range.start);
                    let mut end = seconds(range.end);
                    let a = ui
                        .add(
                            form::DragValue::new(&mut start)
                                .range(0.0..=seconds(self.p.duration))
                                .speed(0.01)
                                .prefix("In ")
                                .suffix(" s"),
                        )
                        .changed();
                    let b = ui
                        .add(
                            form::DragValue::new(&mut end)
                                .range(0.0..=seconds(self.p.duration))
                                .speed(0.01)
                                .prefix("Out ")
                                .suffix(" s"),
                        )
                        .changed();
                    if a || b {
                        range.start = (start * TICKS_PER_SECOND as f64).round() as i64;
                        range.end = (end * TICKS_PER_SECOND as f64).round() as i64;
                        self.edit(&[Edit::SetTimelineRange { range: Some(range) }]);
                    }
                    ui.horizontal(|ui| {
                        for (label, out) in [("Mark in", false), ("Mark out", true)] {
                            if ui.button(label).clicked() {
                                if let Ok(edit) =
                                    crate::timeline_tools::mark(&self.p, self.frame, out)
                                {
                                    self.edit(&[edit]);
                                }
                            }
                        }
                        if ui.button("Clear").clicked() {
                            self.edit(&[Edit::SetTimelineRange { range: None }]);
                        }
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
                            ui.add(form::DragValue::new(&mut rule.source_track).prefix("Narration track "));
                            ui.add(form::DragValue::new(&mut rule.target_track).prefix("Music track "));
                            ui.horizontal(|ui|{ui.selectable_value(&mut rule.source,crate::DuckSource::Words,"Linked words");ui.selectable_value(&mut rule.source,crate::DuckSource::Clips,"Whole clips");});
                            ui.add(form::Slider::new(&mut rule.reduction_db,0.0..=60.0).text("Reduction dB"));
                            for (name,ticks) in [("Attack",&mut rule.attack_ticks),("Hold",&mut rule.hold_ticks),("Release",&mut rule.release_ticks)]{
                                let mut ms=*ticks as f64/240.0;
                                if ui.add(form::DragValue::new(&mut ms).range(0.0..=5000.0).prefix(name).suffix(" ms")).changed(){*ticks=(ms*240.0).round() as i64;}
                            }
                            if ui.button("Remove rule").clicked(){remove=Some(i);}
                            ui.separator();
                        });
                    }
                    if ui.add_enabled(rules.len()<32,form::Button::new("Add ducking rule")).clicked(){
                        let target=(0..32).find(|t|!rules.iter().any(|r|r.target_track==*t)).unwrap_or(32);
                        rules.push(crate::DuckingRule{target_track:target,source_track:if target==1{0}else{1},..Default::default()});
                    }
                });
                if let Some(i)=remove{rules.remove(i);}
                if rules!=self.p.ducking{self.edit(&[Edit::SetDucking{rules}]);}
                ui.label("Linked word timings follow narration edits. Whole clip mode ducks during the entire clip.");
            });
            let effect_tracks: std::collections::BTreeSet<i32> = self
                .p
                .clips
                .iter()
                .map(|c| c.track)
                .chain(self.p.tracks.keys().copied())
                .chain(self.p.track_audio.keys().copied())
                .collect();
            let clip_targets: Vec<_> = self
                .p
                .clips
                .iter()
                .filter(|c| {
                    let a = &self.p.assets[&c.asset];
                    a.kind == MediaKind::Audio || a.has_audio
                })
                .map(|c| c.id.clone())
                .collect();
            for (target, clip_id) in std::iter::once((None, None))
                .chain(effect_tracks.into_iter().map(|t| (Some(t), None)))
                .chain(clip_targets.into_iter().map(|id| (None, Some(id))))
            {
                ui.push_id(("audio-effects", target, &clip_id), |ui| {
                    ui.collapsing(
                        if let Some(id) = &clip_id {
                            format!("Clip {id} audio effects")
                        } else {
                            target.map_or_else(
                                || "Master audio effects".to_owned(),
                                |t| format!("Track {t} audio effects"),
                            )
                        },
                        |ui| {
                            let original = if let Some(id) = &clip_id {
                                self.p
                                    .clips
                                    .iter()
                                    .find(|c| &c.id == id)
                                    .unwrap()
                                    .audio_effects
                                    .clone()
                            } else {
                                target.map_or_else(
                                    || self.p.master_audio.clone(),
                                    |t| self.p.track_audio.get(&t).cloned().unwrap_or_default(),
                                )
                            };
                            let locked = target.is_some_and(|t| self.p.track_locked(t))
                                || clip_id.as_ref().is_some_and(|id| {
                                    self.p
                                        .clips
                                        .iter()
                                        .find(|c| &c.id == id)
                                        .is_some_and(|c| self.p.track_locked(c.track))
                                });
                            let mut settings = original.clone();
                            let mut remove = None;
                            ui.add_enabled_ui(idle && !locked, |ui| {
                                ui.add(
                                    form::DragValue::new(&mut settings.filters.highpass_hz)
                                        .range(0.0..=20000.0)
                                        .prefix("High-pass ")
                                        .suffix(" Hz (0=bypass)"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut settings.filters.lowpass_hz)
                                        .range(0.0..=20000.0)
                                        .prefix("Low-pass ")
                                        .suffix(" Hz (0=bypass)"),
                                );
                                for (i, b) in settings.eq.iter_mut().enumerate() {
                                    ui.push_id(("master-eq", i), |ui| {
                                        ui.add(
                                            form::DragValue::new(&mut b.hz)
                                                .range(20.0..=20000.0)
                                                .suffix(" Hz"),
                                        );
                                        ui.add(
                                            form::DragValue::new(&mut b.q)
                                                .range(0.1..=12.0)
                                                .speed(0.1)
                                                .prefix("Q "),
                                        );
                                        ui.add(
                                            form::DragValue::new(&mut b.gain_db)
                                                .range(-24.0..=24.0)
                                                .speed(0.1)
                                                .suffix(" dB"),
                                        );
                                        if ui.button("Remove EQ band").clicked() {
                                            remove = Some(i);
                                        }
                                    });
                                }
                                if ui
                                    .add_enabled(
                                        settings.eq.len() < 8,
                                        form::Button::new("Add EQ band"),
                                    )
                                    .clicked()
                                {
                                    settings.eq.push(Default::default());
                                }
                                let g = &mut settings.gate;
                                ui.checkbox(&mut g.enabled, "Noise gate");
                                ui.add(
                                    form::DragValue::new(&mut g.threshold_db)
                                        .range(-100.0..=0.0)
                                        .prefix("Gate threshold ")
                                        .suffix(" dBFS"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut g.hysteresis_db)
                                        .range(0.0..=24.0)
                                        .prefix("Hysteresis ")
                                        .suffix(" dB"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut g.range_db)
                                        .range(0.0..=100.0)
                                        .prefix("Attenuation ")
                                        .suffix(" dB"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut g.attack_ms)
                                        .range(0.1..=500.0)
                                        .prefix("Gate attack ")
                                        .suffix(" ms"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut g.hold_ms)
                                        .range(0.0..=2000.0)
                                        .prefix("Gate hold ")
                                        .suffix(" ms"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut g.release_ms)
                                        .range(1.0..=5000.0)
                                        .prefix("Gate release ")
                                        .suffix(" ms"),
                                );
                                let d = &mut settings.deesser;
                                ui.checkbox(&mut d.enabled, "De-esser");
                                ui.add(
                                    form::DragValue::new(&mut d.hz)
                                        .range(2000.0..=16000.0)
                                        .prefix("Cutoff ")
                                        .suffix(" Hz"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut d.threshold_db)
                                        .range(-80.0..=0.0)
                                        .prefix("De-esser threshold ")
                                        .suffix(" dBFS"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut d.ratio)
                                        .range(1.0..=20.0)
                                        .speed(0.1)
                                        .prefix("De-esser ratio "),
                                );
                                ui.add(
                                    form::DragValue::new(&mut d.max_reduction_db)
                                        .range(0.0..=24.0)
                                        .prefix("Max reduction ")
                                        .suffix(" dB"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut d.attack_ms)
                                        .range(0.1..=500.0)
                                        .prefix("De-esser attack ")
                                        .suffix(" ms"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut d.release_ms)
                                        .range(1.0..=5000.0)
                                        .prefix("De-esser release ")
                                        .suffix(" ms"),
                                );
                                let c = &mut settings.compressor;
                                ui.checkbox(&mut c.enabled, "Compressor");
                                ui.add(
                                    form::DragValue::new(&mut c.threshold_db)
                                        .range(-80.0..=0.0)
                                        .prefix("Threshold ")
                                        .suffix(" dBFS"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut c.ratio)
                                        .range(1.0..=20.0)
                                        .speed(0.1)
                                        .prefix("Ratio "),
                                );
                                ui.add(
                                    form::DragValue::new(&mut c.attack_ms)
                                        .range(0.1..=500.0)
                                        .prefix("Attack ")
                                        .suffix(" ms"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut c.release_ms)
                                        .range(1.0..=5000.0)
                                        .prefix("Release ")
                                        .suffix(" ms"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut c.makeup_db)
                                        .range(-24.0..=24.0)
                                        .prefix("Makeup ")
                                        .suffix(" dB"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut settings.output_gain_db)
                                        .range(-60.0..=24.0)
                                        .prefix("Output gain ")
                                        .suffix(" dB"),
                                );
                                let l = &mut settings.limiter;
                                ui.checkbox(&mut l.enabled, "Sample-peak limiter");
                                ui.add(
                                    form::DragValue::new(&mut l.ceiling_db)
                                        .range(-24.0..=0.0)
                                        .prefix("Ceiling ")
                                        .suffix(" dBFS"),
                                );
                                ui.add(
                                    form::DragValue::new(&mut l.release_ms)
                                        .range(1.0..=5000.0)
                                        .prefix("Release ")
                                        .suffix(" ms"),
                                );
                            });
                            if let Some(i) = remove {
                                settings.eq.remove(i);
                            }
                            if settings != original {
                                let op = if let Some(id) = &clip_id {
                                    Edit::SetClipAudio {
                                        id: id.clone(),
                                        settings,
                                    }
                                } else {
                                    match target {
                                        None => Edit::SetMasterAudio { settings },
                                        Some(track) => Edit::SetTrackAudio { track, settings },
                                    }
                                };
                                self.edit(&[op]);
                            }
                            ui.label(
                                "Post-mix stereo effects. Limiter is sample-peak, not true-peak.",
                            );
                        },
                    );
                });
            }
            ui.collapsing("Render quality", |ui| {
                let mut settings = self.p.motion_blur;
                ui.add_enabled_ui(idle, |ui| {
                    ui.add(
                        form::Slider::new(&mut settings.samples, 1..=16).text("Shutter samples"),
                    );
                    ui.add(
                        form::Slider::new(&mut settings.shutter_angle, 0..=360)
                            .text("Shutter angle"),
                    );
                });
                if settings != self.p.motion_blur {
                    self.edit(&[Edit::SetMotionBlur { settings }]);
                }
                ui.label(
                    "1 sample disables temporal motion blur. More samples increase render cost.",
                );
            });
        } else if self.media_tab == 1 {
            self.generator_controls(ui, idle);
        } else {
            if ui
                .add_enabled_ui(idle, |ui| {
                    ui.add_sized(
                        [ui.available_width(), 34.],
                        widgets::primary("+   Import media"),
                    )
                })
                .clicked()
            {
                self.pick_media(ctx, None);
            }
            ui.collapsing("Templates", |ui| self.template_controls(ui, idle));
            ui.add(form::TextEdit::singleline(&mut self.media_search).hint_text("Search media"));
            if self.p.assets.is_empty() {
                ui.add_space(14.);
                ui.vertical_centered(|ui| {
                    ui.push(design::symbol("video", 28., 0x6dccff));
                    ui.strong("Your media pool is empty");
                    ui.weak("Originals stay on your device.");
                });
            }
            #[cfg(not(target_arch = "wasm32"))]
            ui.collapsing("Import by path", |ui| {
                ui.text_edit_singleline(&mut self.media);
                if ui.add_enabled(idle, form::Button::new("Import")).clicked() {
                    self.import_path(ctx, PathBuf::from(&self.media))
                }
            });
            self.media_rows(ui, idle, ctx);
        }
    }
    fn inspector(&mut self, ui: &mut form::Form, ctx: &Wake, idle: bool) {
        if self.inspector_tab == 0 {
            if self.inspector_clip.as_ref().is_none_or(|(rev, c)| {
                *rev != self.revision || Some(&c.id) != self.selected.as_ref()
            }) {
                self.inspector_clip = self
                    .selected
                    .as_ref()
                    .and_then(|id| self.p.clips.iter().find(|c| &c.id == id))
                    .map(|c| (self.revision, std::sync::Arc::new(c.clone())));
            }
            if let Some((_, c)) = self.inspector_clip.clone() {
                ui.add(form::Label::new(
                    self.p.assets[&c.asset]
                        .path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy(),
                ));
                let local = (self.p.fps.frame_tick(self.frame).unwrap_or(c.start) - c.start)
                    .clamp(0, c.duration - 1);
                let asset = &self.p.assets[&c.asset];
                let video = c.includes_video() && asset.kind != MediaKind::Audio;
                let audio =
                    c.includes_audio() && (asset.has_audio || asset.kind == MediaKind::Audio);
                if video && audio && asset.kind == MediaKind::Video {
                    if ui
                        .add_enabled(
                            idle && !self.p.track_locked(c.track),
                            form::Button::new("Detach audio to new track"),
                        )
                        .clicked()
                    {
                        let Some(track) = self
                            .p
                            .tracks
                            .keys()
                            .copied()
                            .chain(self.p.clips.iter().map(|c| c.track))
                            .max()
                            .unwrap_or(0)
                            .checked_add(1)
                        else {
                            self.status = "No higher track available".into();
                            return;
                        };
                        let new_id = self.unique("audio");
                        let revision = self.revision;
                        self.edit(&[Edit::DetachAudio {
                            id: c.id.clone(),
                            new_id: new_id.clone(),
                            track,
                        }]);
                        if revision != self.revision {
                            self.selected = Some(new_id);
                        }
                        return;
                    }
                } else if c.streams != crate::Streams::All {
                    ui.strong(if video { "Video only" } else { "Audio only" });
                }
                if video && self.p.assets[&c.asset].generator.is_none() {
                    if ui
                        .add_enabled(
                            idle && !self.p.track_locked(c.track),
                            widgets::primary("Paint mask"),
                        )
                        .clicked()
                    {
                        self.open_paint(ctx, &c);
                    }
                }
                if let Some(original) = self.p.assets[&c.asset]
                    .generator
                    .as_ref()
                    .filter(|g| g.title.is_some())
                    .cloned()
                {
                    let sig = serde_json::to_string(&original).unwrap_or_default();
                    if self
                        .title_draft
                        .as_ref()
                        .is_none_or(|(id, s, _)| id != &c.asset || s != &sig)
                    {
                        self.title_draft = Some((c.asset.clone(), sig, original.clone()));
                    }
                    let mut apply = None;
                    ui.add_enabled_ui(idle && !self.p.track_locked(c.track), |ui| {
                        form::CollapsingHeader::new("Title source")
                            .default_open(true)
                            .show(ui, |ui| {
                                let draft = &mut self.title_draft.as_mut().unwrap().2;
                                widgets::title_controls(ui, draft, &self.fonts, &self.presets);
                                ui.label("Changes affect all clips using this title asset.");
                                if ui.button("Apply title changes").clicked() {
                                    apply = Some(draft.clone());
                                }
                                if ui.button("Reset draft").clicked() {
                                    *draft = original.clone();
                                }
                            });
                    });
                    if let Some(generator) = apply {
                        match widgets::validate_generator(&generator) {
                            Ok(()) => self.edit(&[Edit::SetGenerator {
                                id: c.asset.clone(),
                                generator,
                            }]),
                            Err(e) => self.status = format!("{e:#}"),
                        }
                    }
                }
                if idle && !self.p.track_locked(c.track) {
                    if video {
                        self.shot_tools(ui, &c);
                    }
                    let ops = widgets::properties(ui, &c, local, false, video, audio);
                    if !ops.is_empty() {
                        self.edit(&ops);
                    }
                }
                let (mut start, mut source, mut dur, mut track) = (
                    seconds(c.start),
                    seconds(c.source_in),
                    seconds(c.duration),
                    c.track,
                );
                ui.add_enabled_ui(idle && !self.p.track_locked(c.track), |ui| {
                    let mut m = false;
                    ui.horizontal(|ui| {
                        ui.label("Start (s)");
                        m |= ui
                            .add(form::DragValue::new(&mut start).speed(0.01))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Track");
                        m |= ui.add(form::DragValue::new(&mut track)).changed();
                    });
                    if m {
                        self.edit(&[Edit::MoveClip {
                            id: c.id.clone(),
                            start: (start * TICKS_PER_SECOND as f64).round() as i64,
                            track,
                        }]);
                    }
                    let mut t = false;
                    ui.horizontal(|ui| {
                        ui.label("Source in (s)");
                        t |= ui
                            .add(form::DragValue::new(&mut source).speed(0.01))
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Length (s)");
                        t |= ui.add(form::DragValue::new(&mut dur).speed(0.01)).changed();
                    });
                    if t {
                        self.edit(&[Edit::TrimClip {
                            id: c.id.clone(),
                            source_in: (source * TICKS_PER_SECOND as f64).round() as i64,
                            duration: (dur * TICKS_PER_SECOND as f64).round() as i64,
                        }]);
                    }
                    if audio {
                        let mut gain = c.gain;
                        if ui
                            .add(form::Slider::new(&mut gain, 0.0..=4.0).text("Audio gain"))
                            .changed()
                        {
                            self.edit(&[Edit::SetGain {
                                id: c.id.clone(),
                                gain,
                            }]);
                        }
                        let (mut fade_in, mut fade_out) = (
                            seconds(c.fade_in.min(c.duration)),
                            seconds(c.fade_out.min(c.duration)),
                        );
                        let mut fades = false;
                        fades |= ui
                            .add(
                                form::Slider::new(&mut fade_in, 0.0..=seconds(c.duration))
                                    .text("Fade in (s)"),
                            )
                            .changed();
                        fades |= ui
                            .add(
                                form::Slider::new(&mut fade_out, 0.0..=seconds(c.duration))
                                    .text("Fade out (s)"),
                            )
                            .changed();
                        if fades {
                            self.edit(&[Edit::SetAudioFades {
                                id: c.id.clone(),
                                fade_in: (fade_in * TICKS_PER_SECOND as f64).round() as i64,
                                fade_out: (fade_out * TICKS_PER_SECOND as f64).round() as i64,
                            }]);
                        }
                    }
                    if video {
                        let (mut ax, mut ay) = (c.anchor_x, c.anchor_y);
                        let mut anchor = false;
                        anchor |= ui
                            .add(form::Slider::new(&mut ax, 0.0..=1.0).text("Anchor X"))
                            .changed();
                        anchor |= ui
                            .add(form::Slider::new(&mut ay, 0.0..=1.0).text("Anchor Y"))
                            .changed();
                        if anchor {
                            self.edit(&[Edit::SetAnchor {
                                id: c.id.clone(),
                                x: ax,
                                y: ay,
                            }]);
                        }
                        let mut blend = c.blend;
                        form::ComboBox::from_id_salt("blend-mode")
                            .selected_text(blend.label())
                            .show_ui(ui, |ui| {
                                for m in crate::color::BlendMode::ALL {
                                    ui.selectable_value(&mut blend, m, m.label());
                                }
                            });
                        if blend != c.blend {
                            self.edit(&[Edit::SetBlend {
                                id: c.id.clone(),
                                blend,
                            }]);
                        }
                        let mut sampling = c.sampling;
                        form::ComboBox::from_id_salt("sampling")
                            .selected_text(sampling.label())
                            .show_ui(ui, |ui| {
                                for m in crate::raster::Sampling::ALL {
                                    ui.selectable_value(&mut sampling, m, m.label());
                                }
                            });
                        if sampling != c.sampling {
                            self.edit(&[Edit::SetSampling {
                                id: c.id.clone(),
                                sampling,
                            }]);
                        }
                        let mut kind = c.mask.kind;
                        let mut invert = c.mask.invert;
                        form::ComboBox::from_id_salt("mask-shape")
                            .selected_text(kind.label())
                            .show_ui(ui, |ui| {
                                for m in crate::raster::MaskKind::ALL {
                                    ui.selectable_value(&mut kind, m, m.label());
                                }
                            });
                        ui.checkbox(&mut invert, "Invert mask");
                        if kind != c.mask.kind || invert != c.mask.invert {
                            self.edit(&[Edit::SetMask {
                                id: c.id.clone(),
                                kind,
                                invert,
                            }]);
                        }
                        if self.p.assets[&c.asset].kind != MediaKind::Audio {
                            if let Some(op) = surface::inspector(ui, &c, local) {
                                self.edit(&[op]);
                            }
                        }
                    }
                    ui.separator();
                    ui.heading("Animation presets");
                    let previous = self.preset_id.clone();
                    form::ComboBox::from_id_salt("animation-preset")
                        .selected_text(
                            self.presets
                                .animations
                                .get(&self.preset_id)
                                .map(|p| p.name.as_str())
                                .unwrap_or("Select preset"),
                        )
                        .show_ui(ui, |ui| {
                            for (id, p) in &self.presets.animations {
                                ui.selectable_value(
                                    &mut self.preset_id,
                                    id.clone(),
                                    format!("{} · {}", p.category, p.name),
                                );
                            }
                        });
                    if previous != self.preset_id {
                        if let Some(p) = self.presets.animations.get(&self.preset_id) {
                            self.preset_ms = p.duration_ms;
                        }
                    }
                    ui.add(
                        form::DragValue::new(&mut self.preset_ms)
                            .range(1..=600000)
                            .suffix(" ms"),
                    );
                    form::ComboBox::from_id_salt("preset-placement")
                        .selected_text(
                            ["Clip start", "Playhead", "Clip end"][self.preset_place as usize],
                        )
                        .show_ui(ui, |ui| {
                            for (i, n) in ["Clip start", "Playhead", "Clip end"].iter().enumerate()
                            {
                                ui.selectable_value(&mut self.preset_place, i as u8, *n);
                            }
                        });
                    ui.checkbox(&mut self.preset_layer, "Independent motion layer");
                    if self.preset_layer {
                        ui.add(
                            form::Slider::new(&mut self.preset_weight, 0.0..=1.0)
                                .text("Layer weight"),
                        );
                        ui.checkbox(&mut self.preset_hold_before, "Hold before window");
                        ui.checkbox(&mut self.preset_hold_after, "Hold after window");
                    } else {
                        ui.checkbox(&mut self.preset_replace, "Replace existing base keys");
                    }
                    let local = (self.p.fps.frame_tick(self.frame).unwrap_or(c.start) - c.start)
                        .clamp(0, c.duration);
                    if ui.button("Apply animation").clicked() {
                        let length = i64::from(self.preset_ms) * 240;
                        let offset = match self.preset_place {
                            1 => local,
                            2 => c.duration - length,
                            _ => 0,
                        };
                        let ops = if self.preset_layer {
                            let groups = c.motion_layers();
                            let id = (1..)
                                .map(|i| format!("motion-{i}"))
                                .find(|id| !groups.iter().any(|g| &g.id == id))
                                .unwrap();
                            let name = self
                                .presets
                                .animations
                                .get(&self.preset_id)
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| self.preset_id.clone());
                            self.presets.layer_edits(
                                &self.p,
                                &c.id,
                                &self.preset_id,
                                &id,
                                offset,
                                length,
                                crate::animation::LayerSettings {
                                    name,
                                    enabled: true,
                                    weight: self.preset_weight,
                                    hold_before: self.preset_hold_before,
                                    hold_after: self.preset_hold_after,
                                },
                            )
                        } else {
                            self.presets.edits(
                                &self.p,
                                &c.id,
                                &self.preset_id,
                                offset,
                                length,
                                self.preset_replace,
                            )
                        };
                        match ops {
                            Ok(ops) => self.edit(&ops),
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    ui.separator();
                    ui.heading("Motion stack presets");
                    let previous_stack = self.stack_id.clone();
                    form::ComboBox::from_id_salt("motion-stack-preset")
                        .selected_text(
                            self.presets
                                .stacks
                                .get(&self.stack_id)
                                .map(|s| s.name.as_str())
                                .unwrap_or("Select stack"),
                        )
                        .show_ui(ui, |ui| {
                            for (id, s) in &self.presets.stacks {
                                ui.selectable_value(
                                    &mut self.stack_id,
                                    id.clone(),
                                    format!("{} · {}", s.category, s.name),
                                );
                            }
                        });
                    if previous_stack != self.stack_id {
                        if let Some(s) = self.presets.stacks.get(&self.stack_id) {
                            self.stack_ms = s.duration_ms;
                        }
                    }
                    if let Some(s) = self.presets.stacks.get(&self.stack_id) {
                        ui.label(
                            s.layers
                                .iter()
                                .map(|l| l.settings.name.as_str())
                                .collect::<Vec<_>>()
                                .join(" → "),
                        );
                    }
                    ui.checkbox(&mut self.stack_fit, "Fit stack to entire clip");
                    if !self.stack_fit {
                        ui.add(
                            form::DragValue::new(&mut self.stack_ms)
                                .range(1..=600000)
                                .suffix(" ms"),
                        );
                    }
                    if ui.button("Apply motion stack").clicked() {
                        let length = if self.stack_fit {
                            c.duration
                        } else {
                            i64::from(self.stack_ms) * 240
                        };
                        let offset = if self.stack_fit {
                            0
                        } else {
                            match self.preset_place {
                                1 => local,
                                2 => c.duration - length,
                                _ => 0,
                            }
                        };
                        let groups = c.motion_layers();
                        let prefix = (1..)
                            .map(|i| format!("stack-{i}"))
                            .find(|id| !groups.iter().any(|g| g.id.starts_with(&format!("{id}."))))
                            .unwrap();
                        match self.presets.stack_edits(
                            &self.p,
                            &c.id,
                            &self.stack_id,
                            &prefix,
                            offset,
                            length,
                        ) {
                            Ok(ops) => self.edit(&ops),
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    ui.collapsing("Save motion stack as preset", |ui| {
                        ui.label("Unique ID");
                        ui.text_edit_singleline(&mut self.stack_capture_id);
                        ui.label("Name");
                        ui.text_edit_singleline(&mut self.stack_capture_name);
                        if ui.button("Save preset").clicked() {
                            let result = (|| -> anyhow::Result<_> {
                                let pack = crate::presets::Catalog::capture_stack(
                                    &self.p,
                                    &c.id,
                                    &self.stack_capture_id,
                                    &self.stack_capture_name,
                                )?;
                                let mut next = self.presets.clone();
                                next.merge(pack.clone())?;
                                let bytes = serde_json::to_vec_pretty(&pack)?;
                                anyhow::ensure!(
                                    bytes.len() <= 2 * 1024 * 1024,
                                    "Preset pack too large"
                                );
                                let path = store_pack(&self.stack_capture_id, &bytes)?;
                                Ok((next, path))
                            })();
                            match result {
                                Ok((next, path)) => {
                                    self.presets = next;
                                    self.stack_id = self.stack_capture_id.clone();
                                    self.status = format!("Saved {}", path.display());
                                }
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                    });
                    ui.separator();
                    ui.heading("Motion layers");
                    let groups = c.motion_layers();
                    if groups.is_empty() {
                        ui.label("No independent layers");
                    }
                    let order: Vec<String> = groups.iter().map(|g| g.id.clone()).collect();
                    for (index, g) in groups.iter().enumerate() {
                        ui.push_id(&g.id, |ui| {
                            form::CollapsingHeader::new(&g.settings.name)
                                .default_open(false)
                                .show(ui, |ui| {
                                    ui.label(format!("{} properties", g.properties.len()));
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add_enabled(index > 0, form::Button::new("Earlier"))
                                            .clicked()
                                        {
                                            let mut next = order.clone();
                                            next.swap(index, index - 1);
                                            self.edit(&[Edit::ReorderMotionLayers {
                                                id: c.id.clone(),
                                                order: next,
                                            }]);
                                        }
                                        if ui
                                            .add_enabled(
                                                index + 1 < order.len(),
                                                form::Button::new("Later"),
                                            )
                                            .clicked()
                                        {
                                            let mut next = order.clone();
                                            next.swap(index, index + 1);
                                            self.edit(&[Edit::ReorderMotionLayers {
                                                id: c.id.clone(),
                                                order: next,
                                            }]);
                                        }
                                    });
                                    widgets::layer_strip(
                                        ui,
                                        c.duration,
                                        g.start,
                                        g.end,
                                        g.settings.enabled,
                                        g.settings.weight,
                                    );
                                    let mut s = g.settings.clone();
                                    let mut changed = false;
                                    changed |= ui.checkbox(&mut s.enabled, "Enabled").changed();
                                    changed |= ui
                                        .add(
                                            form::Slider::new(&mut s.weight, 0.0..=1.0)
                                                .text("Weight"),
                                        )
                                        .changed();
                                    changed |=
                                        ui.checkbox(&mut s.hold_before, "Hold before").changed();
                                    changed |=
                                        ui.checkbox(&mut s.hold_after, "Hold after").changed();
                                    if changed {
                                        self.edit(&[Edit::SetMotionLayer {
                                            id: c.id.clone(),
                                            layer_id: g.id.clone(),
                                            settings: s,
                                        }]);
                                    }
                                    let mut start = seconds(g.start);
                                    let mut end = seconds(g.end);
                                    let time_changed = ui
                                        .add(
                                            form::DragValue::new(&mut start)
                                                .speed(0.01)
                                                .suffix(" s start"),
                                        )
                                        .changed()
                                        | ui.add(
                                            form::DragValue::new(&mut end)
                                                .speed(0.01)
                                                .suffix(" s end"),
                                        )
                                        .changed();
                                    if time_changed {
                                        self.edit(&[Edit::RetimeMotionLayer {
                                            id: c.id.clone(),
                                            layer_id: g.id.clone(),
                                            start: (start * 240000.0).round() as i64,
                                            end: (end * 240000.0).round() as i64,
                                        }]);
                                    }
                                    if let Some(op) =
                                        widgets::layer_tracks(ui, &c, g, local, &self.presets)
                                    {
                                        self.edit(&[op]);
                                    }
                                    if ui.button("Remove layer").clicked() {
                                        self.edit(&[Edit::RemoveMotionLayer {
                                            id: c.id.clone(),
                                            layer_id: g.id.clone(),
                                        }]);
                                    }
                                });
                        });
                    }
                    if ui.button("Refresh presets").clicked() {
                        match preset_catalog() {
                            Ok(p) => {
                                self.presets = p;
                                self.status = "Preset library refreshed".into()
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                    ui.separator();
                    ui.heading("Curve editor");
                    use crate::{
                        animation::{Easing, Keyframe},
                        Property,
                    };
                    form::ComboBox::from_id_salt("curve-property")
                        .selected_text(format!("{:?}", self.curve_property))
                        .show_ui(ui, |ui| {
                            for p in Property::ALL {
                                ui.selectable_value(&mut self.curve_property, p, format!("{p:?}"));
                            }
                        });
                    form::ComboBox::from_id_salt("curve-easing")
                        .selected_text(
                            self.presets
                                .easings
                                .get(&self.curve_ease)
                                .map(|e| e.name.as_str())
                                .unwrap_or("Custom Bézier"),
                        )
                        .show_ui(ui, |ui| {
                            for (id, e) in &self.presets.easings {
                                ui.selectable_value(&mut self.curve_ease, id.clone(), &e.name);
                            }
                            ui.selectable_value(
                                &mut self.curve_ease,
                                "custom".into(),
                                "Custom Bézier",
                            );
                            ui.selectable_value(
                                &mut self.curve_ease,
                                "temporal".into(),
                                "Custom temporal handles",
                            );
                            ui.selectable_value(
                                &mut self.curve_ease,
                                "physical".into(),
                                "Custom physical spring",
                            );
                        });
                    if self.curve_ease == "custom" {
                        for (i, name) in ["X1", "Y1", "X2", "Y2"].iter().enumerate() {
                            ui.add(
                                form::Slider::new(
                                    &mut self.custom_bezier[i],
                                    if i % 2 == 0 { 0.0..=1.0 } else { -2.0..=3.0 },
                                )
                                .text(*name),
                            );
                        }
                    }
                    let [x1, y1, x2, y2] = self.custom_bezier;
                    if self.curve_ease == "temporal" {
                        for (i, name) in ["Outgoing influence %", "Incoming influence %"]
                            .iter()
                            .enumerate()
                        {
                            let mut pct = self.custom_temporal[i] * 100.0;
                            if ui
                                .add(form::Slider::new(&mut pct, 0.1..=100.0).text(*name))
                                .changed()
                            {
                                self.custom_temporal[i] = pct / 100.0;
                            }
                        }
                        ui.add(
                            form::DragValue::new(&mut self.custom_temporal[2])
                                .range(-16.0..=16.0)
                                .speed(0.05)
                                .prefix("Outgoing velocity "),
                        );
                        ui.add(
                            form::DragValue::new(&mut self.custom_temporal[3])
                                .range(-16.0..=16.0)
                                .speed(0.05)
                                .prefix("Incoming velocity "),
                        );
                    }
                    if self.curve_ease == "physical" {
                        ui.add(
                            form::Slider::new(&mut self.custom_spring[0], 0.05..=2.0)
                                .text("Damping ratio"),
                        );
                        ui.add(
                            form::Slider::new(&mut self.custom_spring[1], 0.25..=8.0)
                                .text("Natural cycles"),
                        );
                    }
                    let [a, b, v0, v1] = self.custom_temporal;
                    let [z, cycles] = self.custom_spring;
                    let easing = match self.curve_ease.as_str() {
                        "temporal" => Easing::TemporalBezier {
                            outgoing_influence: a,
                            incoming_influence: b,
                            outgoing_velocity: v0,
                            incoming_velocity: v1,
                        },
                        "physical" => Easing::DampedSpring {
                            damping_ratio: z,
                            cycles,
                        },
                        _ => self
                            .presets
                            .easings
                            .get(&self.curve_ease)
                            .map(|e| e.easing)
                            .unwrap_or(Easing::CubicBezier { x1, y1, x2, y2 }),
                    };
                    if ui.button("Edit selected curve parameters").clicked() {
                        match easing {
                            Easing::TemporalBezier {
                                outgoing_influence,
                                incoming_influence,
                                outgoing_velocity,
                                incoming_velocity,
                            } => {
                                self.custom_temporal = [
                                    outgoing_influence,
                                    incoming_influence,
                                    outgoing_velocity,
                                    incoming_velocity,
                                ];
                                self.curve_ease = "temporal".into();
                            }
                            Easing::DampedSpring {
                                damping_ratio,
                                cycles,
                            } => {
                                self.custom_spring = [damping_ratio, cycles];
                                self.curve_ease = "physical".into();
                            }
                            Easing::CubicBezier { x1, y1, x2, y2 } => {
                                self.custom_bezier = [x1, y1, x2, y2];
                                self.curve_ease = "custom".into();
                            }
                            _ => {
                                self.status =
                                    "Choose a custom temporal, physical spring or Bézier curve"
                                        .into()
                            }
                        }
                    }
                    ui.checkbox(&mut self.speed_graph, "Speed graph (normalized velocity)");
                    let speed = easing.speed_samples(100);
                    let peak = speed
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .map(|(i, v)| (i, *v))
                        .unwrap_or((0, 0.0));
                    ui.label(format!(
                        "Peak {:.2}× at {}% · {:.0}% halfway",
                        peak.1,
                        peak.0,
                        100.0 * easing.sample(0.5)
                    ));
                    let samples: Vec<_> = if self.speed_graph {
                        speed
                    } else {
                        (0..=100).map(|i| easing.sample(i as f64 / 100.0)).collect()
                    };
                    let low = samples.iter().fold(
                        if self.speed_graph {
                            -0.1_f64
                        } else {
                            -0.15_f64
                        },
                        |a, &b| a.min(b),
                    );
                    let high = samples.iter().fold(1.15_f64, |a, &b| a.max(b))
                        * if self.speed_graph { 1.1 } else { 1.0 };
                    ui.graph(&samples, low, high, None, None);
                    ui.label("Property over time");
                    if let Some(op) = widgets::value_graph(ui, &c, self.curve_property, local) {
                        self.edit(&[op]);
                    }
                    let mut value = self.curve_property.get(&c).base_sample(local);
                    // Dragging creates or updates a key, while preserving other properties.
                    if ui
                        .add(form::DragValue::new(&mut value).speed(0.02))
                        .changed()
                    {
                        self.edit(&[Edit::SetKeyframe {
                            id: c.id.clone(),
                            property: self.curve_property,
                            key: Keyframe {
                                tick: local,
                                value,
                                easing,
                            },
                        }]);
                    }
                    if ui.button("Set key at playhead").clicked() {
                        self.edit(&[Edit::SetKeyframe {
                            id: c.id.clone(),
                            property: self.curve_property,
                            key: Keyframe {
                                tick: local,
                                value,
                                easing,
                            },
                        }]);
                    }
                    if ui.button("Remove key at playhead").clicked() {
                        self.edit(&[Edit::RemoveKeyframe {
                            id: c.id.clone(),
                            property: self.curve_property,
                            tick: local,
                        }]);
                    }
                    if ui
                        .add_enabled(
                            local > 0 && local < c.duration,
                            form::Button::new("Split at playhead"),
                        )
                        .clicked()
                    {
                        self.action(
                            &c.id,
                            editor_interface::Action::Split {
                                new_id: self.unique("clip"),
                                frame: self.frame,
                            },
                        );
                    }
                    if ui.button("Duplicate on new track").clicked() {
                        self.action(
                            &c.id,
                            editor_interface::Action::Duplicate {
                                new_id: self.unique("clip"),
                            },
                        );
                    }
                    if ui.button("Remove clip").clicked() {
                        self.action(&c.id, editor_interface::Action::Remove);
                    }
                });
            } else {
                ui.push(design::details(
                    "Project format",
                    vec![
                        ("Canvas", format!("{} × {}", self.p.width, self.p.height)),
                        (
                            "Frame rate",
                            format!("{} fps", self.p.fps.num as f64 / self.p.fps.den as f64),
                        ),
                        (
                            "Duration",
                            widgets::timecode(
                                ((self.p.duration as f64 / TICKS_PER_SECOND as f64)
                                    * self.p.fps.num as f64
                                    / self.p.fps.den as f64)
                                    .round() as u64,
                                self.p.fps,
                            ),
                        ),
                        ("Clips", self.p.clips.len().to_string()),
                    ],
                ));
                ui.add_space(8.);
                ui.vertical_centered(|ui| {
                    ui.heading("Clip properties");
                    ui.weak("Select a clip to adjust its transform, color and mask.");
                });
            }
        } else {
            ui.separator();
            ui.heading("Caption fonts");
            ui.label(format!("{} fonts available", self.fonts.len()));
            let mut caps = self.p.captions.clone();
            for (id, link) in &self.p.caption_links {
                if !caps.iter().any(|c| &c.id == id) {
                    caps.push(link.source.clone());
                }
            }
            for cap in caps {
                ui.label(&cap.id);
                let mut selected = cap.font_id.clone();
                let label = self
                    .fonts
                    .iter()
                    .find(|f| Some(&f.id) == selected.as_ref())
                    .map(|f| format!("{} {}", f.family, f.style))
                    .unwrap_or_else(|| {
                        if selected.is_some() {
                            "Missing font".into()
                        } else {
                            "Default".into()
                        }
                    });
                ui.add_enabled_ui(idle, |ui| {
                    form::ComboBox::from_id_salt(("caption-font", &cap.id))
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for f in &self.fonts {
                                ui.selectable_value(
                                    &mut selected,
                                    Some(f.id.clone()),
                                    format!("{} {}", f.family, f.style),
                                );
                            }
                        });
                });
                if selected != cap.font_id {
                    if let Some(font_id) = selected {
                        self.edit(&[Edit::SetCaptionFont {
                            id: cap.id.clone(),
                            font_id,
                        }]);
                    }
                }
                let mut style = cap.style.clone();
                let mut changed = false;
                ui.add_enabled_ui(idle, |ui| {
                    changed |= ui
                        .add(
                            form::Slider::new(&mut style.size_ratio, 0.01..=0.15).text("Font size"),
                        )
                        .changed();
                    changed |= ui
                        .add(form::Slider::new(&mut style.word_pop, 0.0..=0.5).text("Word pop"))
                        .changed();
                    changed |= ui
                        .add(form::Slider::new(&mut style.outline_em, 0.0..=0.30).text("Outline"))
                        .changed();
                    changed |= ui
                        .add(form::Slider::new(&mut style.shadow_opacity, 0..=255).text("Shadow"))
                        .changed();
                    changed |= ui
                        .add(
                            form::Slider::new(&mut style.offset_x, -1.0..=1.0)
                                .text("Horizontal position"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            form::Slider::new(&mut style.offset_y, -1.0..=1.0)
                                .text("Vertical position"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            form::Slider::new(&mut style.pop_ticks, 1..=240000)
                                .text("Pop duration ticks"),
                        )
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label("Fill");
                        changed |= ui.color_edit_button_srgb(&mut style.fill).changed();
                        ui.label("Highlight");
                        changed |= ui.color_edit_button_srgb(&mut style.highlight).changed();
                    });
                });
                ui.add_enabled_ui(idle,|ui|{
                    ui.horizontal(|ui|{ui.label("Word animation");form::ComboBox::from_id_salt(("caption-pulse",&cap.id)).selected_text(style.pop_mode.label()).show_ui(ui,|ui|{for mode in crate::CaptionPop::ALL{changed|=ui.selectable_value(&mut style.pop_mode,mode,mode.label()).changed();}});});
                    ui.horizontal(|ui|{ui.label("Outline");changed|=ui.color_edit_button_srgb(&mut style.outline).changed();ui.label("Shadow");changed|=ui.color_edit_button_srgb(&mut style.shadow).changed();});
                    changed|=ui.add(form::Slider::new(&mut style.shadow_x_em,-0.5..=0.5).text("Shadow X")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.shadow_y_em,-0.5..=0.5).text("Shadow Y")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.shadow_blur_em,0.0..=0.5).text("Shadow softness")).changed();
                    ui.horizontal(|ui|{ui.label("Glow");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.glow).changed();});
                    changed|=ui.add(form::Slider::new(&mut style.glow_blur_em,0.0..=0.5).text("Glow softness")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.glow_strength,0..=400).text("Glow strength %")).changed();
                    ui.collapsing("Neon layers",|ui|{
                        ui.horizontal(|ui|{ui.label("Tight halo");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.core_glow).changed();});
                        changed|=ui.add(form::Slider::new(&mut style.core_glow_blur_em,0.0..=0.25).text("Tight halo softness")).changed();
                        changed|=ui.add(form::Slider::new(&mut style.core_glow_strength,0..=400).text("Tight halo strength %")).changed();
                        changed|=ui.add(form::Slider::new(&mut style.active_glow_boost,0..=200).text("Spoken-word glow boost %")).changed();
                        changed|=ui.add(form::Slider::new(&mut style.glow_flicker,0.0..=0.5).text("Neon flicker amount")).changed();
                        changed|=ui.add(form::Slider::new(&mut style.spill_strength,0..=200).text("Light spill %")).changed();
                        changed|=ui.add(form::Slider::new(&mut style.spill_blur_em,0.0..=0.5).text("Light spill softness")).changed();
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
                    changed|=ui.add(form::Slider::new(&mut style.tracking_em,-0.1..=0.5).text("Letter spacing (em)")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.word_spacing_em,0.0..=1.0).text("Word spacing (em)")).changed();
                    changed|=ui.checkbox(&mut style.auto_fit,"Auto fit").changed();
                    changed|=ui.checkbox(&mut style.center_lines,"Center each line").changed();
                    changed|=ui.add(form::Slider::new(&mut style.max_lines,0..=8).text("Maximum lines (0 = unlimited)")).changed();
                    ui.horizontal(|ui|{ui.label("Active word background");changed|=ui.color_edit_button_srgba_unmultiplied(&mut style.active_background).changed();});
                    changed|=ui.add(form::Slider::new(&mut style.background_pad_em,0.0..=0.5).text("Pill padding")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.background_radius_em,0.0..=0.5).text("Pill radius")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.enter_ticks,0..=240000).text("Entrance ticks")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.exit_ticks,0..=240000).text("Exit ticks")).changed();
                    changed|=ui.add(form::Slider::new(&mut style.transition_slide_em,-1.0..=1.0).text("Transition slide (em)")).changed();
                });
                if changed {
                    self.edit(&[Edit::SetCaptionStyle {
                        id: cap.id.clone(),
                        style: style.clone(),
                    }]);
                }
                ui.add_enabled_ui(idle, |ui| {
                    ui.collapsing("Caption presets", |ui| {
                        for preset in crate::CaptionPreset::ALL {
                            ui.horizontal(|ui| {
                                if ui.button(preset.label()).clicked() {
                                    self.edit(&[Edit::ApplyCaptionPreset {
                                        preset,
                                        id: Some(cap.id.clone()),
                                    }]);
                                }
                                if ui.button("All").clicked() {
                                    self.edit(&[Edit::ApplyCaptionPreset { preset, id: None }]);
                                }
                            });
                        }
                    });
                });
                if ui
                    .add_enabled(idle, form::Button::new("Apply style to all captions"))
                    .clicked()
                {
                    self.edit(&[Edit::SetAllCaptionStyles { style }]);
                }
                if ui
                    .add_enabled(idle, form::Button::new("Remove caption"))
                    .clicked()
                {
                    self.edit(&[Edit::RemoveCaption { id: cap.id }]);
                }
            }
        }
    }
}

#[cfg(test)]
mod bin_tests {
    use gpui::{point, px, size, Bounds};
    #[test]
    fn only_one_visible_thumbnail_per_frame() {
        let queued = std::cell::Cell::new(false);
        let row = |y| Bounds::new(point(px(0.), px(y)), size(px(70.), px(50.)));
        let viewport = row(300.);
        for i in 0..150 {
            assert!(!super::bin::queue_visible(
                row(500. + i as f32 * 64.),
                viewport,
                &queued
            ));
        }
        assert!(super::bin::queue_visible(row(272.), viewport, &queued));
        assert!(!super::bin::queue_visible(row(336.), viewport, &queued));
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod editing_tests {
    use super::*;
    fn setup() -> Editor {
        let mut e = Editor::new(PathBuf::from("test-missing-editor-file.json")).unwrap();
        e.p.assets.insert(
            "media".into(),
            crate::Asset {
                path: "test.mov".into(),
                kind: MediaKind::Video,
                has_audio: false,
                duration: 240_011,
                generator: None,
            },
        );
        e
    }
    #[test]
    fn patch_only_the_chosen_source_stream() {
        for (clicks, streams) in [
            (0, crate::Streams::All),
            (1, crate::Streams::Video),
            (2, crate::Streams::Audio),
            (3, crate::Streams::All),
        ] {
            let mut e = setup();
            e.p.assets.get_mut("media").unwrap().has_audio = true;
            e.inspect_source("media".into());
            for _ in 0..clicks {
                e.monitor_action("source-streams");
            }
            e.monitor_action("mark-in");
            e.monitor_action("mark-out");
            e.monitor_action("insert-source");
            assert!(e.monitor.is_none(), "{}", e.status);
            assert_eq!(e.p.clips[0].streams, streams);
            assert_eq!(e.p.clips[0].duration, e.p.fps.frame_tick(1).unwrap());
            e.restore_history(false);
            assert!(e.p.clips.is_empty());
            e.restore_history(true);
            assert_eq!(e.p.clips[0].streams, streams);
        }
    }
    #[test]
    fn pages_and_panel_selections_are_independent() {
        let mut e = setup();
        e.navigate("captions");
        e.navigate("templates");
        for (i, panel) in ["media", "create", "project", "scopes"].iter().enumerate() {
            e.navigate(panel);
            for (id, page) in [
                ("page-create", Page::Create),
                ("page-color", Page::Color),
                ("page-edit", Page::Edit),
            ] {
                e.navigate(id);
                assert_eq!(
                    (e.media_tab, e.inspector_tab, e.create_tab),
                    (i as u8, 1, 1)
                );
                e.navigate("media");
                assert_eq!(e.page, page);
                e.navigate(panel);
            }
        }
    }
    #[test]
    fn draft_quality_is_view_only_and_resets_pending_frames() {
        let mut e = setup();
        e.p.width = 1920;
        e.p.height = 1080;
        let mut clip = Clip::new("c".into(), "media".into(), 0, 8000, 40000, 0);
        clip.x.default = 124.;
        clip.y.default = -36.;
        e.p.clips.push(clip);
        let before = serde_json::to_string(&e.p).unwrap();
        e.requested = Some(0);
        e.cache.warm = Some((1, 4));
        #[cfg(feature = "native-media")]
        {
            e.preview_key = Some((e.revision, Acceleration::Cpu));
        }
        e.cycle_quality();
        assert_eq!(e.cache_capacity(), 64);
        assert_eq!(e.preview_size(), (960, 540));
        assert!(e.requested.is_none() && e.cache.warm.is_none());
        #[cfg(feature = "native-media")]
        assert!(e.preview_key.is_none());
        e.cycle_quality();
        assert_eq!(e.cache_capacity(), 180);
        let p = e.preview_project();
        assert_eq!((p.width, p.height), (480, 270));
        let c = &p.clips[0];
        assert_eq!((c.x.default, c.y.default, c.source_in), (31., -9., 8000));
        e.media_tab = 3;
        e.cycle_quality();
        assert_eq!(e.preview_size(), (1920, 1080));
        assert_eq!(e.preview_divisor(), 1);
        e.media_tab = 0;
        assert_eq!(e.preview_size(), (480, 270));
        assert_eq!(serde_json::to_string(&e.p).unwrap(), before);
        assert!(e.undo.is_empty());
        e.cycle_quality();
        assert_eq!(e.preview_size(), (1920, 1080));
    }
    #[test]
    fn source_marks_do_not_change_program_range_or_playhead() {
        let mut e = setup();
        e.frame = 60;
        e.p.timeline_range = Some(crate::TimelineRange {
            start: 8000,
            end: 24000,
        });
        e.inspect_source("media".into());
        for command in ["next", "mark-in", "last", "mark-out", "insert-source"] {
            e.monitor_action(command);
        }
        assert_eq!(e.frame, 60);
        let c = &e.p.clips[0];
        assert_eq!((c.start, c.source_in, c.duration), (240000, 4000, 236011));
        assert_eq!(e.p.timeline_range.unwrap().end, 24000);
        e.restore_history(false);
        assert!(e.p.clips.is_empty());
    }
    #[test]
    fn targeted_insert_and_overwrite_restore_program_with_one_undo() {
        for op in ["insert", "overwrite"] {
            let mut e = setup();
            e.p.clips
                .push(Clip::new("bed".into(), "media".into(), 0, 0, 80000, 1));
            e.p.clips
                .push(Clip::new("take".into(), "media".into(), 0, 0, 80000, 2));
            e.frame = 5;
            e.selected = Some("bed".into());
            let before = serde_json::to_string(&e.p).unwrap();
            e.inspect_source("media".into());
            for cmd in ["next", "mark-in", "next", "mark-out", "target", op] {
                e.monitor_action(cmd);
            }
            assert!(e.monitor.is_none());
            assert_eq!(e.frame, 5);
            assert_eq!(e.p.clips[0].duration, 80000);
            let new = e.p.clips.last().unwrap();
            assert_eq!(
                (new.track, new.start, new.duration, new.source_in),
                (2, 20000, 8000, 4000)
            );
            let tail =
                e.p.clips
                    .iter()
                    .find(|c| c.track == 2 && c.start == 28000)
                    .unwrap();
            assert_eq!(tail.source_in, if op == "insert" { 20000 } else { 28000 });
            e.restore_history(false);
            assert_eq!(serde_json::to_string(&e.p).unwrap(), before);
        }
    }
    #[test]
    fn source_playback_and_cancel_leave_program_alone() {
        let mut e = setup();
        e.frame = 115;
        e.audio_enabled = false;
        e.inspect_source("media".into());
        for cmd in ["next", "mark-in", "next", "mark-out", "play-range"] {
            e.monitor_action(cmd);
        }
        assert!(e.is_playing());
        assert_eq!(e.transport_frame(), 1);
        assert_eq!(e.playback_end, Some(3));
        e.monitor_action("cancel");
        assert!(!e.is_playing());
        assert_eq!(e.transport_frame(), 115);
        assert!(e.undo.is_empty());
    }
    #[test]
    fn metadata_keeps_playing_and_scrub_is_one_undo() {
        let mut e = setup();
        e.requested = Some(0);
        #[cfg(feature = "native-media")]
        {
            e.preview_key = Some((e.revision, Acceleration::Auto));
        }
        e.playing = Some((web_time::Instant::now(), 0));
        e.edit(&[crate::timeline_tools::toggle_marker(&e.p, 0).unwrap()]);
        assert!(e.is_playing());
        assert_eq!(e.requested, Some(0));
        #[cfg(feature = "native-media")]
        assert_eq!(e.preview_key.unwrap().0, e.revision);
        e.scrub_revision = Some(e.revision);
        let duration = e.p.duration;
        for delta in 1..5 {
            e.edit(&[Edit::SetDuration {
                duration: duration + delta,
            }]);
        }
        assert_eq!(e.undo.len(), 2);
        e.scrub_revision = None;
        e.restore_history(false);
        assert_eq!(e.p.duration, duration);
        assert_eq!(e.p.markers.len(), 1);
    }
}
