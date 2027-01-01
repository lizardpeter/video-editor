//! Only request visible source thumbnails, one at a time. Full resolution frames
//! never enter the cache. The same view and insertion logic serves both targets.
use super::{egui, source_frame, widgets, Clip, Edit, Editor, MediaKind, Receiver};
use std::collections::VecDeque;
type Key = (String, std::path::PathBuf, i64);
type Pending = (Key, Receiver<Result<image::RgbaImage, String>>);
#[derive(Default)]
pub(super) struct Bin {
    entries: VecDeque<(Key, Option<egui::TextureHandle>)>,
    pending: Option<Pending>,
}
impl Bin {
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some((key, rx)) = &self.pending {
            let result = match rx.try_recv() {
                Ok(v) => v.ok(),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => None,
            };
            let texture = result.map(|img| {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                ctx.load_texture("media thumbnail", image, egui::TextureOptions::LINEAR)
            });
            if self.entries.len() >= 96 {
                self.entries.pop_front();
            }
            self.entries.push_back((key.clone(), texture));
            self.pending = None;
        }
    }
    pub(super) fn invalidate(&mut self, id: &str) {
        self.entries.retain(|(key, _)| key.0 != id);
        if self.pending.as_ref().is_some_and(|(k, _)| k.0 == id) {
            self.pending = None;
        }
    }
}
impl Editor {
    pub(super) fn media_rows(&mut self, ui: &mut egui::Ui, idle: bool) {
        use egui::{Align2, FontId, Rect, Sense, Stroke, Vec2};
        let ctx = ui.ctx().clone();
        self.bin.poll(&ctx);
        let search = self.media_search.to_lowercase();
        let mut insert = None;
        let mut relink = None;
        let mut request = None;
        let can_decode = self.bin.pending.is_none() && !self.is_playing() && idle;
        for (id, a) in &self.p.assets {
            if !search.is_empty() && !a.path.to_string_lossy().to_lowercase().contains(&search) {
                continue;
            }
            let (r, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 66.), Sense::click());
            if !ui.is_rect_visible(r) {
                continue;
            }
            let p = ui.painter_at(r);
            let hover =
                ctx.animate_bool_with_time(response.id.with("media"), response.hovered(), 0.13);
            p.rect_filled(r, 3., widgets::rgb(0x383d45).gamma_multiply(hover));
            p.hline(
                r.x_range(),
                r.bottom(),
                Stroke::new(1_f32, widgets::rgb(0x33363c)),
            );
            let slot = Rect::from_min_size(r.min + Vec2::new(3., 10.), Vec2::new(72., 44.));
            p.rect_filled(slot, 3., widgets::rgb(0x101114));
            let key = (id.clone(), a.path.clone(), a.duration);
            let found = self.bin.entries.iter().find(|(k, _)| *k == key);
            let kind = match (&a.generator, a.kind) {
                (Some(g), _) if g.title.is_some() => "Title",
                (Some(_), _) => "Graphic",
                (_, MediaKind::Image) => "Image",
                (_, MediaKind::Video) => "Video",
                (_, MediaKind::Audio) => "Audio",
            };
            if let Some((_, Some(tex))) = found {
                let sz = tex.size_vec2();
                let k = (slot.width() / sz.x).min(slot.height() / sz.y);
                p.image(
                    tex.id(),
                    Rect::from_center_size(slot.center(), sz * k),
                    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                    egui::Color32::WHITE,
                );
            } else {
                p.text(
                    slot.center(),
                    Align2::CENTER_CENTER,
                    kind,
                    FontId::proportional(11.),
                    widgets::rgb(0xa7c8ef),
                );
                if found.is_none()
                    && can_decode
                    && request.is_none()
                    && a.generator.is_none()
                    && a.kind != MediaKind::Audio
                {
                    request = Some(key);
                }
            }
            let text = r.min + Vec2::new(83., 19.);
            let label = a.path.file_name().unwrap_or_default().to_string_lossy();
            let content = p.with_clip_rect(Rect::from_min_max(
                r.min,
                egui::pos2(r.right() - 28., r.bottom()),
            ));
            content.text(
                text,
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(12.),
                widgets::rgb(0xe6eaf1),
            );
            content.text(
                text + Vec2::new(0., 23.),
                Align2::LEFT_CENTER,
                format!("{kind}  ·  {:.2}s", crate::seconds(a.duration)),
                FontId::proportional(11.),
                widgets::rgb(0xa8b0bc),
            );
            let plus = egui::pos2(r.right() - 14., r.center().y);
            for d in [Vec2::new(5., 0.), Vec2::new(0., 5.)] {
                p.line_segment(
                    [plus - d, plus + d],
                    Stroke::new(1.5_f32, widgets::rgb(0x80c5ff)),
                );
            }
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    idle,
                    format!("Insert {}", a.path.display()),
                )
            });
            if idle && response.clicked() {
                insert = Some((id.clone(), a.duration));
            }
            response.context_menu(|ui| {
                if ui
                    .add_enabled(idle, egui::Button::new("Insert at playhead"))
                    .clicked()
                {
                    insert = Some((id.clone(), a.duration));
                    ui.close_menu();
                }
                if ui
                    .add_enabled(idle && a.generator.is_none(), egui::Button::new("Relink…"))
                    .clicked()
                {
                    relink = Some(id.clone());
                    ui.close_menu();
                }
            });
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!(
                    "{}\nClick to insert at playhead · Right-click for options",
                    a.path.display()
                ));
        }
        if let Some(key) = request {
            let (tx, rx) = std::sync::mpsc::channel();
            source_frame(&ctx, self, &key.0, true, 0, tx);
            self.bin.pending = Some((key, rx));
        }
        if let Some(id) = relink {
            self.pick_media(&ctx, Some(&id));
        }
        if let Some((id, duration)) = insert {
            let start = self.p.fps.frame_tick(self.frame).unwrap_or(0);
            let track = self
                .p
                .clips
                .iter()
                .map(|c| c.track)
                .max()
                .unwrap_or(-1)
                .saturating_add(1);
            let clip = Clip::new(self.unique("clip"), id, start, 0, duration, track);
            let Some(end) = clip.end() else {
                self.status = "Clip end overflow".into();
                return;
            };
            let mut ops = Vec::new();
            if end > self.p.duration {
                ops.push(Edit::SetDuration { duration: end });
            }
            let selected = clip.id.clone();
            ops.push(Edit::AddClip { clip });
            let rev = self.revision;
            self.edit(&ops);
            if rev != self.revision {
                self.selected = Some(selected);
            }
        }
    }
}
