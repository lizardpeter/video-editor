//! Browser I/O only. Rust owns the workspace, project, history and selection.
use super::*;
use js_sys::{Promise, Uint8Array};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=editorHost)]
    fn host(op: &str, args: &str) -> JsValue;
    #[wasm_bindgen(js_name=editorSetWake)]
    fn set_wake(callback: JsValue);
}
fn call(op: &str, args: Value) -> JsValue {
    host(op, &args.to_string())
}
fn text(op: &str) -> String {
    host(op, "null").as_string().unwrap_or_default()
}
fn error(e: JsValue) -> String {
    js_sys::JsString::from(e)
        .as_string()
        .unwrap_or_else(|| "Browser request failed".into())
}
fn image(data: JsValue) -> Result<image::RgbaImage, String> {
    let data = data.unchecked_into::<Uint8Array>();
    let bytes = data.subarray(0, 8).to_vec();
    if bytes.len() < 8 {
        return Err("Invalid frame".into());
    }
    let w = u32::from_le_bytes(bytes[..4].try_into().unwrap());
    let h = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    image::RgbaImage::from_raw(w, h, data.subarray(8, data.length()).to_vec())
        .ok_or_else(|| "Frame size mismatch".into())
}
#[derive(Default)]
pub(super) struct SourceReader;
impl SourceReader {
    pub(super) fn request(
        &mut self,
        ctx: &Wake,
        editor: &Editor,
        id: &str,
        tick: i64,
        tx: mpsc::Sender<Result<image::RgbaImage, String>>,
    ) {
        source_frame(ctx, editor, id, false, tick, tx)
    }
}
pub(super) fn source_frame(
    ctx: &Wake,
    _: &Editor,
    asset_id: &str,
    thumbnail: bool,
    tick: i64,
    tx: mpsc::Sender<Result<image::RgbaImage, String>>,
) {
    let future = JsFuture::from(Promise::resolve(&call("source", json!([asset_id, tick]))));
    let ctx = ctx.clone();
    spawn_local(async move {
        let _ = tx.send(future.await.map_err(error).and_then(image).map(|img| {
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
pub(super) fn list_fonts() -> anyhow::Result<Vec<crate::fonts::FontInfo>> {
    Ok(serde_json::from_str(&text("fonts"))?)
}
pub(super) fn font_bytes(id: &str) -> anyhow::Result<Vec<u8>> {
    let b = call("font", json!(id));
    anyhow::ensure!(!b.is_undefined(), "Missing font");
    Ok(Uint8Array::new(&b).to_vec())
}
pub(super) fn preset_catalog() -> anyhow::Result<crate::presets::Catalog> {
    let mut catalog = crate::presets::Catalog::bundled()?;
    for p in serde_json::from_str::<Vec<crate::presets::Catalog>>(&text("presets"))? {
        catalog.merge(p)?;
    }
    Ok(catalog)
}
pub(super) fn store_pack(id: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
    let name = format!("{id}.json");
    call("preset", json!([name, std::str::from_utf8(bytes)?]));
    Ok(name.into())
}
#[derive(Default)]
pub(super) struct BrowserHost {
    revision: Option<u64>,
    pub(super) audio_active: bool,
}
#[derive(serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Event {
    Open {
        name: String,
        // Decode the original JSON separately. Serde's tagged event buffer
        // loses JSON map-key parsing for integer track IDs.
        project: String,
    },
    Import {
        id: String,
        asset: crate::Asset,
        relink: bool,
    },
    Error {
        message: String,
    },
}
pub(super) fn tracing() -> bool {
    false
}
pub(super) fn log_timings(_: std::fmt::Arguments<'_>) {}
impl Editor {
    pub(super) fn reset_renderer(&mut self) {}

    pub(super) fn poll_browser(&mut self, ctx: &Wake) {
        if self.host.audio_active {
            let f = host("clock", "null").as_f64().unwrap_or(-2.);
            if f < -1. {
                if let Some(end) = self.playback_end {
                    self.set_transport_frame(end.saturating_sub(1));
                }
                self.stop_playback();
            } else if f >= 0. {
                self.set_transport_frame(f as u64);
            }
            // Active playback is paced by GPUI.
        }
        if self.exporting || self.paint.is_some() {
            return;
        }
        let event = text("event");
        if event.is_empty() {
            return;
        }
        let result = (|| -> anyhow::Result<()> {
            match serde_json::from_str(&event)? {
                Event::Open { name, project } => {
                    let project: Project = serde_json::from_str(&project)?;
                    project.validate()?;
                    let mut next = Self::new(name.into())?;
                    next.p = project;
                    self.stop_playback();
                    host("reset", "null");
                    *self = next;
                }
                Event::Import { id, asset, relink } => {
                    let before = self.revision;
                    self.edit(&[if relink {
                        Edit::RelinkAsset {
                            id: id.clone(),
                            asset,
                        }
                    } else {
                        Edit::AddAsset {
                            id: id.clone(),
                            asset,
                        }
                    }]);
                    call("accept", json!([id, self.revision != before]));
                    self.media_tab = 0;
                    self.media_search.clear();
                }
                Event::Error { message } => self.status = message,
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.status = e.to_string();
        }
        ctx.request_repaint();
    }
    pub(super) fn sync_browser(&mut self) {
        if self.host.revision != Some(self.revision) {
            match serde_json::to_string(&self.p) {
                Ok(json) => {
                    host("sync", &json);
                    self.host.revision = Some(self.revision);
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    pub(super) fn launch(&mut self, ctx: &Wake, request: Option<u64>, marked: bool) {
        let preview = request.is_some();
        if self.pending.is_some() {
            return;
        }
        self.sync_browser();
        let frame = request.unwrap_or(self.frame);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.exporting = !preview;
        if preview {
            self.metrics.request();
        }
        if preview {
            self.requested = Some(frame);
        } else {
            self.status = "Exporting".into();
        }
        let future = JsFuture::from(Promise::resolve(&call(
            if preview { "preview" } else { "export" },
            json!([
                frame,
                format!("{:?}", self.acceleration).to_lowercase(),
                marked,
                self.output,
                preview.then(|| (self.preview_size(), self.preview_divisor()))
            ]),
        )));
        spawn_local(async move {
            let result = future.await.map_err(error);
            let job = if preview {
                Job::Preview(frame, result.and_then(image).map(Preview::Pixels), None)
            } else {
                Job::Export(result.map(|_| ()))
            };
            let _ = tx.send(job);
            ctx.request_repaint();
        });
    }
    pub(super) fn pick_project(&mut self) {
        host("open", "null");
    }
    pub(super) fn pick_media(&mut self, _ctx: &Wake, id: Option<&str>) {
        call("pick", json!(id));
    }
    pub(super) fn save(&mut self) {
        self.sync_browser();
        call("save", json!(self.path));
        self.status = "Project download requested".into();
    }
    pub(super) fn more_tools(&mut self) {
        self.stop_playback();
        self.sync_browser();
        host("tools", "null");
    }
    pub(super) fn stop_audio(&mut self) {
        if self.host.audio_active {
            host("stop", "null");
            self.host.audio_active = false;
        }
    }
    pub(super) fn start_audio(&mut self) -> bool {
        self.sync_browser();
        let source = self.monitor.as_ref().map(|m| m.id.as_str());
        self.host.audio_active = call(
            "play",
            json!([self.transport_frame(), source, self.playback_end]),
        )
        .as_bool()
        .unwrap_or(false);
        self.host.audio_active
    }
}
#[wasm_bindgen]
pub async fn start_workspace() -> Result<(), JsValue> {
    let mut editor =
        Editor::new("project.json".into()).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let draft = text("draft");
    if !draft.is_empty() {
        let p: Project =
            serde_json::from_str(&draft).map_err(|e| JsValue::from_str(&e.to_string()))?;
        p.validate()
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        editor.p = p;
    }
    editor.sync_browser();

    view::open(editor, gpui_platform::single_threaded_web());
    Ok(())
}
pub(super) fn register(ctx: Wake) {
    let wake = Closure::<dyn Fn()>::new(move || ctx.request_repaint());
    set_wake(wake.into_js_value());
}

pub(super) fn source_peaks(
    ctx: &Wake,
    _editor: &Editor,
    id: &str,
    tx: mpsc::Sender<Option<waveform::Peaks>>,
) {
    let future = JsFuture::from(Promise::resolve(&call("peaks", json!(id))));
    let ctx = ctx.clone();
    spawn_local(async move {
        let peaks = future.await.ok().and_then(|result| {
            let data = js_sys::Array::from(&result);
            let frames = data.get(0).as_f64()? as i64;
            let values = js_sys::Float32Array::new(&data.get(1)).to_vec();
            (frames > 0 && !values.is_empty()).then(|| waveform::Peaks::new(frames * 5, values))
        });
        let _ = tx.send(peaks);
        ctx.request_repaint();
    });
}
