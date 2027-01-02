//! Platform-independent GPUI application shell and event routing.
use super::design::{emblem, glow, heading, symbol, wash};
use super::{form, timeline, widgets, Acceleration, Edit, Editor, Page, TICKS_PER_SECOND};
use editor_interface::Action;
use gpui::{prelude::*, *};
use std::{
    borrow::Cow,
    sync::{Arc, Mutex},
};
#[derive(Clone)]
pub(super) struct Wake {
    tx: async_channel::Sender<()>,
    retired: Arc<Mutex<Vec<Arc<RenderImage>>>>,
}
impl Wake {
    pub fn request_repaint(&self) {
        let _ = self.tx.try_send(());
    }
}
#[derive(Clone)]
pub(super) struct Texture(Arc<Picture>);
struct Picture(
    Arc<RenderImage>,
    Wake,
    #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
    #[allow(dead_code)] // keep registration alive until GPUI retires the image
    Option<gpui_renderer_wgpu::resident::Registration>,
);
impl Drop for Picture {
    fn drop(&mut self) {
        self.1.retired.lock().unwrap().push(self.0.clone());
    }
}
impl Texture {
    pub fn image(&self) -> Arc<RenderImage> {
        self.0 .0.clone()
    }
}
pub(super) fn texture(mut rgba: image::RgbaImage, wake: &Wake) -> Texture {
    for p in rgba.as_mut().chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Texture(Arc::new(Picture(
        Arc::new(RenderImage::new([image::Frame::new(rgba)])),
        wake.clone(),
        #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
        None,
    )))
}
#[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
pub(super) fn device_texture(
    frame: Arc<gpui_renderer_wgpu::resident::Frame>,
    wake: &Wake,
) -> Texture {
    // GPUI identifies the image by id. The atlas supplies the real tile dimensions.
    let image = Arc::new(RenderImage::new([image::Frame::new(
        image::RgbaImage::new(1, 1),
    )]));
    let registration = frame.register(image.id);
    Texture(Arc::new(Picture(image, wake.clone(), Some(registration))))
}
pub(super) fn row() -> Div {
    div().flex().flex_row().items_center()
}
pub(super) fn column() -> Div {
    div().flex().flex_col()
}
pub(super) fn panel() -> Div {
    column()
        .min_h_0()
        .min_w_0()
        .rounded(px(17.))
        .border_1()
        .border_color(rgba(0x7d9eff45))
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(0x162749), 0.),
            linear_color_stop(rgb(0x0e162c), 1.),
        ))
        .overflow_hidden()
}
pub(super) fn button(
    id: String,
    label: impl Into<SharedString>,
    primary: bool,
    active: bool,
) -> Stateful<Div> {
    let label = label.into();
    let mut b = row()
        .id(SharedString::from(id))
        .flex_none()
        .justify_center()
        .px(px(10.))
        .h(px(32.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .rounded(px(9.))
        .cursor_pointer()
        .text_color(rgb(0xe1ebff))
        .gap(px(6.));
    let icon = match label.as_ref() {
        "+   Import media" => Some("plus"),
        "Save project" => Some("save"),
        "Open project" => Some("folder"),
        "Export MP4" => Some("upload"),
        _ => None,
    };
    if let Some(name) = icon {
        b = b.child(symbol(name, 16., 0xf1f7ff));
    }
    if !label.is_empty() {
        b = b.child(div().truncate().child(if label.starts_with("+   ") {
            SharedString::from("Import media")
        } else {
            label
        }))
    }
    if primary {
        b = b
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x508fff), 0.),
                linear_color_stop(rgb(0x1c55fa), 1.),
            ))
            .text_color(rgb(0xffffff))
            .shadow(vec![glow(0x215aff61, 18.)])
            .hover(|s| s.bg(rgb(0x468cff)))
    } else {
        b = b
            .bg(if active {
                rgba(0x3264d97f)
            } else {
                rgba(0x5878be2e)
            })
            .border_1()
            .border_color(if active {
                rgba(0x619dff66)
            } else {
                rgba(0x96b8ff22)
            })
            .hover(|s| s.bg(rgb(0x304667)))
    }
    b.active(|d| d.bg(rgb(0x3266c8)))
}
pub(super) struct Workspace {
    pub editor: Editor,
    pub wake: Wake,
    pub controls: form::State,
    focus: FocusHandle,
    pub drag: Option<timeline::Drag>,
    pub track_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub mask_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub painting: bool,
    pub drag_start: Option<f32>,
    pub scrub_revision: Option<u64>,
    preferred: [f32; 3],
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub resize: Option<(u8, f32, f32)>,
    pub ruler: bool,
    pub guide: u8,
    pub cinema: bool,
    pub dock: u8,
    pub width: f32,
}
#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "project.json".into());
    let editor = Editor::new(path).inspect_err(|err| {
        rfd::MessageDialog::new()
            .set_title("Could not open project")
            .set_description(format!("{err:#}"))
            .show();
    })?;
    open(editor, gpui_platform::application());
    Ok(())
}
pub(super) fn open(editor: Editor, app: Application) {
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let fonts: [&'static [u8]; 3] = [
                include_bytes!("../../web/type/Geist-Regular.ttf"),
                include_bytes!("../../web/type/Geist-Medium.ttf"),
                include_bytes!("../../web/type/Geist-SemiBold.ttf"),
            ];
            if let Err(err) = cx
                .text_system()
                .add_fonts(fonts.into_iter().map(Cow::Borrowed).collect())
            {
                eprintln!("Font load failed {err:#}");
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1380.), px(850.)), cx)),
                window_min_size: Some(size(px(1040.), px(660.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Video Editor".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = cx.open_window(options, move |window, cx| {
                cx.new(|cx| Workspace::new(editor, window, cx))
            });
            cx.activate(true);
            cx.spawn(async move |cx| {
                if let Err(err) = opening.await {
                    eprintln!("Failed to open workspace {err:#}");
                    let _ = cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
impl Workspace {
    fn new(editor: Editor, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tx, rx) = async_channel::bounded(1);
        let wake = Wake {
            tx,
            retired: Default::default(),
        };
        #[cfg(target_arch = "wasm32")]
        super::browser::register(wake.clone());
        cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        #[cfg(not(target_arch = "wasm32"))]
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(5))
                .await;
            if this
                .update(cx, |s, cx| {
                    s.editor.poll_files(&s.wake);
                    cx.notify()
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            editor,
            wake,
            focus,
            controls: Default::default(),
            drag: None,
            track_bounds: Default::default(),
            mask_bounds: Default::default(),
            painting: false,
            drag_start: None,
            scrub_revision: None,
            preferred: [272., 322., 250.],
            left: 272.,
            right: 322.,
            bottom: 250.,
            resize: None,
            ruler: false,
            guide: 0,
            cinema: false,
            dock: 0,
            width: 1380.,
        }
    }
    pub fn control(&mut self, key: &str, cx: &mut Context<Self>) {
        self.controls.click = Some(key.into());
        self.controls.focus = None;
        cx.notify()
    }
    pub fn max(&self) -> u64 {
        let p = &self.editor.p;
        ((p.duration as i128 * p.fps.num as i128 - 1)
            / (TICKS_PER_SECOND as i128 * p.fps.den as i128))
            .clamp(0, u64::MAX as i128) as u64
    }
    pub fn tool(
        &self,
        cx: &mut Context<Self>,
        id: &'static str,
        label: impl Into<SharedString>,
        primary: bool,
        active: bool,
    ) -> Stateful<Div> {
        button(id.to_owned(), label, primary, active)
            .on_click(cx.listener(move |s, _, _, cx| s.command(id, cx)))
    }
    fn command(&mut self, cmd: &str, cx: &mut Context<Self>) {
        self.controls.focus = None;
        let max = self.max();
        let e = &mut self.editor;
        if e.monitor.is_some() {
            e.monitor_action(cmd);
            if e.monitor.is_none() {
                self.dock = 0;
            }
            cx.notify();
            return;
        }
        if e.paint.is_some() {
            e.mask_action(cmd, &self.wake);
            cx.notify();
            return;
        }
        if e.exporting && cmd != "save" {
            return;
        }
        match cmd {
            "dock-left" | "dock-right" => {
                let side = if cmd == "dock-left" { 1 } else { 2 };
                self.dock = if self.dock == side { 0 } else { side };
            }
            "open" => e.pick_project(),
            "save" => e.save(),
            "undo" | "redo" => e.restore_history(cmd == "redo"),
            "import" => e.pick_media(&self.wake, None),
            "export" | "marked" => {
                e.stop_playback();
                if e.pending.is_none() {
                    e.launch(&self.wake, None, cmd == "marked")
                } else {
                    e.status = "Preview finishing, retry export".into()
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            "browse" => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("output.mp4")
                    .add_filter("Video", &["mp4"])
                    .save_file()
                {
                    e.output = path.to_string_lossy().into_owned()
                }
            }
            #[cfg(target_arch = "wasm32")]
            "more" => e.more_tools(),
            "backend" => {
                e.acceleration = match e.acceleration {
                    Acceleration::Cpu => Acceleration::Gpu,
                    Acceleration::Gpu => Acceleration::Auto,
                    _ => Acceleration::Cpu,
                };
                e.stop_playback();
                e.clear_previews();
            }
            "refresh" => {
                e.clear_previews();
            }
            "audio" => {
                e.stop_playback();
                e.audio_enabled = !e.audio_enabled
            }
            "quality" => e.cycle_quality(),
            "cache-range" => e.cache_range(),
            "play-range" => {
                if let Some(range) = e.p.timeline_range {
                    e.stop_playback();
                    e.frame = crate::timeline_tools::frame_at(e.p.fps, range.start, max);
                    let end = crate::timeline_tools::frame_at(e.p.fps, range.end, max + 1);
                    if end > e.frame {
                        e.playback_end = Some(end);
                        e.start_playback();
                    }
                } else {
                    e.status = "Mark In and Out to review a range".into()
                }
            }
            "page-edit" | "page-create" | "page-color" | "generator" | "templates" | "media"
            | "create" | "project" | "scopes" | "clip" | "captions" => e.navigate(cmd),
            "play" => {
                if e.is_playing() {
                    e.stop_playback()
                } else {
                    if e.frame >= max {
                        e.frame = 0
                    }
                    e.start_playback()
                }
            }
            "first" | "prev" | "next" | "last" => {
                e.stop_playback();
                e.frame = match cmd {
                    "first" => 0,
                    "prev" => e.frame.saturating_sub(1),
                    "next" => e.frame.saturating_add(1).min(max),
                    _ => max,
                }
            }
            "split" | "delete" | "duplicate" => {
                if let Some(id) = e.selected.clone() {
                    e.action(
                        &id,
                        match cmd {
                            "split" => Action::Split {
                                frame: e.frame,
                                new_id: e.unique("clip"),
                            },
                            "duplicate" => Action::Duplicate {
                                new_id: e.unique("clip"),
                            },
                            _ => Action::Remove,
                        },
                    )
                }
            }
            "snap" => e.timeline_snap = !e.timeline_snap,
            "fit" | "in" | "out" => {
                let z = match cmd {
                    "in" => e.timeline_zoom * 1.5,
                    "out" => e.timeline_zoom / 1.5,
                    _ => 1.,
                };
                e.set_zoom(z);
            }
            "cut-prev" | "cut-next" | "cue-prev" | "cue-next" => {
                e.stop_playback();
                if let Some(f) = crate::timeline_tools::adjacent(
                    &e.p,
                    e.frame,
                    max,
                    cmd.ends_with("next"),
                    cmd.starts_with("cue"),
                ) {
                    e.frame = f;
                } else {
                    e.status = "No further edit point or marker".into();
                }
            }
            "marker" | "mark-in" | "mark-out" | "clear-range" => {
                let op = match cmd {
                    "marker" => crate::timeline_tools::toggle_marker(&e.p, e.frame),
                    "clear-range" => Ok(Edit::SetTimelineRange { range: None }),
                    _ => crate::timeline_tools::mark(&e.p, e.frame, cmd == "mark-out"),
                };
                match op {
                    Ok(edit) => e.edit(&[edit]),
                    Err(error) => e.status = error.to_string(),
                }
            }
            "trim-mode" => {
                use crate::assembly::Trim::*;
                e.trim_mode = match e.trim_mode {
                    Slip => Roll,
                    Roll => Slide,
                    Slide => Slip,
                };
                e.status = match e.trim_mode {
                    Slip => "Slip · change source frames inside the selected clip",
                    Roll => "Roll · move the cut after the selected clip",
                    Slide => "Slide · shift the selected clip between its neighbors",
                }
                .into()
            }
            "trim-left" | "trim-right" | "trim-back" | "trim-forward" => {
                if let Some(id) = &e.selected {
                    let n = if matches!(cmd, "trim-back" | "trim-forward") {
                        10
                    } else {
                        1
                    };
                    let step = e.p.fps.frame_tick(n).unwrap_or(0);
                    let delta = if matches!(cmd, "trim-left" | "trim-back") {
                        -step
                    } else {
                        step
                    };
                    e.edit(&[Edit::PrecisionTrim {
                        id: id.clone(),
                        kind: e.trim_mode,
                        delta,
                    }]);
                } else {
                    e.status = "Select a clip for precision trimming".into()
                }
            }
            "ripple" => {
                if let Some(id) = &e.selected {
                    match crate::timeline_tools::ripple_delete(&e.p, id) {
                        Ok(ops) => {
                            let rev = e.revision;
                            e.edit(&ops);
                            if e.revision != rev {
                                e.selected = None
                            }
                        }
                        Err(error) => e.status = error.to_string(),
                    }
                } else {
                    e.status = "Select a clip to ripple delete".into();
                }
            }
            "trim-in" | "trim-out" => {
                if let Some(c) =
                    e.p.clips
                        .iter()
                        .find(|c| Some(&c.id) == e.selected.as_ref())
                {
                    let tick = e.p.fps.frame_tick(e.frame).unwrap_or(0);
                    let end = c.start + c.duration;
                    if c.start < tick && tick < end {
                        let (start, end) = if cmd == "trim-in" {
                            (tick, end)
                        } else {
                            (c.start, tick)
                        };
                        e.edit(&[Edit::TrimWindow {
                            id: c.id.clone(),
                            start,
                            end,
                        }]);
                    } else {
                        e.status = "Place the playhead inside the selected clip".into();
                    }
                }
            }
            "guides" => self.guide = (self.guide + 1) % 3,
            "cinema" => self.cinema = !self.cinema,
            "cancel" => {
                self.cinema = false;
                self.drag = None;
                self.ruler = false;
                self.dock = 0;
            }
            "stop" => e.stop_playback(),
            "start" => {
                if !e.is_playing() {
                    if e.frame >= max {
                        e.frame = 0
                    };
                    e.start_playback()
                }
            }
            _ => (),
        }
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        let k = ks.key.as_str();
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        if let Some(mut f) = self.controls.focus.take() {
            cx.notify();
            if k == "escape" {
                return;
            }
            if k == "tab" || (k == "enter" && !(f.multiline && ks.modifiers.shift)) {
                if f.numeric {
                    self.controls.input = Some((f.id, f.text))
                }
                return;
            }
            let before = f.text.clone();
            match (ctrl, k) {
                (true, "a") => f.select_all(),
                (true, "c" | "x") if !f.selected().is_empty() => {
                    cx.write_to_clipboard(ClipboardItem::new_string(f.selected().to_owned()));
                    if k == "x" {
                        f.replace("")
                    }
                }
                (true, "v") => {
                    if let Some(s) = cx.read_from_clipboard().and_then(|x| x.text()) {
                        f.replace(&s)
                    }
                }
                (_, "left" | "right" | "home" | "end") => f.navigate(k, ks.modifiers.shift),
                (_, "backspace" | "delete") => f.remove(k == "backspace"),
                (false, "enter") => f.replace("\n"),
                (false, _) => {
                    if let Some(c) = ks.key_char.as_deref() {
                        f.replace(c)
                    } else if k == "space" {
                        f.replace(" ")
                    } else if k.chars().count() == 1 {
                        f.replace(k)
                    }
                }
                _ => (),
            }
            if !f.numeric && f.text != before {
                self.controls.input = Some((f.id.clone(), f.text.clone()))
            }
            self.controls.focus = Some(f);
            return;
        }
        let id = match (ctrl, k) {
            (true, "s") => "save",
            (true, "z") if ks.modifiers.shift => "redo",
            (true, "z") => "undo",
            (true, "y") => "redo",
            (true, "o") => "open",
            (false, "enter") if self.editor.monitor.is_some() => "insert-source",
            (false, "f9" | "v") if self.editor.monitor.is_some() => "insert",
            (false, "f10" | "w") if self.editor.monitor.is_some() => "overwrite",
            (false, "t") if self.editor.monitor.is_some() => "target",
            (false, "t") => "trim-mode",
            (false, "<") => "trim-back",
            (false, ">") => "trim-forward",
            (false, ",") if ks.modifiers.shift => "trim-back",
            (false, ".") if ks.modifiers.shift => "trim-forward",
            (false, ",") => "trim-left",
            (false, ".") => "trim-right",
            (false, "space") if ks.modifiers.shift => "play-range",
            (false, "q") => "quality",
            (false, "r") if ks.modifiers.shift => "cache-range",
            (false, "space") => "play",
            (false, "left") => "prev",
            (false, "right") => "next",
            (false, "home") => "first",
            (false, "end") => "last",
            (false, "b") | (true, "b") => "split",
            (false, "k") => "stop",
            (false, "l") => "start",
            (false, "up") if ks.modifiers.shift => "cue-prev",
            (false, "down") if ks.modifiers.shift => "cue-next",
            (false, "up") => "cut-prev",
            (false, "down") => "cut-next",
            (false, "m") => "marker",
            (false, "i" | "o" | "x") if ks.modifiers.alt => "clear-range",
            (false, "i") => "mark-in",
            (false, "o") => "mark-out",
            (false, "[") => "trim-in",
            (false, "]") => "trim-out",
            (false, "n") => "snap",
            (false, "g") => "guides",
            (false, "f") => "cinema",
            (false, "=" | "+") => "in",
            (false, "-") => "out",
            (false, "0") => "fit",
            (false, "delete" | "backspace") if ks.modifiers.shift => "ripple",
            (false, "delete" | "backspace") => "delete",
            (false, "escape") => "cancel",
            _ => return,
        };
        self.command(id, cx);
    }
    fn motion(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if self.source_drag(e.position, false) {
            cx.notify();
            return;
        }
        let x = f32::from(e.position.x);
        let y = f32::from(e.position.y);
        if let Some((i, start, old)) = self.resize {
            let width = f32::from(w.viewport_size().width);
            let height = f32::from(w.viewport_size().height);
            let paired = width >= 1020.;
            self.preferred[i as usize] = match i {
                0 => (old + x - start).clamp(
                    246.,
                    (width - 408. - if paired { self.right } else { 0. }).clamp(246., 475.),
                ),
                1 => (old + start - x).clamp(
                    275.,
                    (width - 408. - if paired { self.left } else { 0. }).clamp(275., 490.),
                ),
                _ => (old + start - y).clamp(143., (height - 419.).max(143.)),
            };
            cx.notify();
        } else if let Some((key, from, value, step)) = &self.controls.scrub {
            if (x - from).abs() > 2. || self.drag_start.is_some() {
                self.drag_start = Some(x);
                self.controls.input = Some((
                    key.clone(),
                    (value + f64::from(x - from) * step).to_string(),
                ));
                cx.notify();
            }
        } else if self.painting {
            self.stroke(e.position);
            cx.notify()
        } else if self.drag.is_some() || self.ruler {
            self.move_clip(e.position, e.modifiers.shift, false);
            cx.notify()
        }
    }
    fn release(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.source_drag(e.position, true) {
            cx.notify();
            return;
        }
        if let Some((key, _, v, _)) = self.controls.scrub.take() {
            if self.drag_start.take().is_none() {
                self.controls.focus = Some(super::field::Field::new(
                    key,
                    v.to_string(),
                    true,
                    false,
                    64,
                ));
            }
        }
        if self.drag.is_some() || self.ruler {
            self.move_clip(e.position, e.modifiers.shift, true);
        }
        if self.painting {
            self.stroke(e.position);
            self.painting = false;
            self.editor.end_stroke();
        }
        self.resize = None;
        cx.notify()
    }
    fn handle(&self, i: u8, cx: &mut Context<Self>) -> Div {
        let d = if i == 2 {
            div().w_full().h(px(12.)).cursor_row_resize()
        } else {
            div().h_full().w(px(12.)).cursor_col_resize()
        };
        d.flex_none().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, e: &MouseDownEvent, _, _| {
                s.resize = Some(match i {
                    0 => (i, e.position.x.into(), s.left),
                    1 => (i, e.position.x.into(), s.right),
                    _ => (i, e.position.y.into(), s.bottom),
                })
            }),
        )
    }
}
fn caption(t: impl Into<SharedString>) -> Div {
    div()
        .text_color(rgb(0x99aeca))
        .text_size(px(12.))
        .child(t.into())
}
impl Workspace {
    fn header(&self, cx: &mut Context<Self>) -> Div {
        let e = &self.editor;
        let title = e
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let small = self.width < 1020.;
        let tight = self.width < 720.;
        let mut bar = row()
            .h(px(if tight { 54. } else { 68. }))
            .flex_none()
            .gap(px(if tight { 4. } else { 8. }))
            .px_1()
            .child(
                row()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .size(px(34.))
                            .flex_none()
                            .bg(wash(0x508cff, 0x3433de))
                            .rounded(px(11.))
                            .shadow(vec![glow(0x214ffc99, 24.)])
                            .child(symbol("logo", 34., 0xffffff)),
                    )
                    .when(!small, |d| {
                        d.child(
                            div()
                                .text_size(px(19.))
                                .font_weight(FontWeight::BOLD)
                                .child("Video Editor"),
                        )
                        .child(div().w(px(1.)).h(px(20.)).mx_2().bg(rgba(0x7e9ddb59)))
                    })
                    .when(!tight, |d| d.child(caption(title).truncate().flex_1())),
            );
        if small {
            for (id, label, side) in [("dock-left", "Media", 1), ("dock-right", "Inspector", 2)] {
                bar = bar.child(
                    self.tool(cx, id, label, self.dock == side, false)
                        .px(px(8.)),
                );
            }
        } else {
            let mut nav = row()
                .rounded(px(14.))
                .p(px(4.))
                .bg(rgba(0x060d20ee))
                .gap_1()
                .border_1()
                .border_color(rgba(0x719fe02b));
            for (id, label, icon, active) in [
                ("page-edit", "Edit", "edit", e.page == Page::Edit),
                ("page-create", "Create", "create", e.page == Page::Create),
                ("page-color", "Color", "color", e.page == Page::Color),
            ] {
                let mut item = self
                    .tool(cx, id, "", active, false)
                    .w(px(if self.width < 1150. { 79. } else { 105. }))
                    .h(px(34.))
                    .px_0()
                    .child(symbol(icon, 15., if active { 0xffffff } else { 0xaec3eb }))
                    .child(label);
                if !active {
                    item = item
                        .bg(transparent_black())
                        .border_0()
                        .text_color(rgb(0xbecdec))
                }
                nav = nav.child(item);
            }
            bar = bar.child(nav);
        }
        let mut commands = row()
            .flex_1()
            .justify_end()
            .gap(px(if tight { 4. } else { 8. }));
        if !tight {
            for (id, enabled) in [("undo", !e.undo.is_empty()), ("redo", !e.redo.is_empty())] {
                commands = commands.child(
                    self.tool(cx, id, "", false, false)
                        .w(px(32.))
                        .px_0()
                        .bg(transparent_black())
                        .border_0()
                        .opacity(if enabled { 1. } else { 0.48 })
                        .child(symbol(id, 19., 0xeef5ff)),
                );
            }
        }
        let short = self.width < 1160.;
        bar.child(
            commands
                .child(self.tool(
                    cx,
                    "save",
                    if short { "Save" } else { "Save project" },
                    false,
                    false,
                ))
                .child(self.tool(
                    cx,
                    "open",
                    if short { "Open" } else { "Open project" },
                    true,
                    false,
                )),
        )
    }
    fn side(&mut self, left: bool, cx: &mut Context<Self>) -> Div {
        let e = &mut self.editor;
        let (title, w, tab, items): (_, _, _, &[(&'static str, &'static str)]) = if left {
            (
                "Media pool",
                self.left,
                e.media_tab,
                &[
                    ("media", "Media"),
                    ("create", "Create"),
                    ("project", "Project"),
                    ("scopes", "Scopes"),
                ],
            )
        } else if self.width >= 1020. && e.page == Page::Create {
            (
                "Create",
                self.right,
                e.create_tab,
                &[("generator", "Generator"), ("templates", "Templates")],
            )
        } else if self.width >= 1020. && e.page == Page::Color {
            ("Color", self.right, 0, &[])
        } else {
            (
                "Inspector",
                self.right,
                e.inspector_tab,
                &[("clip", "Clip"), ("captions", "Captions")],
            )
        };
        let w = if self.width < 720. {
            self.width - 12.
        } else {
            w
        };
        let key = format!(
            "{title}-{tab}-{}",
            if left {
                ""
            } else {
                e.selected.as_deref().unwrap_or("")
            }
        );
        let mut ui = form::Form::new(cx, &mut self.controls, key.clone(), w - 28.);
        let idle = !e.exporting;
        if left {
            e.library(&mut ui, &self.wake, idle)
        } else {
            match e.page {
                _ if self.width < 1020. => e.inspector(&mut ui, &self.wake, idle),
                Page::Edit => e.inspector(&mut ui, &self.wake, idle),
                Page::Create if e.create_tab == 0 => e.generator_controls(&mut ui, idle),
                Page::Create => e.template_controls(&mut ui, idle),
                Page::Color => e.grade(&mut ui, idle),
            }
        }
        let nodes = ui.finish();
        let mut tabs = row()
            .bg(rgb(0x0a1228))
            .p(px(3.))
            .rounded_lg()
            .gap(px(2.))
            .flex_none();
        for (i, (id, label)) in items.iter().enumerate() {
            let on = i == tab as usize;
            let mut b = self
                .tool(cx, id, *label, false, on)
                .flex_1()
                .min_w_0()
                .px_0()
                .text_size(px(12.5))
                .h(px(29.));
            if !on {
                b = b.border_0().bg(rgb(0x0a1228)).text_color(rgb(0xa6b7d0))
            }
            tabs = tabs.child(b)
        }
        panel()
            .w(px(w))
            .h_full()
            .flex_none()
            .p(px(13.))
            .gap(px(12.))
            .child(
                row()
                    .justify_between()
                    .child(heading(if left { "folder" } else { "inspector" }, title))
                    .when(left, |d| {
                        d.child(caption(format!(
                            "{} source{}",
                            self.editor.p.assets.len(),
                            if self.editor.p.assets.len() == 1 {
                                ""
                            } else {
                                "s"
                            }
                        )))
                    }),
            )
            .when(!items.is_empty(), |d| d.child(tabs))
            .child(
                column()
                    .id(SharedString::from(key))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap(px(7.))
                    .children(nodes),
            )
    }
    fn viewer(&self, cx: &mut Context<Self>) -> Div {
        let e = &self.editor;
        let mut surface = column()
            .relative()
            .bg(rgb(0x05080f))
            .flex_1()
            .min_h_0()
            .rounded_md()
            .overflow_hidden()
            .items_center()
            .justify_center();
        if let Some(t) = &e.texture {
            let image = t.image();
            let (width, height) = (e.p.width as f32, e.p.height as f32);
            let guide = self.guide;
            surface = surface.child(
                canvas(
                    |_, _, _| (),
                    move |b, _, window, _| {
                        let fit = (f32::from(b.size.width) / width)
                            .min(f32::from(b.size.height) / height);
                        let target = Bounds::centered_at(
                            b.center(),
                            size(px(width * fit), px(height * fit)),
                        );
                        if let Err(error) =
                            window.paint_image(b, target, Default::default(), image, 0, false)
                        {
                            eprintln!("Preview presentation failed: {error:#}");
                        }
                        if guide != 0 {
                            let line = |x: f32, y: f32, dx: f32, dy: f32| {
                                let w = f32::from(target.size.width);
                                let h = f32::from(target.size.height);
                                fill(
                                    Bounds::new(
                                        target.origin + point(px(x * w), px(y * h)),
                                        size(px((dx * w).max(1.)), px((dy * h).max(1.))),
                                    ),
                                    rgba(0xffffff8f),
                                )
                            };
                            if guide == 1 {
                                for k in [1. / 3., 2. / 3.] {
                                    window.paint_quad(line(k, 0., 0., 1.));
                                    window.paint_quad(line(0., k, 1., 0.));
                                }
                            } else {
                                for k in [0.05, 0.1] {
                                    for j in [k, 1. - k] {
                                        window.paint_quad(line(j, k, 0., 1. - 2. * k));
                                        window.paint_quad(line(k, j, 1. - 2. * k, 0.));
                                    }
                                }
                            }
                        }
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            );
        } else if e.p.clips.is_empty() && e.p.captions.is_empty() {
            surface = surface
                .bg(wash(0x102754, 0x090e23))
                .child(
                    div()
                        .absolute()
                        .top(px(-128.))
                        .right(px(-70.))
                        .size(px(160.))
                        .rounded_full()
                        .shadow(vec![glow(0x07c8ff55, 145.)]),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(-150.))
                        .left(px(-60.))
                        .size(px(185.))
                        .rounded_full()
                        .shadow(vec![glow(0x5852ff9a, 160.)]),
                )
                .child(
                    column()
                        .items_center()
                        .gap(px(10.))
                        .child(emblem())
                        .child(
                            div()
                                .text_size(px(22.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Start your edit"),
                        )
                        .child(caption(if e.p.assets.is_empty() {
                            "Drop footage here or import from your device"
                        } else {
                            "Open a source to trim it or click + to add it"
                        }))
                        .child(
                            self.tool(cx, "import", "+   Import media", true, false)
                                .mt_1()
                                .px_4()
                                .h(px(37.)),
                        ),
                );
        } else {
            surface = surface.child(caption("Preparing preview…"))
        }
        let mut transport = row()
            .h(px(43.))
            .gap_1()
            .justify_center()
            .flex_none()
            .child(
                div()
                    .text_color(rgb(0x83c6ff))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(widgets::timecode(e.frame, e.p.fps)),
            )
            .child(div().flex_1());
        if (self.cinema && self.width >= 510.) || self.width >= 1190. {
            transport = transport.child(
                self.tool(
                    cx,
                    "guides",
                    ["Guides", "Thirds", "Safe"][self.guide as usize],
                    false,
                    self.guide != 0,
                )
                .h(px(26.))
                .mr_2(),
            );
        }
        for id in ["first", "prev", "play", "next", "last"] {
            let name = if id == "play" && e.is_playing() {
                "pause"
            } else {
                id
            };
            let mut control = self
                .tool(cx, id, "", id == "play", false)
                .w(px(if id == "play" { 40. } else { 29. }))
                .px_0()
                .child(symbol(name, 17., 0xf3f8ff));
            if id != "play" {
                control = control.bg(transparent_black()).border_0()
            }
            transport = transport.child(control);
        }
        if self.cinema || self.width >= 1190. {
            transport = transport.child(
                self.tool(
                    cx,
                    "cinema",
                    if self.cinema { "Exit" } else { "Focus" },
                    false,
                    self.cinema,
                )
                .h(px(26.))
                .ml_2(),
            );
        }
        transport = transport.child(div().flex_1()).when(
            self.width >= 500. && (!self.cinema || self.width >= 580.),
            |d| d.child(caption(widgets::timecode(self.max(), e.p.fps))),
        );
        panel()
            .flex_1()
            .h_full()
            .p(px(10.))
            .pb_0()
            .gap_1()
            .child(
                row()
                    .gap_2()
                    .h(px(32.))
                    .flex_none()
                    .child(heading("monitor", "Program"))
                    .child(
                        caption(format!(
                            "{} × {}   ·   {:.2} fps",
                            e.p.width,
                            e.p.height,
                            e.p.fps.num as f64 / e.p.fps.den as f64
                        ))
                        .truncate()
                        .flex_1(),
                    )
                    .child(
                        self.tool(cx, "audio", "", false, e.audio_enabled)
                            .px_2()
                            .child(symbol(
                                if e.audio_enabled { "audio" } else { "muted" },
                                16.,
                                0xe7f4ff,
                            )),
                    )
                    .when(e.media_tab != 3, |d| {
                        d.child(
                            self.tool(
                                cx,
                                "quality",
                                e.quality.label(),
                                false,
                                e.quality != super::performance::Quality::Full,
                            )
                            .px_2(),
                        )
                    })
                    .child(self.tool(cx, "backend", format!("{:?}", e.acceleration), false, false))
                    .when(
                        self.width - self.left - self.right >= 520. || self.cinema,
                        |d| d.child(self.tool(cx, "refresh", "Refresh", false, false)),
                    ),
            )
            .child(surface)
            .child(transport)
    }
    fn footer(&mut self, cx: &mut Context<Self>) -> Div {
        let mut d = row().gap_2().h(px(47.)).flex_none().px_1();
        #[cfg(target_arch = "wasm32")]
        {
            d = d.child(self.tool(cx, "more", "More tools", false, false));
        }
        d = d
            .child(div().size(px(7.)).rounded_full().bg(rgb(0x42d6cb)))
            .child(caption(self.editor.status.clone()).flex_1().truncate());
        let mut ui = form::Form::new(cx, &mut self.controls, "file".into(), 210.);
        ui.text_edit_singleline(&mut self.editor.output);
        if self.width >= 640. {
            d = d.child(div().w(px(200.)).children(ui.finish()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            d = d.child(self.tool(cx, "browse", "Browse", false, false));
        }
        if self.editor.p.timeline_range.is_some() {
            if self.width >= 1000. {
                d = d
                    .child(self.tool(
                        cx,
                        "cache-range",
                        if self.editor.cache.warm.is_some() {
                            "Stop caching"
                        } else {
                            "Cache range"
                        },
                        false,
                        self.editor.cache.warm.is_some(),
                    ))
                    .child(self.tool(cx, "play-range", "Play range", false, false));
            }
            d = d.child(self.tool(cx, "marked", "Export marked", false, false));
        }
        d.child(self.tool(
            cx,
            "export",
            if self.editor.exporting {
                "Exporting…"
            } else {
                "Export MP4"
            },
            true,
            false,
        ))
    }
}
impl Render for Workspace {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let start = super::tracing().then(web_time::Instant::now);
        for old in self.wake.retired.lock().unwrap().drain(..) {
            let _ = w.drop_image(old);
        }
        #[cfg(all(feature = "native-media", feature = "gpu", target_os = "linux"))]
        if self.editor.device_preview
            && (self.editor.media_tab == 3 || !self.editor.current_device())
        {
            self.editor.clear_previews();
            self.editor.device_preview = false;
        }
        self.editor.tick(&self.wake);
        let form_event = self.controls.click.is_some() || self.controls.input.is_some();
        self.editor.scrub_revision = self
            .scrub_revision
            .filter(|_| self.controls.input.is_some());
        let size = w.viewport_size();
        let width = f32::from(size.width);
        let height = f32::from(size.height);
        self.width = width;
        [self.left, self.right, self.bottom] = fitted_panels(self.preferred, width, height);
        let mut root = column()
            .size_full()
            .font_family("Geist")
            .text_size(px(13.))
            .text_color(rgb(0xeaf2ff))
            .bg(linear_gradient(
                165.,
                linear_color_stop(rgb(0x173a82), 0.),
                linear_color_stop(rgb(0x090e26), 0.92),
            ))
            .relative()
            .px(px(if width < 720. { 6. } else { 14. }))
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_key_down(cx.listener(Self::key));
        if self.editor.monitor.is_some() {
            root = root.child(self.source_view(cx));
        } else if self.editor.paint.is_some() {
            root = root.child(self.mask_view(cx));
        } else if self.cinema {
            root = root.py_2().child(self.viewer(cx));
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                root = root.on_drop(cx.listener(|s, files: &ExternalPaths, _, cx| {
                    if s.editor.exporting {
                        return;
                    }
                    for p in files.paths() {
                        if p.extension().is_some_and(|x| x == "json") {
                            s.editor.open_project(p.clone());
                            break;
                        } else {
                            s.editor.import_path(&s.wake, p.clone())
                        }
                    }
                    cx.notify();
                }));
            }
            let wide = width >= 1020.;
            let show_left = wide || self.dock == 1;
            let show_right = wide || self.dock == 2;
            let viewer = wide || self.dock == 0 || width >= 720.;
            let mut area = row().flex_1().min_h_0();
            if show_left {
                area = area.child(self.side(true, cx));
                if viewer {
                    area = area.child(self.handle(0, cx))
                }
            }
            if show_right && !viewer {
                area = area.child(self.side(false, cx))
            }

            if viewer {
                area = area.child(self.viewer(cx));
                if show_right {
                    area = area.child(self.handle(1, cx)).child(self.side(false, cx))
                }
            }
            root = root
                .child(self.header(cx))
                .child(area)
                .child(self.handle(2, cx))
                .child(self.timeline(cx, width - if width < 720. { 34. } else { 50. }))
                .child(self.footer(cx));
        }
        self.controls.click = None;
        if form_event {
            cx.notify();
        }
        self.controls.input = None;
        if self.editor.is_playing() {
            w.request_animation_frame();
        }
        // Roll continuous numeric changes into one undo step, including
        // the final input dispatched in the mouse-up frame.
        if self.controls.scrub.is_none() {
            self.scrub_revision = None;
        }
        self.editor.scrub_revision = None;
        self.editor.preview(&self.wake);
        if let Some(start) = start {
            self.editor.metrics.workspace(start);
        }
        root
    }
}

// A temporary narrow viewport must not overwrite the user's splitter positions.
fn fitted_panels(preferred: [f32; 3], width: f32, height: f32) -> [f32; 3] {
    let paired = width >= 1020.;
    let left = preferred[0].min((width - 408. - if paired { 275. } else { 0. }).max(246.));
    let right = preferred[1].min((width - 408. - if paired { left } else { 0. }).max(275.));
    [left, right, preferred[2].min((height - 419.).max(143.))]
}

#[cfg(test)]
mod layout_tests {
    use super::fitted_panels;
    #[test]
    fn resize_preserves_dock_preferences_and_monitor_space() {
        let pref = [355., 415., 305.];
        assert_eq!(fitted_panels(pref, 390., 560.)[2], 143.);
        assert_eq!(fitted_panels(pref, 820., 760.), [355., 412., 305.]);
        let [l, r, _] = fitted_panels(pref, 1024., 768.);
        assert!(l + r <= 1024. - 408.);
        assert_eq!(fitted_panels(pref, 1440., 900.), pref);
    }
}
