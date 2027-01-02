//! Platform-independent GPUI application shell and event routing.
use super::{form, timeline, widgets, Acceleration, Edit, Editor, TICKS_PER_SECOND};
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
struct Picture(Arc<RenderImage>, Wake);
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
    for p in rgba.pixels_mut() {
        p.0.swap(0, 2);
    }
    Texture(Arc::new(Picture(
        Arc::new(RenderImage::new([image::Frame::new(rgba)])),
        wake.clone(),
    )))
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
        .rounded_xl()
        .border_1()
        .border_color(rgb(0x29374c))
        .bg(linear_gradient(
            180.,
            linear_color_stop(rgb(0x151f31), 0.),
            linear_color_stop(rgb(0x101726), 1.),
        ))
        .overflow_hidden()
}
pub(super) fn button(
    id: String,
    label: impl Into<SharedString>,
    primary: bool,
    active: bool,
) -> Stateful<Div> {
    let mut b = row()
        .id(SharedString::from(id))
        .flex_none()
        .justify_center()
        .px(px(10.))
        .h(px(29.))
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .rounded(px(7.))
        .cursor_pointer()
        .text_color(rgb(0xe1ebff))
        .child(div().truncate().child(label.into()));
    if primary {
        b = b
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x438cff), 0.),
                linear_color_stop(rgb(0x225beb), 1.),
            ))
            .text_color(rgb(0xffffff))
            .hover(|s| s.bg(rgb(0x468cff)))
    } else {
        b = b
            .bg(rgb(if active { 0x27457d } else { 0x1c293f }))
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
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub resize: Option<(u8, f32, f32)>,
    pub ruler: bool,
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
            left: 272.,
            right: 322.,
            bottom: 250.,
            resize: None,
            ruler: false,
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
        if e.paint.is_some() {
            e.mask_action(cmd, &self.wake);
            cx.notify();
            return;
        }
        if e.exporting && cmd != "save" {
            return;
        }
        match cmd {
            "open" => e.pick_project(),
            "save" => e.save(),
            "undo" | "redo" => e.restore_history(cmd == "redo"),
            "import" => e.pick_media(&self.wake, None),
            "export" | "marked" => {
                e.stop_playback();
                if e.pending.is_none() {
                    e.launch(&self.wake, false, cmd == "marked")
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
                e.requested = None;
                e.displayed = None;
            }
            "refresh" => {
                e.requested = None;
                e.displayed = None;
                e.scope_texture = None;
            }
            "audio" => {
                e.stop_playback();
                e.audio_enabled = !e.audio_enabled
            }
            "media" | "create" | "project" | "scopes" => {
                e.media_tab = match cmd {
                    "media" => 0,
                    "create" => 1,
                    "project" => 2,
                    _ => 3,
                };
            }
            "clip" | "captions" => e.inspector_tab = if cmd == "clip" { 0 } else { 1 },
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
            "fit" => e.timeline_zoom = 1.,
            "in" => e.timeline_zoom = (e.timeline_zoom * 1.5).min(16.),
            "out" => e.timeline_zoom = (e.timeline_zoom / 1.5).max(1.),
            "visible" | "mute" | "solo" | "lock" => {
                if let Some(t) =
                    e.p.clips
                        .iter()
                        .find(|c| Some(&c.id) == e.selected.as_ref())
                        .map(|c| c.track)
                {
                    let mut z = e.p.track(t);
                    match cmd {
                        "visible" => z.visible = !z.visible,
                        "mute" => z.muted = !z.muted,
                        "solo" => z.solo = !z.solo,
                        _ => z.locked = !z.locked,
                    }
                    e.edit(&[Edit::SetTrack {
                        track: t,
                        settings: z,
                    }]);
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
            (false, "space") => "play",
            (false, "left") => "prev",
            (false, "right") => "next",
            (false, "home") => "first",
            (false, "end") => "last",
            (false, "b") => "split",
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
        let x = f32::from(e.position.x);
        let y = f32::from(e.position.y);
        if let Some((i, start, old)) = self.resize {
            match i {
                0 => {
                    self.left = (old + x - start).clamp(
                        250.,
                        (f32::from(w.viewport_size().width) - self.right - 325.)
                            .max(250.)
                            .min(475.),
                    )
                }
                1 => {
                    self.right = (old + start - x).clamp(
                        275.,
                        (f32::from(w.viewport_size().width) - self.left - 325.)
                            .max(275.)
                            .min(490.),
                    )
                }
                _ => {
                    self.bottom = (old + start - y)
                        .clamp(158., (f32::from(w.viewport_size().height) - 386.).max(158.))
                }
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
            div().w_full().h(px(8.)).cursor_row_resize()
        } else {
            div().h_full().w(px(8.)).cursor_col_resize()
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
        row()
            .h(px(54.))
            .flex_none()
            .gap_2()
            .px_2()
            .child(
                row()
                    .justify_center()
                    .bg(rgb(0x2864ed))
                    .rounded_lg()
                    .size(px(30.))
                    .font_weight(FontWeight::BOLD)
                    .child("VE"),
            )
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(16.))
                    .child("Video Editor"),
            )
            .child(div().w(px(1.)).h(px(19.)).mx_2().bg(rgb(0x36445d)))
            .child(caption(title).truncate().flex_1())
            .child(
                row()
                    .bg(rgb(0x090e1c))
                    .p_1()
                    .rounded_lg()
                    .gap_1()
                    .child(self.tool(cx, "media", "Edit", e.media_tab < 3, e.media_tab < 3))
                    .child(self.tool(cx, "scopes", "Color", e.media_tab == 3, false)),
            )
            .child(div().flex_1())
            .child(
                self.tool(cx, "undo", "Undo", false, false)
                    .opacity(if e.undo.is_empty() { 0.5 } else { 1. }),
            )
            .child(
                self.tool(cx, "redo", "Redo", false, false)
                    .opacity(if e.redo.is_empty() { 0.5 } else { 1. }),
            )
            .child(self.tool(cx, "save", "Save project", false, false))
            .child(self.tool(cx, "open", "Open project", true, false))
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
        } else {
            (
                "Inspector",
                self.right,
                e.inspector_tab,
                &[("clip", "Clip"), ("captions", "Captions")],
            )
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
            e.inspector(&mut ui, &self.wake, idle)
        }
        let nodes = ui.finish();
        let mut tabs = row()
            .bg(rgb(0x090f1c))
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
                .text_size(px(12.))
                .h(px(27.));
            if !on {
                b = b.bg(rgb(0x090f1c)).text_color(rgb(0xa6b7d0))
            }
            tabs = tabs.child(b)
        }
        panel()
            .w(px(w))
            .h_full()
            .flex_none()
            .p(px(12.))
            .gap(px(10.))
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child(title),
                    )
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
            .child(tabs)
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
            .bg(rgb(0x06080c))
            .flex_1()
            .min_h_0()
            .rounded_md()
            .overflow_hidden()
            .items_center()
            .justify_center();
        if let Some(t) = &e.texture {
            surface = surface.child(
                img(t.image())
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            )
        } else if e.p.clips.is_empty() && e.p.captions.is_empty() {
            surface = surface.child(
                column()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.))
                            .child("Start a timeline"),
                    )
                    .child(caption(
                        "Choose a source in the media pool or drop a file here.",
                    ))
                    .child(self.tool(cx, "import", "Import media", true, false)),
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
        for (id, t) in [
            ("first", "|◀"),
            ("prev", "◀"),
            ("play", if e.is_playing() { "Ⅱ" } else { "▶" }),
            ("next", "▶"),
            ("last", "▶|"),
        ] {
            transport = transport.child(
                self.tool(cx, id, t, id == "play", false)
                    .w(px(if id == "play" { 43. } else { 32. }))
                    .px_0(),
            );
        }
        transport = transport
            .child(div().flex_1())
            .child(caption(widgets::timecode(self.max(), e.p.fps)));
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
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Program"))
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
                    .child(self.tool(cx, "audio", "Audio", false, e.audio_enabled))
                    .child(self.tool(cx, "backend", format!("{:?}", e.acceleration), false, false))
                    .child(self.tool(cx, "refresh", "Refresh", false, false)),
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
        d = d.child(div().w(px(200.)).children(ui.finish()));
        #[cfg(not(target_arch = "wasm32"))]
        {
            d = d.child(self.tool(cx, "browse", "Browse", false, false));
        }
        if self.editor.p.timeline_range.is_some() {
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
        for old in self.wake.retired.lock().unwrap().drain(..) {
            let _ = w.drop_image(old);
        }
        self.editor.tick(&self.wake);
        let form_event = self.controls.click.is_some() || self.controls.input.is_some();
        let size = w.viewport_size();
        let width = f32::from(size.width);
        let height = f32::from(size.height);
        self.bottom = self.bottom.min((height - 380.).max(155.));
        self.left = self.left.min((width - 680.).max(246.));
        self.right = self.right.min((width - self.left - 408.).max(275.));
        let mut root = column()
            .size_full()
            .font_family("Geist")
            .text_size(px(13.))
            .text_color(rgb(0xeaf2ff))
            .bg(linear_gradient(
                155.,
                linear_color_stop(rgb(0x101f3a), 0.),
                linear_color_stop(rgb(0x070c16), 0.85),
            ))
            .px(px(10.))
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(Self::motion))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
            .on_key_down(cx.listener(Self::key));
        if self.editor.paint.is_some() {
            root = root.child(self.mask_view(cx));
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
            let left = self.side(true, cx);
            let right = self.side(false, cx);
            if self.editor.texture.is_none() {
                if let Some(img) = self.editor.last_image.as_ref() {
                    self.editor.texture = Some(texture(img.clone(), &self.wake));
                }
            }
            root = root
                .child(self.header(cx))
                .child(
                    row()
                        .flex_1()
                        .min_h_0()
                        .child(left)
                        .child(self.handle(0, cx))
                        .child(self.viewer(cx))
                        .child(self.handle(1, cx))
                        .child(right),
                )
                .child(self.handle(2, cx))
                .child(self.timeline(cx, width - 44.))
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
        self.editor.preview(&self.wake);
        root
    }
}
