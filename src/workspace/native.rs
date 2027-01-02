use super::*;
use crate::{probe, render};
use std::thread;
#[cfg(feature = "native-media")]
pub(super) struct PreviewRequest {
    rebuild: Option<(Project, PathBuf, Acceleration, u32)>,
    frame: u64,
    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
    target: Option<gpui_renderer_wgpu::resident::Context>,
    reply: mpsc::Sender<Job>,
    ctx: Wake,
}
#[cfg(feature = "native-media")]
pub(super) fn preview_worker() -> mpsc::Sender<PreviewRequest> {
    let (tx, rx) = mpsc::channel::<PreviewRequest>();
    thread::spawn(move || {
        let mut session: Option<crate::native_render::Session> = None;

        #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
        let mut presenter: Option<crate::resident::Presenter> = None;
        #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
        let mut disabled = std::sync::Weak::<wgpu::Device>::new();
        let mut mode = Acceleration::Auto;
        while let Ok(req) = rx.recv() {
            let start = tracing().then(std::time::Instant::now);
            let result = (|| -> anyhow::Result<Preview> {
                if let Some((project, path, requested, divisor)) = req.rebuild {
                    mode = requested;
                    let mut session_mode = mode;
                    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
                    if req.target.is_some() {
                        session_mode = Acceleration::Cpu
                    }
                    session = Some(
                        crate::native_render::Session::replace_project(
                            session.take(),
                            project,
                            &path,
                            session_mode,
                        )?
                        .with_preview_divisor(divisor),
                    );
                }
                let session = session
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Refresh the preview"))?;
                #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
                if let Some(target) = req.target {
                    let weak = std::sync::Arc::downgrade(&target.device);
                    if !weak.ptr_eq(&disabled) {
                        let attempt = (|| -> anyhow::Result<_> {
                            if !presenter.as_ref().is_some_and(|p| p.matches(&target)) {
                                presenter = Some(crate::resident::Presenter::new(target)?)
                            }
                            session.resident_frame(req.frame, presenter.as_ref().unwrap())
                        })();
                        match attempt {
                            Ok(Some(frame)) => return Ok(Preview::Device(frame, weak)),
                            Ok(None) => {}
                            Err(e) if mode == Acceleration::Gpu => return Err(e),
                            Err(e) => {
                                eprintln!("Device preview unavailable, using pixels: {e:#}");
                                disabled = weak;
                                presenter = None;
                            }
                        }
                    }
                }
                Ok(Preview::Pixels(session.frame(req.frame)?))
            })()
            .map_err(|e| format!("{e:#}"));
            if result.is_err() {
                session = None;
            }
            let job = Job::Preview(req.frame, result, start.map(|t| t.elapsed()));
            let _ = req.reply.send(job);
            req.ctx.request_repaint();
        }
    });
    tx
}
pub(super) fn list_fonts() -> anyhow::Result<Vec<crate::fonts::FontInfo>> {
    crate::fonts::Library::portable()?.list()
}
pub(super) fn font_bytes(id: &str) -> anyhow::Result<Vec<u8>> {
    crate::fonts::Library::portable()?.load(id)
}
pub(super) fn preset_catalog() -> anyhow::Result<crate::presets::Catalog> {
    crate::presets::Catalog::portable()
}
pub(super) fn tracing() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VIDEO_EDITOR_TIMINGS").is_some())
}
pub(super) fn log_timings(line: std::fmt::Arguments<'_>) {
    eprintln!("{line}");
}
impl Editor {
    pub(super) fn reset_renderer(&mut self) {
        #[cfg(feature = "native-media")]
        {
            self.preview_key = None;
        }
    }
    pub(super) fn preview_project(&self) -> crate::Project {
        let mut p = self.p.clone();
        let (w, h) = self.preview_size();
        crate::draft_size::resize(&mut p, w, h);
        p
    }

    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
    pub(super) fn current_device(&self) -> bool {
        crate::resident::current().is_some_and(|c| {
            self.preview_device
                .ptr_eq(&std::sync::Arc::downgrade(&c.device))
        })
    }

