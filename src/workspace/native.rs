use super::*;
use crate::{probe, render};
use std::thread;
#[cfg(feature = "native-media")]
pub(super) struct PreviewRequest {
    rebuild: Option<(Project, PathBuf, Acceleration)>,
    frame: u64,
    reply: mpsc::Sender<Job>,
    ctx: egui::Context,
}
#[cfg(feature = "native-media")]
pub(super) fn preview_worker() -> mpsc::Sender<PreviewRequest> {
    let (tx, rx) = mpsc::channel::<PreviewRequest>();
    thread::spawn(move || {
        let mut session: Option<crate::native_render::Session> = None;

        while let Ok(req) = rx.recv() {
            let result = (|| -> anyhow::Result<egui::ColorImage> {
                if let Some((project, path, mode)) = req.rebuild {
                    session = Some(crate::native_render::Session::new(&project, &path, mode)?);
                }
                let img = session
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("Refresh the preview"))?
                    .frame(req.frame)?;
                Ok(egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                ))
            })()
            .map_err(|e| format!("{e:#}"));
            if result.is_err() {
                session = None;
            }
            let _ = req.reply.send(Job::Preview(req.frame, result));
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
impl Editor {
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
    pub(super) fn launch(&mut self, ctx: &egui::Context, preview: bool, marked: bool) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let acceleration = self.acceleration;

        let frame = self.frame;
        let output = PathBuf::from(&self.output);
        let ctx = ctx.clone();
        self.status = if preview { "Previewing" } else { "Exporting" }.into();
        if preview {
            self.requested = Some(frame);
        }
        #[cfg(feature = "native-media")]
        if preview {
            let key = (self.revision, acceleration);
            let rebuild = (self.preview_key != Some(key))
                .then(|| (self.p.clone(), self.path.clone(), acceleration));
            self.preview_key = Some(key);
            if self
                .preview_tx
                .send(PreviewRequest {
                    rebuild,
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
        let p = self.p.clone();
        let path = self.path.clone();
        thread::spawn(move || {
            let job = if preview {
                Job::Preview(
                    frame,
                    (|| -> anyhow::Result<egui::ColorImage> {
                        let tmp = tempfile::tempdir()?;
                        let png = tmp.path().join("preview.png");
                        render::preview_with(&p, &path, &png, frame, acceleration)?;
                        let img = image::open(png)?.to_rgba8();
                        Ok(egui::ColorImage::from_rgba_unmultiplied(
                            [img.width() as usize, img.height() as usize],
                            img.as_raw(),
                        ))
                    })()
                    .map_err(|e| format!("{e:#}")),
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
    pub(super) fn pick_media(&mut self, key: Option<&str>) {
        if let Some(id) = key {
            let id = id.to_owned();
            let a = &self.p.assets[&id];
            let Some(path) = rfd::FileDialog::new().pick_file() else {
                return;
            };
            match probe(&path, Some(a.kind)) {
                Ok(asset) => self.edit(&[Edit::RelinkAsset {
                    id: id.clone(),
                    asset,
                }]),
                Err(e) => self.status = e.to_string(),
            }
        } else if let Some(paths) = rfd::FileDialog::new().pick_files() {
            for path in paths {
                self.import_path(path);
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

    pub(super) fn import_path(&mut self, path: PathBuf) {
        match probe(&path, None) {
            Ok(asset) => {
                let id = self.unique("asset");
                self.edit(&[Edit::AddAsset { id, asset }]);
                self.media_tab = 0;
                self.media_search.clear();
            }
            Err(e) => self.status = format!("Import: {e:#}"),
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

pub(super) fn source_frame(
    ctx: &egui::Context,
    editor: &Editor,
    c: &Clip,
    tick: i64,
    tx: mpsc::Sender<Result<image::RgbaImage, String>>,
) {
    let asset = &editor.p.assets[&c.asset];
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
                let mut img = image::RgbaImage::new(f.width(), f.height());
                for (dst, src) in img
                    .as_mut()
                    .chunks_exact_mut(4 * f.width() as usize)
                    .zip(f.rgba().chunks_exact(f.stride()))
                {
                    dst.copy_from_slice(&src[..dst.len()]);
                }
                Ok(img)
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
        let _ = tx.send(result);
        ctx.request_repaint();
    });
}
