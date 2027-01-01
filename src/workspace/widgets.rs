//! Shared workspace presentation helpers. All edits go through the engine's typed API.
use crate::{
    animation::{Easing, Keyframe},
    Asset, Clip, Edit, MediaKind, Property, Rate, TICKS_PER_SECOND,
};
use editor_interface::palette;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};

pub fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}
pub fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(rgb(palette::PANEL))
        .inner_margin(15)
        .outer_margin(2)
        .corner_radius(3)
        .stroke(Stroke::new(1.0_f32, rgb(palette::EDGE)))
}
pub fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).color(Color32::WHITE).strong())
        .fill(rgb(palette::PRIMARY))
        .stroke(Stroke::new(1.0_f32, rgb(0x3984d8)))
        .corner_radius(4.0)
}
pub fn theme(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Geist".into(),
        egui::FontData::from_static(include_bytes!("../../web/type/Geist-Regular.ttf")).into(),
    );
    fonts
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap()
        .insert(0, "Geist".into());
    fonts.font_data.insert(
        "Geist Bold".into(),
        egui::FontData::from_static(include_bytes!("../../web/type/Geist-SemiBold.ttf")).into(),
    );
    let heading = egui::FontFamily::Name("Heading".into());
    let mut names = fonts.families[&egui::FontFamily::Proportional].clone();
    names.insert(0, "Geist Bold".into());
    fonts.families.insert(heading.clone(), names);
    ctx.set_fonts(fonts);
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    let v = &mut style.visuals;
    v.panel_fill = rgb(palette::BACKGROUND);
    v.window_fill = rgb(palette::PANEL);
    v.extreme_bg_color = rgb(0x111215);
    v.faint_bg_color = rgb(0x23252a);
    v.window_stroke = Stroke::new(1.0_f32, rgb(palette::EDGE));
    v.selection.bg_fill = rgb(palette::SELECTED);
    v.selection.stroke = Stroke::new(1.0_f32, rgb(palette::LIVE));
    let w = &mut v.widgets;
    for (widget, bg, fg, edge) in [
        (
            &mut w.noninteractive,
            palette::PANEL,
            palette::SECONDARY,
            palette::EDGE,
        ),
        (
            &mut w.inactive,
            palette::CONTROL,
            palette::INK,
            palette::EDGE,
        ),
        (&mut w.hovered, 0x373b43, palette::INK, 0x535a66),
        (&mut w.active, palette::SELECTED, palette::LIVE, 0x4e9ce4),
        (&mut w.open, palette::SELECTED, palette::INK, 0x355781),
    ] {
        widget.bg_fill = rgb(bg);
        widget.weak_bg_fill = rgb(bg);
        widget.corner_radius = egui::CornerRadius::same(4);
        widget.bg_stroke = Stroke::new(1.0_f32, rgb(edge));
        widget.fg_stroke = Stroke::new(1.3_f32, rgb(fg));
        widget.expansion = 0.;
    }
    style.spacing.item_spacing = Vec2::new(7., 7.);
    style.spacing.button_padding = Vec2::new(9., 5.);
    style.spacing.interact_size = Vec2::new(30., 28.);
    style.spacing.text_edit_width = 155.;
    style.animation_time = 0.14;
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::new(16., heading));
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(13.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(13.));
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| *s = style.clone());
}
pub fn tabs(ui: &mut egui::Ui, value: &mut u8, names: &[&str]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        let unit = ui.available_width() / names.iter().map(|s| s.len() + 3).sum::<usize>() as f32;
        for (i, name) in names.iter().enumerate() {
            let (r, response) = ui.allocate_exact_size(
                Vec2::new(unit * (name.len() + 3) as f32, 29.),
                egui::Sense::click(),
            );
            if response.clicked() {
                *value = i as u8;
            }
            let active = *value == i as u8;
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, *name)
            });
            let hover = ui.ctx().animate_bool_with_time(
                response.id.with("hover"),
                response.hovered() || response.has_focus(),
                0.13,
            );
            let weight =
                ui.ctx()
                    .animate_bool_with_time(response.id.with("selected"), active, 0.16);
            let p = ui.painter();
            p.rect_filled(r, 0., rgb(palette::CONTROL).gamma_multiply(hover));
            p.hline(r.x_range(), r.bottom(), Stroke::new(1_f32, rgb(palette::EDGE)));
            let width = (r.width() - 6.) * weight * 0.5;
            if width > 0. {
                p.hline(
                    r.center().x - width..=r.center().x + width,
                    r.bottom(),
                    Stroke::new(2_f32, rgb(palette::LIVE)),
                );
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                *name,
                FontId::proportional(12.),
                rgb(if active || response.hovered() {
                    palette::INK
                } else {
                    palette::MUTED
                }),
            );
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    });
}