    pub(super) fn save(&mut self) {
        if std::fs::read(&self.path).ok() != self.disk {
            self.status = "External edit detected; reload before saving".into();
            return;
        }
        match self.p.save(&self.path) {
            Ok(()) => {
                self.disk = std::fs::read(&self.path).ok();
                self.status = "Saved".into()
            }
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn launch(&mut self, ctx: &Wake, request: Option<u64>, marked: bool) {
        let preview = request.is_some();
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.exporting = !preview;
        if preview {
            self.metrics.request();
        }
        let acceleration = self.acceleration;

        let frame = request.unwrap_or(self.frame);
        let output = PathBuf::from(&self.output);
        let ctx = ctx.clone();
        if !preview {
            self.status = "Exporting".into();
        }
        if preview {
            self.requested = Some(frame);
        }
        #[cfg(feature = "native-media")]
        if preview {
            #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
            let target = if self.media_tab == 3 || acceleration == Acceleration::Cpu {
                None
            } else {
                crate::resident::current()
            };
            let key = (self.revision, acceleration);
            let rebuild = (self.preview_key != Some(key)).then(|| {
                (
                    self.preview_project(),
                    self.path.clone(),
                    acceleration,
                    self.preview_divisor(),
                )
            });
            self.preview_key = Some(key);
            if self
                .preview_tx
                .send(PreviewRequest {
                    rebuild,
                    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
                    target,
                    frame,
                    reply: tx,
                    ctx,
                })
                .is_err()
            {
                self.pending = None;
                self.status = "Preview worker unavailable".into();
                self.stop_playback();
            }
            return;
        }
        let p = if preview {
            self.preview_project()
        } else {
            self.p.clone()
        };
        let path = self.path.clone();
        thread::spawn(move || {
            let job = if preview {
                Job::Preview(
                    frame,
                    (|| -> anyhow::Result<image::RgbaImage> {
                        let tmp = tempfile::tempdir()?;
                        let png = tmp.path().join("preview.png");
                        render::preview_with(&p, &path, &png, frame, acceleration)?;
                        let img = image::open(png)?.to_rgba8();
                        Ok(img)
                    })()
                    .map(Preview::Pixels)
                    .map_err(|e| format!("{e:#}")),
                    None,
                )
            } else {
                Job::Export(
                    (if marked {
                        render::render_marked(&p, &path, &output, acceleration)
                    } else {
                        render::render_with(&p, &path, &output, acceleration)
                    })
                    .map_err(|e| format!("{e:#}")),
                )
            };
            let _ = tx.send(job);
            ctx.request_repaint();
        });
    }
    pub(super) fn pick_media(&mut self, ctx: &Wake, key: Option<&str>) {
        if let Some(id) = key {
            let id = id.to_owned();
            let a = &self.p.assets[&id];
            let Some(path) = rfd::FileDialog::new().pick_file() else {
                return;
            };
            let task = FileTask::Relink(path, id, a.kind);
            let _ = self.file_worker(ctx).send(task);
        } else if let Some(paths) = rfd::FileDialog::new().pick_files() {
            for path in paths {
                self.import_path(ctx, path);
            }
        }
    }
}
pub(super) fn store_pack(id: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| anyhow::anyhow!("No executable directory"))?
        .join("presets");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.json", id));
    let mut file = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)?;
    use std::io::Write;
    file.write_all(bytes)?;
    Ok(path)
}
impl Editor {
    pub(super) fn open_project(&mut self, path: PathBuf) {
        if !path.is_file() {
            self.status = "Choose a project JSON file".into();
            return;
        }
        if (!self.undo.is_empty() || !self.redo.is_empty())
            && self
                .disk
                .as_deref()
                .and_then(|d| serde_json::from_slice::<Project>(d).ok())
                .and_then(|p| serde_json::to_vec(&p).ok())
                != serde_json::to_vec(&self.p).ok()
        {
            let confirm = rfd::MessageDialog::new()
                .set_title("Open project")
                .set_description("Discard unsaved changes and open the selected project?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if confirm != rfd::MessageDialogResult::Yes {
                return;
            }
        }
        match Self::new(path) {
            Ok(editor) => {
                self.stop_playback();
                *self = editor
            }
            Err(e) => self.status = format!("Open project: {e:#}"),
        }
    }

