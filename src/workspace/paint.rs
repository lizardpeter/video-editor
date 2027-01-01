//! Source-space painting. Only the source decoder differs across platforms.
use super::*;
use crate::roto::{self, Matte};
use editor_interface::Action;

pub(super) struct Studio {
    clip: String,
    start: i64,
    end: i64,
    span: i64,
    source: Receiver<Result<image::RgbaImage, String>>,
    canvas: Option<Canvas>,
    matte: Option<Matte>,
    error: Option<String>,
    whole: bool,
    copy: bool,
    radius: f32,
    soft: f32,
    erase: bool,
    last: Option<[f32; 2]>,
}
struct Canvas {
    original: egui::ColorImage,
    tex: egui::TextureHandle,
    alpha: Vec<u8>,
    history: Vec<Vec<u8>>,
}
impl Canvas {
    fn refresh(&mut self) {
        let mut img = self.original.clone();
        for (px, &a) in img.pixels.iter_mut().zip(&self.alpha) {
            if a != 0 {
                let t = a as u32 * 48 / 100;
                let mix = |v: u8, b: u32| ((v as u32 * (255 - t) + b * t + 127) / 255) as u8;
                *px = Color32::from_rgb(mix(px.r(), 26), mix(px.g(), 225), mix(px.b(), 255));
            }
        }
        self.tex.set(img, egui::TextureOptions::LINEAR);
    }
    fn checkpoint(&mut self) {
        if self.history.len() >= 24 {
            self.history.remove(0);
        }
        self.history.push(self.alpha.clone());
    }
}
impl Studio {
    fn setup(&mut self, ctx: &egui::Context, img: image::RgbaImage) -> anyhow::Result<()> {
        let (w, h) = img.dimensions();
        let scale = 1f64.min(1024. / w.max(h) as f64);
        let m = self.matte.get_or_insert_with(|| Matte {
            width: ((w as f64 * scale).round() as u32).max(1),
            height: ((h as f64 * scale).round() as u32).max(1),
            invert: false,
            passthrough: !self.copy,
            frames: vec![],
        });
        let (w, h) = (m.width, m.height);
        let size = [w as usize, h as usize];
        let n = (w * h) as usize;
        let alpha = if let Some(key) = m
            .frames
            .iter()
            .find(|f| f.start <= self.start && self.start < f.end)
        {
            roto::decode(&key.alpha, n)?
        } else {
            vec![0; n]
        };
        let img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
        let original = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        let tex = ctx.load_texture(
            "source mask",
            original.clone(),
            egui::TextureOptions::LINEAR,
        );
        let mut canvas = Canvas {
            original,
            tex,
            alpha,
            history: vec![],
        };
        canvas.refresh();
        self.radius = (w.min(h) as f32 * 0.036).max(2.);
        self.canvas = Some(canvas);
        Ok(())
    }
    fn draw(&mut self, ui: &mut egui::Ui) {
        if let Some(err) = &self.error {
            ui.colored_label(Color32::LIGHT_RED, err);
        }
        let Some(c) = self.canvas.as_mut() else {
            if self.error.is_none() {
                ui.spinner();
                ui.label("Opening source frame…");
            }
            return;
        };
        let [w, h] = c.original.size;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.erase, false, "Paint");
            ui.selectable_value(&mut self.erase, true, "Erase");
            ui.add(
                egui::Slider::new(&mut self.radius, 1.0..=(w.max(h) as f32 / 3.).max(1.))
                    .text("Radius"),
            );
            ui.add(egui::Slider::new(&mut self.soft, 0.0..=1.0).text("Softness"));
            if ui
                .add_enabled(!c.history.is_empty(), egui::Button::new("Undo stroke"))
                .clicked()
                || (!c.history.is_empty()
                    && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)))
            {
                c.alpha = c.history.pop().unwrap();
                c.refresh();
            }
            if ui.button("Clear").clicked() {
                c.checkpoint();
                c.alpha.fill(0);
                c.refresh();
            }
            if ui.button("Fill").clicked() {
                c.checkpoint();
                c.alpha.fill(255);
                c.refresh();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.whole, false, "This frame");
            ui.selectable_value(&mut self.whole, true, "Entire clip")
                .on_hover_text("Replace all mask keys inside this clip with this drawing");
            ui.checkbox(&mut self.copy, "New foreground layer");
            ui.label("Cyan shows the selected area in the original source.");
        });
        let size = Vec2::new(w as f32, h as f32);
        let scale = (ui.available_width() / size.x)
            .min(ui.available_height() / size.y)
            .max(0.01);
        let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let r = Rect::from_center_size(area.center(), size * scale);
        let response = ui.interact(r, ui.id().with("mask canvas"), Sense::click_and_drag());
        ui.painter().image(
            c.tex.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
            Color32::WHITE,
        );
        let point = |p: Pos2| [(p.x - r.left()) / scale, (p.y - r.top()) / scale];
        if let Some(pos) = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
        {
            ui.painter_at(r).circle_stroke(
                pos,
                self.radius * scale,
                egui::Stroke::new(
                    1.5_f32,
                    if self.erase {
                        Color32::LIGHT_RED
                    } else {
                        Color32::WHITE
                    },
                ),
            );
            if response.is_pointer_button_down_on() || response.clicked() || response.drag_stopped()
            {
                let next = point(pos);
                if self.last.is_none() {
                    c.checkpoint();
                }
                let prev = self.last.unwrap_or_else(|| {
                    ui.input(|i| i.pointer.press_origin())
                        .map(point)
                        .unwrap_or(next)
                });
                if self.last != Some(next) {
                    roto::stroke(
                        &mut c.alpha,
                        w,
                        prev,
                        next,
                        self.radius,
                        self.soft,
                        self.erase,
                    );
                    c.refresh();
                }
                self.last = Some(next);
            }
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.last = None;
        }
    }
}
impl Editor {
    pub(super) fn open_paint(&mut self, ctx: &egui::Context, c: &Clip) {
        self.stop_playback();
        let tick = self.p.fps.frame_tick(self.frame).unwrap_or(-1);
        if tick < c.start || tick >= c.start + c.duration {
            self.status = "Move the playhead inside the selected clip".into();
            return;
        }
        let start = c.visual_tick(tick - c.start);
        let span = c.source_in + c.duration;
        let t = self
            .p
            .fps
            .frame_tick(self.frame + 1)
            .unwrap_or(c.start + c.duration)
            - c.start;
        let end = if t >= c.duration {
            span
        } else {
            c.visual_tick(t).max(start + 1).min(span)
        };
        let (tx, source) = mpsc::channel();
        source_frame(ctx, self, &c.asset, false, start, tx);
        self.paint = Some(Studio {
            clip: c.id.clone(),
            start,
            end,
            span,
            source,
            canvas: None,
            matte: c.roto.clone(),
            error: None,
            whole: false,
            copy: c.roto.is_none(),
            radius: 12.,
            soft: 0.2,
            erase: false,
            last: None,
        });
    }
    pub(super) fn paint_window(&mut self, ctx: &egui::Context) {
        let mut s = self.paint.take().unwrap();
        if s.canvas.is_none() && s.error.is_none() {
            match s.source.try_recv() {
                Ok(Ok(img)) => {
                    if let Err(e) = s.setup(ctx, img) {
                        s.error = Some(e.to_string())
                    }
                }
                Ok(Err(e)) => s.error = Some(e),
                Err(mpsc::TryRecvError::Disconnected) => {
                    s.error = Some("Decoder disconnected".into())
                }
                _ => ctx.request_repaint_after(std::time::Duration::from_millis(25)),
            }
        }
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut apply = false;
        egui::CentralPanel::default()
            .frame(widgets::panel())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Paint mask");
                    ui.label(format!("{} · frame {}", s.clip, self.frame));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        apply = ui
                            .add_enabled(s.canvas.is_some(), widgets::primary("Apply mask"))
                            .clicked();
                        cancel |= ui.button("Cancel").clicked();
                    });
                });
                ui.separator();
                s.draw(ui);
            });
        if cancel {
            return;
        }
        if apply {
            let c = self.p.clips.iter().find(|c| c.id == s.clip).unwrap();
            let (start, end) = if s.whole {
                (c.source_in, s.span)
            } else {
                (s.start, s.end)
            };
            let m = s.matte.as_ref().unwrap();
            match m.paint_interval(start, end, &s.canvas.as_ref().unwrap().alpha) {
                Ok(mut matte) => {
                    if s.copy {
                        matte.passthrough = false;
                    } else if c.roto.is_none() {
                        matte.passthrough = true;
                    }
                    let rev = self.revision;
                    self.action(
                        &s.clip,
                        Action::Mask {
                            new_id: s.copy.then(|| self.unique("foreground")),
                            matte,
                        },
                    );
                    if self.revision != rev {
                        return;
                    }
                    s.error = Some(self.status.clone());
                }
                Err(e) => s.error = Some(e.to_string()),
            }
        }
        self.paint = Some(s);
    }
}
