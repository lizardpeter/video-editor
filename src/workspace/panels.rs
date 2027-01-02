use super::*;
use editor_interface::{Action, TRANSITIONS};

impl Editor {
    pub(super) fn action(&mut self, id: &str, act: Action) {
        let selection = match &act {
            Action::Split { new_id, .. }
            | Action::Duplicate { new_id }
            | Action::Mask {
                new_id: Some(new_id),
                ..
            } => Some(Some(new_id.clone())),
            Action::Remove => Some(None),
            _ => None,
        };
        match editor_interface::plan(&self.p, id, act) {
            Ok(ops) => {
                let before = self.revision;
                self.edit(&ops);
                if self.revision != before {
                    if let Some(id) = selection {
                        self.selected = id
                    }
                }
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    pub(super) fn shot_tools(&mut self, ui: &mut form::Form, c: &Clip) {
        if let Some(m) = &c.roto {
            ui.collapsing(format!("Rotoscope · {} masks", m.frames.len()), |ui| {
                let (mut invert, mut pass) = (m.invert, m.passthrough);
                let mut changed = ui.checkbox(&mut invert, "Invert mask").changed();
                changed |= ui.checkbox(&mut pass, "Show outside masks").changed();
                if changed {
                    self.action(
                        &c.id,
                        Action::Mask {
                            new_id: None,
                            matte: crate::roto::Matte {
                                invert,
                                passthrough: pass,
                                ..m.clone()
                            },
                        },
                    )
                }
                if ui.button("Remove masks").clicked() {
                    self.action(&c.id, Action::ClearMask)
                }
            });
        }
        let Some(j) = editor_interface::outgoing(&self.p, c) else {
            return;
        };
        let (frames, max, strength, style, clearable, frame) = (
            j.frames,
            j.max_frames,
            j.strength,
            j.style,
            j.clearable,
            j.frame,
        );
        ui.push_id(&c.id, |ui| {
            ui.collapsing("Shot transition", |ui| {
                if max >= 2 {
                    let mut params = self.transition.get(&c.id).copied().unwrap_or_else(|| {
                        (
                            TRANSITIONS
                                .iter()
                                .position(|v| Some(v.0) == style)
                                .unwrap_or(0),
                            frames,
                            strength,
                        )
                    });
                    form::ComboBox::from_id_salt("style")
                        .selected_text(TRANSITIONS[params.0].1)
                        .show_ui(ui, |ui| {
                            for (i, (_, name)) in TRANSITIONS.iter().enumerate() {
                                ui.selectable_value(&mut params.0, i, *name);
                            }
                        });
                    ui.add(form::Slider::new(&mut params.1, 2..=max).text("Frames per side"));
                    ui.add(form::Slider::new(&mut params.2, 0.01..=1.).text("Strength"));
                    self.transition.insert(c.id.clone(), params);
                    if ui
                        .button(if style.is_some() {
                            "Update transition"
                        } else {
                            "Add transition"
                        })
                        .clicked()
                    {
                        self.action(
                            &c.id,
                            Action::Transition {
                                style: Some(TRANSITIONS[params.0].0),
                                frames: params.1,
                                strength: params.2,
                            },
                        );
                    }
                }
                if ui.button("View cut").clicked() {
                    self.stop_playback();
                    self.frame = frame
                }
                if clearable && ui.button("Clear transition").clicked() {
                    self.action(
                        &c.id,
                        Action::Transition {
                            style: None,
                            frames: 0,
                            strength: 1.,
                        },
                    )
                }
            });
        });
    }
}