    pub(super) fn import_path(&mut self, ctx: &Wake, path: PathBuf) {
        let tx = self.file_worker(ctx);
        let _ = tx.send(FileTask::Import(path));
        self.status = "Reading media…".into();
    }
    fn file_worker(&mut self, ctx: &Wake) -> &mpsc::Sender<FileTask> {
        &self
            .imports
            .get_or_insert_with(|| FileWorker::start(ctx.clone()))
            .tx
    }
    pub(super) fn poll_files(&mut self, ctx: &Wake) {
        if !self.exporting {
            let mut error = None;
            for _ in 0..16 {
                let Some(result) = self.imports.as_ref().and_then(|w| w.rx.try_recv().ok()) else {
                    break;
                };
                match result {
                    Ok((Some(id), asset)) => self.edit(&[Edit::RelinkAsset { id, asset }]),
                    Ok((None, asset)) => {
                        let id = self.unique("asset");
                        self.edit(&[Edit::AddAsset { id, asset }]);
                        self.media_tab = 0;
                        self.media_search.clear();
                    }
                    Err(e) => error = Some(e),
                }
                ctx.request_repaint();
            }
            if let Some(e) = error {
                self.status = e;
            }
        }
        if let Some(rx) = &self.font_scan {
            match rx.try_recv() {
                Ok(result) => {
                    self.font_scan = None;
                    match result {
                        Ok(fonts) => self.fonts = fonts,
                        Err(e) => self.status = e.to_string(),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => self.font_scan = None,
                _ => {}
            }
        }
        if self.font_scan.is_none() && self.next_scan.elapsed().as_secs() >= 5 {
            self.next_scan = web_time::Instant::now();
            let (tx, rx) = mpsc::channel();
            self.font_scan = Some(rx);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let _ = tx.send(list_fonts());
                ctx.request_repaint();
            });
        }
    }
    pub(super) fn pick_project(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Project", &["json"])
            .pick_file()
        {
            self.open_project(path)
        }
    }
}

type SourceReply = mpsc::Sender<Result<image::RgbaImage, String>>;
#[derive(Default)]
pub(super) struct SourceReader {
    #[cfg(feature = "native-media")]
    queue: Option<mpsc::Sender<(i64, SourceReply)>>,
}
impl SourceReader {
    pub(super) fn request(
        &mut self,
        ctx: &Wake,
        editor: &Editor,
        id: &str,
        tick: i64,
        tx: SourceReply,
    ) {
        #[cfg(not(feature = "native-media"))]
        source_frame(ctx, editor, id, false, tick, tx);
        #[cfg(feature = "native-media")]
        {
            // One sequential decoder per open take. The monitor issues at most
            // one request at once and drops the sender when the take closes.
            let queue = self.queue.get_or_insert_with(|| {
                let path = crate::project_root(&editor.path).join(&editor.p.assets[id].path);
                let still = editor.p.assets[id].kind == MediaKind::Image;
                let wake = ctx.clone();
                let (send, recv) = mpsc::channel::<(i64, SourceReply)>();
                thread::spawn(move || {
                    let mut animation = None;
                    let mut decoder = None;
                    while let Ok((tick, reply)) = recv.recv() {
                        let result = (|| -> anyhow::Result<_> {
                            if animation.is_none() && decoder.is_none() {
                                animation = crate::animated_image::open(&path)?;
                                if animation.is_none() {
                                    decoder =
                                        Some(crate::native_render::Source::open(&path, false)?);
                                }
                            }
                            if let Some(a) = &animation {
                                return Ok(a.frame(tick).clone());
                            }
                            let f = decoder.as_mut().unwrap().at(tick, still)?;
                            Ok(copy_frame(f))
                        })()
                        .map_err(|e| format!("{e:#}"));
                        if reply.send(result).is_err() {
                            break;
                        }
                        wake.request_repaint();
                    }
                });
                send
            });
            if queue.send((tick, tx)).is_err() {
                self.queue = None;
                ctx.request_repaint()
            }
        }
    }
}
#[cfg(feature = "native-media")]
fn copy_frame(f: &crate::native_media::DecodedFrame) -> image::RgbaImage {
    let mut img = image::RgbaImage::new(f.width(), f.height());
    for (dst, src) in img
        .as_mut()
        .chunks_exact_mut(4 * f.width() as usize)
        .zip(f.rgba().chunks_exact(f.stride()))
    {
        dst.copy_from_slice(&src[..dst.len()]);
    }
    img
}