pub fn transport(ui: &mut egui::Ui, index: i32, tooltip: &str) -> bool {
    let (r, response) = ui.allocate_exact_size(
        Vec2::new(if index.abs() < 2 { 38. } else { 29. }, 28.),
        egui::Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    let p = ui.painter();
    let c = r.center();
    let hot = ui.ctx().animate_bool_with_time(
        response.id,
        response.hovered() || response.has_focus(),
        0.12,
    );
    p.rect_filled(r, 4., rgb(0x41454e).gamma_multiply(hot));
    let ink = rgb(if index.abs() < 2 {
        palette::LIVE
    } else {
        palette::SECONDARY
    });
    let d = if index < 0 { -1. } else { 1. };
    if index == 1 {
        for x in [-3., 3.] {
            p.rect_filled(
                Rect::from_center_size(c + Vec2::new(x, 0.), Vec2::new(3., 13.)),
                0.,
                ink,
            );
        }
    } else {
        let h = if index == 0 { 7. } else { 5. };
        p.add(egui::Shape::convex_polygon(
            vec![
                c + Vec2::new(-h * 0.65 * d, -h),
                c + Vec2::new(h * d, 0.),
                c + Vec2::new(-h * 0.65 * d, h),
            ],
            ink,
            Stroke::NONE,
        ));
        if index != 0 {
            let x = c.x + if index.abs() == 3 { 6. * d } else { -6. * d };
            p.vline(x, c.y - 5.5..=c.y + 5.5, Stroke::new(1.7_f32, ink));
        }
    }
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}
pub fn timecode(frame: u64, rate: Rate) -> String {
    let fps = (rate.num as f64 / rate.den as f64).round().max(1.0) as u64;
    let s = frame / fps;
    format!(
        "{:02}:{:02}:{:02}:{:02}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        frame % fps
    )
}
pub fn timeline_grid(p: &egui::Painter, r: Rect, tracks: &[i32], duration: i64) {
    let head = 84.0;
    let w = (r.width() - head).max(1.0);
    let base = r.left() + head;
    p.rect_filled(
        Rect::from_min_size(r.min, Vec2::new(r.width(), 28.0)),
        0.0,
        rgb(0x202227),
    );
    p.rect_filled(
        Rect::from_min_size(r.min, Vec2::new(head, r.height())),
        0.0,
        rgb(0x24262b),
    );
    p.text(
        r.min + Vec2::new(9.0, 8.0),
        Align2::LEFT_TOP,
        "TRACKS",
        FontId::proportional(11.0),
        Color32::LIGHT_GRAY,
    );
    let ideal = duration as f64 / TICKS_PER_SECOND as f64 / (f64::from(w) / 100.0).max(1.0);
    let step = [
        0.1, 0.25, 0.5, 1., 2., 5., 10., 15., 30., 60., 120., 300., 600., 1800., 3600.,
    ]
    .into_iter()
    .find(|v| *v >= ideal)
    .unwrap_or((ideal / 3600.0).ceil() * 3600.0);
    let ticks = (step * TICKS_PER_SECOND as f64).round().max(1.0) as i64;
    for t in (0..=duration).step_by(ticks as usize).take(5000) {
        let x = base + w * t as f32 / duration as f32;
        p.line_segment(
            [Pos2::new(x, r.top() + 20.0), Pos2::new(x, r.bottom())],
            Stroke::new(1.0_f32, Color32::from_gray(54)),
        );
        for j in 1..5 {
            let minor = x + w * ticks as f32 / duration as f32 * j as f32 / 5.;
            if minor < r.right() {
                p.vline(
                    minor,
                    r.top() + 23.0..=r.top() + 28.,
                    Stroke::new(1_f32, rgb(0x62656b)),
                );
            }
        }
        let s = t as f64 / TICKS_PER_SECOND as f64;
        p.text(
            Pos2::new(x + 3.0, r.top() + 3.0),
            Align2::LEFT_TOP,
            if s >= 60. {
                format!("{:02}:{:02}", s as u64 / 60, s as u64 % 60)
            } else {
                format!("{s:.2}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_string()
                    + "s"
            },
            FontId::monospace(10.0),
            Color32::LIGHT_GRAY,
        );
    }
    for (i, t) in tracks.iter().enumerate() {
        let y = r.top() + 30.0 + i as f32 * 42.0;
        if y > p.clip_rect().bottom() || y + 42. < p.clip_rect().top() {
            continue;
        }
        p.line_segment(
            [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
            Stroke::new(1.0_f32, Color32::from_gray(19)),
        );
        p.text(
            Pos2::new(r.left() + 10.0, y + 18.0),
            Align2::LEFT_CENTER,
            format!("Track {t}"),
            FontId::proportional(11.0),
            Color32::LIGHT_GRAY,
        );
    }
}
pub fn clip(p: &egui::Painter, r: Rect, a: &Asset, selected: bool) {
    let color = if a.generator.is_some() {
        Color32::from_rgb(89, 62, 147)
    } else {
        match a.kind {
            MediaKind::Audio => Color32::from_rgb(23, 89, 96),
            MediaKind::Image => Color32::from_rgb(46, 88, 120),
            MediaKind::Video => Color32::from_rgb(36, 78, 148),
        }
    };
    let strip = if a.generator.is_some() {
        rgb(0xbc9afa)
    } else {
        match a.kind {
            MediaKind::Audio => rgb(0x60d4b5),
            MediaKind::Image => rgb(0x76c8e0),
            MediaKind::Video => rgb(0x76acf9),
        }
    };
    p.rect_filled(r, 3.0, color);
    let p = &p.with_clip_rect(r);
    p.rect_filled(
        Rect::from_min_size(r.min, Vec2::new(r.width(), 3.)),
        1.,
        strip,
    );
    if selected {
        p.rect_stroke(
            r,
            4.0,
            Stroke::new(2.0_f32, rgb(0xf6c96c)),
            egui::StrokeKind::Inside,
        );
    }
    p.with_clip_rect(r).text(
        r.left_center() + Vec2::new(9.0, 0.0),
        Align2::LEFT_CENTER,
        a.path
            .file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_else(|| a.path.to_string_lossy()),
        FontId::proportional(12.0),
        Color32::WHITE,
    );
}
pub fn properties(ui: &mut egui::Ui, c: &Clip, local: i64) -> Vec<Edit> {
    let mut ops = vec![];
    let groups: [(&str, &[Property], bool); 4] = [
        (
            "Transform",
            &[
                Property::X,
                Property::Y,
                Property::ScaleX,
                Property::ScaleY,
                Property::Rotation,
                Property::Opacity,
            ],
            true,
        ),
        (
            "Color correction",
            &[
                Property::Exposure,
                Property::Brightness,
                Property::Contrast,
                Property::Saturation,
                Property::Warmth,
                Property::Tint,
            ],
            false,
        ),
        (
            "Mask",
            &[
                Property::MaskLeft,
                Property::MaskTop,
                Property::MaskRight,
                Property::MaskBottom,
                Property::MaskFeather,
            ],
            false,
        ),
        (
            "Audio automation",
            &[Property::Volume, Property::Pan],
            false,
        ),
    ];
    for (name, props, open) in groups {
        egui::CollapsingHeader::new(name)
            .default_open(open)
            .show(ui, |ui| {
                for &property in props {
                    let curve = property.get(c);
                    let mut value = curve.base_sample(local);
                    let key = curve.keys.iter().find(|k| k.tick == local);
                    let (min, max) = property.range();
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [(ui.available_width() - 102.).clamp(74., 150.), 24.],
                            egui::Label::new(if curve.layers.is_empty() {
                                property.label().to_owned()
                            } else {
                                format!("{} · base", property.label())
                            })
                            .truncate()
                            .halign(egui::Align::Min),
                        );
                        if ui
                            .add_sized(
                                [58., 24.],
                                egui::DragValue::new(&mut value).range(min..=max).speed(
                                    if matches!(
                                        property,
                                        Property::X | Property::Y | Property::Rotation
                                    ) {
                                        1.0
                                    } else {
                                        0.01
                                    },
                                ),
                            )
                            .changed()
                        {
                            if curve.keys.is_empty() {
                                let mut next = curve.clone();
                                next.default = value;
                                ops.push(Edit::SetCurve {
                                    id: c.id.clone(),
                                    property,
                                    curve: next,
                                });
                            } else {
                                ops.push(Edit::SetKeyframe {
                                    id: c.id.clone(),
                                    property,
                                    key: Keyframe {
                                        tick: local,
                                        value,
                                        easing: key.map(|k| k.easing).unwrap_or(Easing::Linear),
                                    },
                                });
                            }
                        }
                        if ui
                            .button(if key.is_some() { "◆" } else { "◇" })
                            .on_hover_text("Toggle keyframe at playhead")
                            .clicked()
                        {
                            ops.push(if key.is_some() {
                                Edit::RemoveKeyframe {
                                    id: c.id.clone(),
                                    property,
                                    tick: local,
                                }
                            } else {
                                Edit::SetKeyframe {
                                    id: c.id.clone(),
                                    property,
                                    key: Keyframe {
                                        tick: local,
                                        value,
                                        easing: Easing::Linear,
                                    },
                                }
                            });
                        }
                    });
                }
            });
    }
    ops
}

