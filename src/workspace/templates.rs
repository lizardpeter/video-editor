use super::{egui, seconds, Editor, MediaKind, TICKS_PER_SECOND};

impl Editor {
    pub(super) fn template_controls(&mut self, ui: &mut egui::Ui, idle: bool) {
        ui.strong("Subject switch");
        ui.weak("Two lines behind a masked subject. The background ripples into the next shot.");
        let t = &mut self.template;
        if t.peak_tick
            .is_some_and(|tick| !self.p.markers.iter().any(|m| m.tick == tick))
        {
            t.peak_tick = None;
        }
        for (label, slot) in [
            ("Masked shot", &mut t.outgoing),
            ("Next shot", &mut t.incoming),
        ] {
            ui.label(label);
            egui::ComboBox::from_id_salt(label)
                .width(ui.available_width())
                .selected_text(if slot.is_empty() {
                    "Choose timeline clip"
                } else {
                    slot.as_str()
                })
                .show_ui(ui, |ui| {
                    for c in &self.p.clips {
                        if self.p.assets[&c.asset].kind != MediaKind::Video {
                            continue;
                        }
                        let mask = if c.roto.is_some() { " • masked" } else { "" };
                        ui.selectable_value(
                            slot,
                            c.id.clone(),
                            format!("{} · {:.2}s{mask}", c.id, seconds(c.duration)),
                        );
                    }
                });
        }
        for (label, slot) in [
            ("Headline", &mut t.headline),
            ("Yellow accent", &mut t.accent),
        ] {
            ui.add(
                egui::TextEdit::singleline(slot)
                    .hint_text(label)
                    .char_limit(80)
                    .desired_width(f32::INFINITY),
            );
        }
        ui.horizontal(|ui| {
            ui.label("Overlap");
            let mut ms = seconds(t.overlap_ticks) * 1000.;
            if ui
                .add(
                    egui::DragValue::new(&mut ms)
                        .range(1.0..=60000.)
                        .suffix(" ms"),
                )
                .changed()
            {
                t.overlap_ticks = (ms * 240.).round() as i64;
            }
        });
        ui.label("Peak timing");
        egui::ComboBox::from_id_salt("switch-timing")
            .width(ui.available_width())
            .selected_text(t.peak_tick.map_or_else(
                || "After last picture".to_owned(),
                |tick| format!("Peak at {:.3}s", seconds(tick)),
            ))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut t.peak_tick, None, "After last picture");
                for marker in &self.p.markers {
                    ui.selectable_value(
                        &mut t.peak_tick,
                        Some(marker.tick),
                        format!(
                            "{:.3}s · {:?} {}",
                            seconds(marker.tick),
                            marker.kind,
                            marker.label
                        ),
                    );
                }
            });
        ui.weak("Adds five silent layers. Existing sound stays in place.");
        if t.peak_tick.is_some() {
            ui.weak("The transition will overlay any picture at this time.");
        }
        let ready = !t.outgoing.is_empty()
            && !t.incoming.is_empty()
            && !t.headline.trim().is_empty()
            && !t.accent.trim().is_empty();
        if ui
            .add_enabled(
                idle && !self.is_playing() && ready,
                egui::Button::new("Insert subject switch"),
            )
            .clicked()
        {
            match self.template.plan(&self.p) {
                Err(e) => self.status = format!("{e:#}"),
                Ok(plan) => {
                    let revision = self.revision;
                    self.edit(&plan.edits);
                    if revision != self.revision {
                        let fps = self.p.fps;
                        let base = i128::from(TICKS_PER_SECOND) * i128::from(fps.den);
                        self.frame = ((i128::from(plan.start) * i128::from(fps.num) + base - 1)
                            / base) as u64;
                        self.selected = self.p.clips.last().map(|c| c.id.clone());
                        self.status = format!(
                            "Subject switch · {:.3}–{:.3}s · peak {:.3}s",
                            seconds(plan.start),
                            seconds(plan.end),
                            seconds(plan.peak)
                        );
                    }
                }
            }
        }
    }
}
