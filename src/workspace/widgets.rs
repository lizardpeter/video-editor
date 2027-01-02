//! Shared workspace presentation helpers. All edits go through the engine's typed API.
use super::{
    form,
    view::{texture, Texture, Wake},
};
use crate::{
    animation::{Easing, Keyframe},
    Clip, Edit, Property, Rate, TICKS_PER_SECOND,
};
pub fn primary(label: &str) -> form::Button {
    form::Button::new(label).primary()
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
pub fn properties(
    ui: &mut form::Form,
    c: &Clip,
    local: i64,
    grade_only: bool,
    video: bool,
    audio: bool,
) -> Vec<Edit> {
    let mut ops = vec![];
    let defaults = Clip::new(String::new(), String::new(), 0, 0, 1, 0);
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
        if !(if props.contains(&Property::Volume) {
            audio
        } else {
            video
        }) {
            continue;
        }
        if grade_only && !props.contains(&Property::Warmth) {
            continue;
        }
        form::CollapsingHeader::new(name)
            .default_open(open || grade_only)
            .show(ui, |ui| {
                for &property in props {
                    let curve = property.get(c);
                    let mut value = curve.base_sample(local);
                    let key = curve.keys.iter().find(|k| k.tick == local);
                    let (min, max) = property.range();
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [(ui.available_width() - 145.).clamp(65., 180.), 24.],
                            form::Label::new(if curve.layers.is_empty() {
                                property.label().to_owned()
                            } else {
                                format!("{} · base", property.label())
                            }),
                        );
                        let changed = ui
                            .add_sized(
                                [58., 24.],
                                form::DragValue::new(&mut value).range(min..=max).speed(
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
                            .changed();
                        let toggle = ui.keyframe(key.is_some()).clicked();
                        let reset = ui.reset_value().clicked();
                        if reset {
                            value = property.get(&defaults).default;
                        }
                        if changed || reset {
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
                        } else if toggle {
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
    ctx: &Wake,
    mode: crate::scopes::Scope,
    image: &image::RgbaImage,
) -> Option<Texture> {
    let scope = crate::scopes::render(mode, image.width(), image.height(), image.as_raw()).ok()?;
    Some(texture(scope, ctx))
}
pub fn value_graph(ui: &mut form::Form, c: &Clip, property: Property, tick: i64) -> Option<Edit> {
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

    let values: Vec<_> = points.iter().map(|(_, v)| *v).collect();
    let bases: Vec<_> = base.iter().map(|(_, v)| *v).collect();
    ui.graph(
        &values,
        lo,
        hi,
        Some(tick as f32 / c.duration as f32),
        (!curve.layers.is_empty()).then_some(bases),
    );
    if !curve.layers.is_empty() {
        ui.label("Blue: composed value · Amber: editable base");
    }
    let mut edit = None;
    ui.scroll("key-list", 140.0, |ui| {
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
                        form::DragValue::new(&mut time)
                            .range(0.0..=c.duration as f64 / TICKS_PER_SECOND as f64)
                            .speed(0.001)
                            .suffix(" s"),
                    );
                    let b = ui.add(form::DragValue::new(&mut value).speed(0.01));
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
    ui: &mut form::Form,
    duration: i64,
    start: i64,
    end: i64,
    enabled: bool,
    weight: f64,
) {
    ui.strip(
        start as f32 / duration as f32,
        end as f32 / duration as f32,
        enabled,
        weight as f32,
    );
}
pub fn layer_tracks(
    ui: &mut form::Form,
    c: &Clip,
    g: &crate::MotionLayerSummary,
    local: i64,
    catalog: &crate::presets::Catalog,
) -> Option<Edit> {
    use crate::{animation::LayerMode, MotionLayerTrack};
    let mut edit = None;
    form::CollapsingHeader::new("Edit layer keyframes")
        .default_open(false)
        .show(ui, |ui| {
            for &property in &g.properties {
                ui.push_id(property.label(), |ui| {
                    form::CollapsingHeader::new(property.label())
                        .default_open(false)
                        .show(ui, |ui| {
                            let Some(layer) = property.get(c).layers.iter().find(|l| l.id == g.id)
                            else {
                                return;
                            };
                            let mut mode = layer.mode;
                            let mut keys = layer.keys.clone();
                            let mut changed = false;
                            form::ComboBox::from_id_salt("blend-operation")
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
                            ui.scroll("layer-key-list", 200.0, |ui| {
                                for (index, k) in keys.iter_mut().enumerate().take(128) {
                                    ui.push_id(index, |ui| {
                                        let mut seconds = k.tick as f64 / TICKS_PER_SECOND as f64;
                                        ui.horizontal(|ui| {
                                            let editable = index > 0 && index + 1 < count;
                                            if ui
                                                .add_enabled(
                                                    editable,
                                                    form::DragValue::new(&mut seconds)
                                                        .speed(0.001)
                                                        .suffix(" s"),
                                                )
                                                .changed()
                                            {
                                                k.tick = (seconds * TICKS_PER_SECOND as f64).round()
                                                    as i64;
                                                changed = true;
                                            }
                                            changed |= ui
                                                .add(
                                                    form::DragValue::new(&mut k.value)
                                                        .speed(0.01)
                                                        .range(-1_000_000.0..=1_000_000.0),
                                                )
                                                .changed();
                                            if ui
                                                .add_enabled(editable, form::Button::new("−"))
                                                .clicked()
                                            {
                                                remove = Some(index);
                                            }
                                        });
                                        form::ComboBox::from_id_salt("layer-key-easing")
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
                                    form::Button::new("Add key at playhead"),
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
    ui: &mut form::Form,
    g: &mut crate::generator::Generator,
    fonts: &[crate::fonts::FontInfo],
    catalog: &crate::presets::Catalog,
) {
    use crate::title::{Align, RevealMode, RevealOrder, VerticalAlign};
    let Some(t) = g.title.as_mut() else { return };
    ui.label("Title text");
    ui.add(form::TextEdit::multiline(&mut t.text).desired_rows(3));
    let label = fonts
        .iter()
        .find(|f| f.id == t.font_id)
        .map(|f| format!("{} {}", f.family, f.style))
        .unwrap_or_else(|| "Select font".into());
    form::ComboBox::from_id_salt("title-font")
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
        form::DragValue::new(&mut g.width)
            .range(1..=4096)
            .prefix("Width "),
    );
    ui.add(
        form::DragValue::new(&mut g.height)
            .range(1..=4096)
            .prefix("Height "),
    );
    ui.checkbox(&mut t.wrap_words, "Wrap words to canvas");
    ui.add(
        form::DragValue::new(&mut t.font_px)
            .range(4.0..=512.0)
            .suffix(" px size"),
    );
    ui.add(form::Slider::new(&mut t.tracking_em, -0.1..=0.5).text("Tracking em"));
    ui.add(form::Slider::new(&mut t.line_height, 0.8..=3.0).text("Line height"));
    ui.add(
        form::DragValue::new(&mut t.padding)
            .range(0..=256)
            .prefix("Padding "),
    );
    form::ComboBox::from_id_salt("title-align")
        .selected_text(format!("{:?}", t.align))
        .show_ui(ui, |ui| {
            for v in Align::ALL {
                ui.selectable_value(&mut t.align, v, format!("{v:?}"));
            }
        });
    form::ComboBox::from_id_salt("title-vertical")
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
    ui.add(form::Slider::new(&mut t.outline_px, 0..=96).text("Outline px"));
    ui.horizontal(|ui| {
        ui.label("Shadow");
        ui.color_edit_button_srgba_unmultiplied(&mut t.shadow);
    });
    ui.add(
        form::DragValue::new(&mut t.shadow_x)
            .range(-64..=64)
            .prefix("Shadow X "),
    );
    ui.add(
        form::DragValue::new(&mut t.shadow_y)
            .range(-64..=64)
            .prefix("Shadow Y "),
    );
    ui.add(form::Slider::new(&mut t.shadow_blur, 0..=32).text("Shadow softness px"));
    ui.horizontal(|ui| {
        ui.label("Outer glow");
        ui.color_edit_button_srgba_unmultiplied(&mut t.glow);
    });
    ui.add(form::Slider::new(&mut t.glow_blur, 0..=32).text("Glow softness px"));
    ui.add(form::Slider::new(&mut t.glow_strength, 0..=400).text("Glow strength %"));
    form::ComboBox::from_id_salt("title-reveal")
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
                form::DragValue::new(&mut delay)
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
                form::DragValue::new(&mut duration)
                    .range(1.0 / TICKS_PER_SECOND as f64..=600.0)
                    .speed(0.01)
                    .suffix(" s reveal"),
            )
            .changed()
        {
            t.reveal.duration_ticks = (duration * TICKS_PER_SECOND as f64).round() as i64;
        }
        ui.add(form::Slider::new(&mut t.reveal.stagger, 0.0..=0.95).text("Stagger"));
        ui.add(form::Slider::new(&mut t.reveal.offset_y, -512.0..=512.0).text("Slide Y px"));
        form::ComboBox::from_id_salt("title-reveal-order")
            .selected_text(format!("{:?}", t.reveal.order))
            .show_ui(ui, |ui| {
                for v in RevealOrder::ALL {
                    ui.selectable_value(&mut t.reveal.order, v, format!("{v:?}"));
                }
            });
        if t.reveal.mode != RevealMode::Typewriter {
            ui.add(form::Slider::new(&mut t.reveal.offset_x, -512.0..=512.0).text("Slide X px"));
            ui.add(form::Slider::new(&mut t.reveal.start_scale, 0.1..=2.0).text("Starting scale"));
            ui.add(
                form::Slider::new(&mut t.reveal.start_rotation, -180.0..=180.0)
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
        form::ComboBox::from_id_salt("title-easing")
            .selected_text(label)
            .show_ui(ui, |ui| {
                for e in catalog.easings.values() {
                    ui.selectable_value(&mut t.reveal.easing, e.easing, &e.name);
                }
            });
    }
}