pub fn scope_texture(
    ctx: &egui::Context,
    mode: crate::scopes::Scope,
    image: &egui::ColorImage,
) -> Option<egui::TextureHandle> {
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
    let scope =
        crate::scopes::render(mode, image.size[0] as u32, image.size[1] as u32, &bytes).ok()?;
    let rgba = egui::ColorImage::from_rgba_unmultiplied(
        [scope.width() as usize, scope.height() as usize],
        scope.as_raw(),
    );
    Some(ctx.load_texture("program-scope", rgba, egui::TextureOptions::NEAREST))
}

pub fn value_graph(ui: &mut egui::Ui, c: &Clip, property: Property, tick: i64) -> Option<Edit> {
    let curve = property.get(c);
    let points: Vec<_> = (0..=128)
        .map(|i| {
            let t = (i128::from(c.duration) * i / 128) as i64;
            (t, curve.sample(t))
        })
        .collect();
    let base: Vec<_> = points
        .iter()
        .map(|(t, _)| (*t, curve.base_sample(*t)))
        .collect();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (_, v) in points.iter().chain(&base) {
        if v.is_finite() {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        lo = 0.;
        hi = 1.;
    }
    let pad = (hi - lo).abs().mul_add(0.12, 0.05).max(lo.abs() * 0.04);
    lo -= pad;
    hi += pad;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(60.0), 128.0),
        egui::Sense::hover(),
    );
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, Color32::from_rgb(21, 22, 24));
    let x =
        |t: i64| rect.left() + 8.0 + (rect.width() - 16.0) * (t as f64 / c.duration as f64) as f32;
    let y = |v: f64| rect.bottom() - 8.0 - (rect.height() - 16.0) * ((v - lo) / (hi - lo)) as f32;
    for i in 0..=4 {
        let xx = rect.left() + rect.width() * i as f32 / 4.0;
        let yy = rect.top() + rect.height() * i as f32 / 4.0;
        p.line_segment(
            [Pos2::new(xx, rect.top()), Pos2::new(xx, rect.bottom())],
            Stroke::new(1.0_f32, Color32::from_gray(52)),
        );
        p.line_segment(
            [Pos2::new(rect.left(), yy), Pos2::new(rect.right(), yy)],
            Stroke::new(1.0_f32, Color32::from_gray(52)),
        );
    }
    if !curve.layers.is_empty() {
        p.add(egui::Shape::line(
            base.iter()
                .filter(|(_, v)| v.is_finite())
                .map(|(t, v)| Pos2::new(x(*t), y(*v)))
                .collect(),
            Stroke::new(1.0_f32, Color32::from_rgb(218, 171, 94)),
        ));
    }
    p.add(egui::Shape::line(
        points
            .iter()
            .filter(|(_, v)| v.is_finite())
            .map(|(t, v)| Pos2::new(x(*t), y(*v)))
            .collect(),
        Stroke::new(2.0_f32, Color32::from_rgb(130, 183, 220)),
    ));
    p.line_segment(
        [
            Pos2::new(x(tick), rect.top()),
            Pos2::new(x(tick), rect.bottom()),
        ],
        Stroke::new(1.0_f32, rgb(0xf6c96c)),
    );
    for k in curve
        .keys
        .iter()
        .filter(|k| k.tick >= 0 && k.tick <= c.duration)
    {
        p.circle_filled(Pos2::new(x(k.tick), y(k.value)), 3.5, rgb(0xf6c96c));
    }
    if !curve.layers.is_empty() {
        ui.label("Blue: composed value · Amber: editable base");
    }
    let mut edit = None;
    egui::ScrollArea::vertical()
        .id_salt("key-list")
        .max_height(140.0)
        .show(ui, |ui| {
            for k in curve
                .keys
                .iter()
                .filter(|k| k.tick >= 0 && k.tick <= c.duration)
                .take(128)
            {
                ui.push_id(k.tick, |ui| {
                    let mut time = k.tick as f64 / TICKS_PER_SECOND as f64;
                    let mut value = k.value;
                    ui.horizontal(|ui| {
                        let a = ui.add(
                            egui::DragValue::new(&mut time)
                                .range(0.0..=c.duration as f64 / TICKS_PER_SECOND as f64)
                                .speed(0.001)
                                .suffix(" s"),
                        );
                        let b = ui.add(egui::DragValue::new(&mut value).speed(0.01));
                        if a.changed() || b.changed() {
                            edit = Some(Edit::MoveKeyframe {
                                id: c.id.clone(),
                                property,
                                from: k.tick,
                                to: (time * TICKS_PER_SECOND as f64).round() as i64,
                                value,
                            });
                        }
                    });
                });
            }
        });
    edit
}