pub(super) fn source_frame(
    ctx: &Wake,
    editor: &Editor,
    asset_id: &str,
    thumbnail: bool,
    tick: i64,
    tx: mpsc::Sender<Result<image::RgbaImage, String>>,
) {
    let asset = &editor.p.assets[asset_id];
    let path = crate::project_root(&editor.path).join(&asset.path);
    let still = asset.kind == MediaKind::Image;
    let ctx = ctx.clone();
    thread::spawn(move || {
        let result = (|| -> anyhow::Result<_> {
            if let Some(anim) = crate::animated_image::open(&path)? {
                return Ok(anim.frame(if still { 0 } else { tick }).clone());
            }
            #[cfg(feature = "native-media")]
            {
                let mut decoder = crate::native_render::Source::open(&path, false)?;
                let f = decoder.at(tick, still)?;
                Ok(copy_frame(f))
            }
            #[cfg(not(feature = "native-media"))]
            {
                let out = crate::media::command("ffmpeg")?
                    .args([
                        "-v",
                        "error",
                        "-ss",
                        &seconds(if still { 0 } else { tick }).to_string(),
                        "-i",
                    ])
                    .arg(path)
                    .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
                    .output()?;
                anyhow::ensure!(out.status.success(), "Cannot decode source");
                Ok(image::load_from_memory(&out.stdout)?.to_rgba8())
            }
        })()
        .map_err(|e| format!("{e:#}"));
        let _ = tx.send(result.map(|img| {
            if thumbnail {
                image::DynamicImage::ImageRgba8(img)
                    .thumbnail(160, 90)
                    .into_rgba8()
            } else {
                img
            }
        }));
        ctx.request_repaint();
    });
}

enum FileTask {
    Import(PathBuf),
    Relink(PathBuf, String, MediaKind),
}
pub(super) struct FileWorker {
    tx: mpsc::Sender<FileTask>,
    rx: Receiver<Result<(Option<String>, crate::Asset), String>>,
}
impl FileWorker {
    fn start(ctx: Wake) -> Self {
        let (tx, jobs) = mpsc::channel();
        let (send, rx) = mpsc::channel();
        thread::spawn(move || {
            for task in jobs {
                let (path, id, kind) = match task {
                    FileTask::Import(path) => (path, None, None),
                    FileTask::Relink(path, id, kind) => (path, Some(id), Some(kind)),
                };
                let result = probe(&path, kind)
                    .map(|asset| (id, asset))
                    .map_err(|e| format!("{} · {e:#}", path.display()));
                if send.send(result).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Self { tx, rx }
    }
}

pub(super) fn source_peaks(
    ctx: &Wake,
    editor: &Editor,
    id: &str,
    tx: mpsc::Sender<Option<waveform::Peaks>>,
) {
    let asset = &editor.p.assets[id];
    let path = crate::project_root(&editor.path).join(&asset.path);
    let duration = asset.duration;
    let ctx = ctx.clone();
    thread::spawn(move || {
        let _ = tx.send(decode_peaks(&path, duration).ok());
        ctx.request_repaint();
    });
}
fn decode_peaks(path: &std::path::Path, duration: i64) -> anyhow::Result<waveform::Peaks> {
    use std::{io::Read, process::Stdio};
    // Stream 48 kHz stereo to a fixed-size envelope. Never buffer a whole source.
    let frames = (duration.max(1) as u64).div_ceil(5);
    let bins = frames.min(16384) as usize;
    let mut values = vec![0f32; bins * 2];
    let mut proc = crate::media::command("ffmpeg")?
        .args([
            "-nostdin",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(path.canonicalize()?)
        .args([
            "-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", "48000", "-f", "f32le",
            "pipe:1",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| -> std::io::Result<u64> {
        let mut reader = std::io::BufReader::with_capacity(65536, proc.stdout.take().unwrap());
        let mut buf = [0; 8];
        let mut i = 0u64;
        loop {
            match reader.read_exact(&mut buf) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e),
            }
            if i < frames {
                let bin = (((i + 1) as u128 * bins as u128 - 1) / frames as u128) as usize;
                for channel in buf.chunks_exact(4) {
                    let v = f32::from_le_bytes(channel.try_into().unwrap());
                    if v.is_finite() {
                        values[2 * bin] = values[2 * bin].min(v.max(-1.));
                        values[2 * bin + 1] = values[2 * bin + 1].max(v.min(1.));
                    }
                }
            }
            i += 1;
        }
        Ok(i)
    })();
    if result.is_err() {
        let _ = proc.kill();
    }
    let ok = proc.wait()?.success();
    anyhow::ensure!(ok && result? > 0, "Could not decode source peaks");
    Ok(waveform::Peaks::new(duration, values))
}