pub fn layer_strip(
    ui: &mut egui::Ui,
    duration: i64,
    start: i64,
    end: i64,
    enabled: bool,
    weight: f64,
) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(30.0), 10.0),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 3.0, Color32::from_gray(18));
    let x =
        |t: i64| rect.left() + rect.width() * (t as f64 / duration as f64).clamp(0.0, 1.0) as f32;
    let r = Rect::from_min_max(
        Pos2::new(x(start), rect.top()),
        Pos2::new(x(end), rect.bottom()),
    );
    ui.painter().rect_filled(
        r,
        3.0,
        if enabled {
            Color32::from_rgb(
                (60.0 + 40.0 * weight) as u8,
                (80.0 + 60.0 * weight) as u8,
                (100.0 + 80.0 * weight) as u8,
            )
        } else {
            Color32::from_gray(52)
        },
    );
}
pub fn layer_tracks(
    ui: &mut egui::Ui,
    c: &Clip,
    g: &crate::MotionLayerSummary,
    local: i64,
    catalog: &crate::presets::Catalog,
) -> Option<Edit> {
    use crate::{animation::LayerMode, MotionLayerTrack};
    let mut edit = None;
    egui::CollapsingHeader::new("Edit layer keyframes")
        .default_open(false)
        .show(ui, |ui| {
            for &property in &g.properties {
                ui.push_id(property.label(), |ui| {
                    egui::CollapsingHeader::new(property.label())
                        .default_open(false)
                        .show(ui, |ui| {
                            let Some(layer) = property.get(c).layers.iter().find(|l| l.id == g.id)
                            else {
                                return;
                            };
                            let mut mode = layer.mode;
                            let mut keys = layer.keys.clone();
                            let mut changed = false;
                            egui::ComboBox::from_id_salt("blend-operation")
                                .selected_text(format!("{mode:?}"))
                                .show_ui(ui, |ui| {
                                    for m in
                                        [LayerMode::Add, LayerMode::Multiply, LayerMode::Override]
                                    {
                                        ui.selectable_value(&mut mode, m, format!("{m:?}"));
                                    }
                                });
                            changed |= mode != layer.mode;
                            let mut remove = None;
                            let count = keys.len();
                            egui::ScrollArea::vertical()
                                .id_salt("layer-key-list")
                                .max_height(200.0)
                                .show(ui, |ui| {
                                    for (index, k) in keys.iter_mut().enumerate().take(128) {
                                        ui.push_id(index, |ui| {
                                            let mut seconds =
                                                k.tick as f64 / TICKS_PER_SECOND as f64;
                                            ui.horizontal(|ui| {
                                                let editable = index > 0 && index + 1 < count;
                                                if ui
                                                    .add_enabled(
                                                        editable,
                                                        egui::DragValue::new(&mut seconds)
                                                            .speed(0.001)
                                                            .suffix(" s"),
                                                    )
                                                    .changed()
                                                {
                                                    k.tick = (seconds * TICKS_PER_SECOND as f64)
                                                        .round()
                                                        as i64;
                                                    changed = true;
                                                }
                                                changed |= ui
                                                    .add(
                                                        egui::DragValue::new(&mut k.value)
                                                            .speed(0.01)
                                                            .range(-1_000_000.0..=1_000_000.0),
                                                    )
                                                    .changed();
                                                if ui
                                                    .add_enabled(editable, egui::Button::new("−"))
                                                    .clicked()
                                                {
                                                    remove = Some(index);
                                                }
                                            });
                                            egui::ComboBox::from_id_salt("layer-key-easing")
                                                .selected_text(format!("{:?}", k.easing))
                                                .show_ui(ui, |ui| {
                                                    for e in catalog.easings.values() {
                                                        changed |= ui
                                                            .selectable_value(
                                                                &mut k.easing,
                                                                e.easing,
                                                                &e.name,
                                                            )
                                                            .changed();
                                                    }
                                                });
                                        });
                                    }
                                });
                            if let Some(index) = remove {
                                keys.remove(index);
                                changed = true;
                            }
                            if ui
                                .add_enabled(
                                    local > g.start
                                        && local < g.end
                                        && !keys.iter().any(|k| k.tick == local),
                                    egui::Button::new("Add key at playhead"),
                                )
                                .clicked()
                            {
                                keys.push(Keyframe {
                                    tick: local,
                                    value: layer.value_at(local),
                                    easing: Easing::Linear,
                                });
                                changed = true;
                            }
                            if changed {
                                keys.sort_by_key(|k| k.tick);
                                edit = Some(Edit::SetMotionLayerTrack {
                                    id: c.id.clone(),
                                    layer_id: g.id.clone(),
                                    track: MotionLayerTrack {
                                        property,
                                        mode,
                                        keys,
                                    },
                                });
                            }
                        });
                });
            }
        });
    edit
}

pub fn validate_generator(g: &crate::generator::Generator) -> anyhow::Result<()> {
    g.validate()?;
    if let Some(t) = &g.title {
        let b = super::font_bytes(&t.font_id)?;
        crate::title::TitleRaster::new(t, g.width, g.height, &b)?;
    }
    Ok(())
}
pub fn title_controls(
    ui: &mut egui::Ui,
    g: &mut crate::generator::Generator,
    fonts: &[crate::fonts::FontInfo],
    catalog: &crate::presets::Catalog,
) {
    use crate::title::{Align, RevealMode, RevealOrder, VerticalAlign};
    let Some(t) = g.title.as_mut() else { return };
    ui.label("Title text");
    ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(3));
    let label = fonts
        .iter()
        .find(|f| f.id == t.font_id)
        .map(|f| format!("{} {}", f.family, f.style))
        .unwrap_or_else(|| "Select font".into());
    egui::ComboBox::from_id_salt("title-font")
        .selected_text(label)
        .show_ui(ui, |ui| {
            for f in fonts {
                ui.selectable_value(
                    &mut t.font_id,
                    f.id.clone(),
                    format!("{} {}", f.family, f.style),
                );
            }
        });
    ui.add(
        egui::DragValue::new(&mut g.width)
            .range(1..=4096)
            .prefix("Width "),
    );
    ui.add(
        egui::DragValue::new(&mut g.height)
            .range(1..=4096)
            .prefix("Height "),
    );
    ui.checkbox(&mut t.wrap_words, "Wrap words to canvas");
    ui.add(
        egui::DragValue::new(&mut t.font_px)
            .range(4.0..=512.0)
            .suffix(" px size"),
    );
    ui.add(egui::Slider::new(&mut t.tracking_em, -0.1..=0.5).text("Tracking em"));
    ui.add(egui::Slider::new(&mut t.line_height, 0.8..=3.0).text("Line height"));
    ui.add(
        egui::DragValue::new(&mut t.padding)
            .range(0..=256)
            .prefix("Padding "),
    );
    egui::ComboBox::from_id_salt("title-align")
        .selected_text(format!("{:?}", t.align))
        .show_ui(ui, |ui| {
            for v in Align::ALL {
                ui.selectable_value(&mut t.align, v, format!("{v:?}"));
            }
        });
    egui::ComboBox::from_id_salt("title-vertical")
        .selected_text(format!("{:?}", t.vertical))
        .show_ui(ui, |ui| {
            for v in VerticalAlign::ALL {
                ui.selectable_value(&mut t.vertical, v, format!("{v:?}"));
            }
        });
    ui.horizontal(|ui| {
        ui.label("Fill");
        ui.color_edit_button_srgba_unmultiplied(&mut t.fill);
    });
    ui.horizontal(|ui| {
        ui.label("Outline");
        ui.color_edit_button_srgba_unmultiplied(&mut t.outline);
    });
    ui.add(egui::Slider::new(&mut t.outline_px, 0..=96).text("Outline px"));
    ui.horizontal(|ui| {
        ui.label("Shadow");
        ui.color_edit_button_srgba_unmultiplied(&mut t.shadow);
    });
    ui.add(
        egui::DragValue::new(&mut t.shadow_x)
            .range(-64..=64)
            .prefix("Shadow X "),
    );
    ui.add(
        egui::DragValue::new(&mut t.shadow_y)
            .range(-64..=64)
            .prefix("Shadow Y "),
    );
    ui.add(egui::Slider::new(&mut t.shadow_blur, 0..=32).text("Shadow softness px"));
    ui.horizontal(|ui| {
        ui.label("Outer glow");
        ui.color_edit_button_srgba_unmultiplied(&mut t.glow);
    });
    ui.add(egui::Slider::new(&mut t.glow_blur, 0..=32).text("Glow softness px"));
    ui.add(egui::Slider::new(&mut t.glow_strength, 0..=400).text("Glow strength %"));
    egui::ComboBox::from_id_salt("title-reveal")
        .selected_text(format!("{:?}", t.reveal.mode))
        .show_ui(ui, |ui| {
            for v in RevealMode::ALL {
                ui.selectable_value(&mut t.reveal.mode, v, format!("{v:?}"));
            }
        });
    if t.reveal.mode != RevealMode::None {
        let mut delay = t.reveal.delay_ticks as f64 / TICKS_PER_SECOND as f64;
        let mut duration = t.reveal.duration_ticks as f64 / TICKS_PER_SECOND as f64;
        if ui
            .add(
                egui::DragValue::new(&mut delay)
                    .range(0.0..=600.0)
                    .speed(0.01)
                    .suffix(" s delay"),
            )
            .changed()
        {
            t.reveal.delay_ticks = (delay * TICKS_PER_SECOND as f64).round() as i64;
        }
        if ui
            .add(
                egui::DragValue::new(&mut duration)
                    .range(1.0 / TICKS_PER_SECOND as f64..=600.0)
                    .speed(0.01)
                    .suffix(" s reveal"),
            )
            .changed()
        {
            t.reveal.duration_ticks = (duration * TICKS_PER_SECOND as f64).round() as i64;
        }
        ui.add(egui::Slider::new(&mut t.reveal.stagger, 0.0..=0.95).text("Stagger"));
        ui.add(egui::Slider::new(&mut t.reveal.offset_y, -512.0..=512.0).text("Slide Y px"));
        egui::ComboBox::from_id_salt("title-reveal-order")
            .selected_text(format!("{:?}", t.reveal.order))
            .show_ui(ui, |ui| {
                for v in RevealOrder::ALL {
                    ui.selectable_value(&mut t.reveal.order, v, format!("{v:?}"));
                }
            });
        if t.reveal.mode != RevealMode::Typewriter {
            ui.add(egui::Slider::new(&mut t.reveal.offset_x, -512.0..=512.0).text("Slide X px"));
            ui.add(egui::Slider::new(&mut t.reveal.start_scale, 0.1..=2.0).text("Starting scale"));
            ui.add(
                egui::Slider::new(&mut t.reveal.start_rotation, -180.0..=180.0)
                    .text("Starting rotation °"),
            );
            ui.checkbox(&mut t.reveal.fade, "Fade in during reveal");
        }
        let label = catalog
            .easings
            .values()
            .find(|e| e.easing == t.reveal.easing)
            .map(|e| e.name.as_str())
            .unwrap_or("Custom easing");
        egui::ComboBox::from_id_salt("title-easing")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for e in catalog.easings.values() {
                    ui.selectable_value(&mut t.reveal.easing, e.easing, &e.name);
                }
            });
    }
}
