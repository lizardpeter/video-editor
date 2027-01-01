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
                let before = self.undo.len();
                self.edit(&ops);
                if self.undo.len() > before {
                    if let Some(id) = selection {
                        self.selected = id
                    }
                }
            }
            Err(e) => self.status = e.to_string(),
        }
    }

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
    pub(super) fn header(&mut self, ctx: &egui::Context, idle: bool) {
        egui::TopBottomPanel::top("toolbar")
            .frame(
                egui::Frame::new()
                    .fill(desktop_ui::rgb(0x05070c))
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.set_height(34.);
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(31.), Sense::hover());
                    ui.painter().rect_filled(r, 9., desktop_ui::rgb(0x1f5cff));
                    let p = r.center();
                    for y in [-5., 0., 5.] {
                        ui.painter().add(egui::Shape::line(
                            vec![
                                p + Vec2::new(-9., y - 2.),
                                p + Vec2::new(1., y + 2.),
                                p + Vec2::new(9., y - 1.),
                            ],
                            egui::Stroke::new(1.7_f32, Color32::WHITE),
                        ));
                    }
                    ui.heading("Video Editor");
                    ui.separator();
                    let w = (ui.available_width() - 560.).clamp(60., 220.);
                    ui.add_sized(
                        [w, 30.],
                        egui::Label::new(
                            self.path.file_name().unwrap_or_default().to_string_lossy(),
                        )
                        .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(idle, desktop_ui::primary("Open project"))
                            .clicked()
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Project", &["json"])
                                .pick_file()
                            {
                                self.open_project(path)
                            }
                        }
                        if ui.button("Save project").clicked() {
                            self.save()
                        }
                        if ui
                            .add_enabled(idle && !self.redo.is_empty(), egui::Button::new("Redo"))
                            .clicked()
                        {
                            if let Some(p) = self.redo.pop() {
                                self.invalidate_audio();
                                self.undo.push(std::mem::replace(&mut self.p, p));
                                self.texture = None;
                                self.requested = None;
                                self.displayed = None;
                            }
                        }
                        if ui
                            .add_enabled(idle && !self.undo.is_empty(), egui::Button::new("Undo"))
                            .clicked()
                        {
                            if let Some(p) = self.undo.pop() {
                                self.invalidate_audio();
                                self.redo.push(std::mem::replace(&mut self.p, p));
                                self.texture = None;
                                self.requested = None;
                                self.displayed = None;
                            }
                        }
                        egui::ComboBox::from_id_salt("acceleration")
                            .width(74.)
                            .selected_text(format!("{:?}", self.acceleration))
                            .show_ui(ui, |ui| {
                                for (m, name) in [
                                    (Acceleration::Auto, "Auto"),
                                    (Acceleration::Cpu, "CPU"),
                                    (Acceleration::Gpu, "GPU"),
                                ] {
                                    ui.selectable_value(&mut self.acceleration, m, name);
                                }
                            });
                        ui.label("Render");
                    });
                });
            });
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(desktop_ui::rgb(0x05070c))
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.media_tab, 0, "Edit");
                    ui.selectable_value(&mut self.media_tab, 3, "Color");
                    ui.separator();
                    ui.add_sized(
                        [(ui.available_width() - 500.).max(80.), 28.],
                        egui::Label::new(&self.status).truncate(),
                    )
                    .on_hover_text(&self.status);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(idle, desktop_ui::primary("Export MP4"))
                            .clicked()
                        {
                            self.stop_playback();
                            self.launch(ctx, false, false)
                        }
                        if self.p.timeline_range.is_some()
                            && ui
                                .add_enabled(
                                    idle && cfg!(feature = "native-media"),
                                    egui::Button::new("Export marked"),
                                )
                                .clicked()
                        {
                            self.stop_playback();
                            self.launch(ctx, false, true)
                        }
                        if ui.button("Browse…").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name("output.mp4")
                                .add_filter("Video", &["mp4"])
                                .save_file()
                            {
                                self.output = path.to_string_lossy().into_owned()
                            }
                        }
                        ui.add(egui::TextEdit::singleline(&mut self.output).desired_width(150.));
                    });
                });
            });
    }

    pub(super) fn shot_tools(&mut self, ui: &mut egui::Ui, c: &Clip) {
        if let Some(m) = &c.roto {
            ui.collapsing(format!("Rotoscope · {} masks", m.frames.len()), |ui| {
                let mut next = m.clone();
                let mut changed = ui.checkbox(&mut next.invert, "Invert mask").changed();
                changed |= ui
                    .checkbox(&mut next.passthrough, "Show outside masks")
                    .changed();
                if changed {
                    self.action(
                        &c.id,
                        Action::Mask {
                            new_id: None,
                            matte: next,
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
                    let key = ui.id().with("transition");
                    let mut params = ui
                        .data(|d| d.get_temp::<(usize, u64, f64)>(key))
                        .unwrap_or_else(|| {
                            (
                                TRANSITIONS
                                    .iter()
                                    .position(|v| Some(v.0) == style)
                                    .unwrap_or(0),
                                frames,
                                strength,
                            )
                        });
                    egui::ComboBox::from_id_salt("style")
                        .selected_text(TRANSITIONS[params.0].1)
                        .show_ui(ui, |ui| {
                            for (i, (_, name)) in TRANSITIONS.iter().enumerate() {
                                ui.selectable_value(&mut params.0, i, *name);
                            }
                        });
                    ui.add(egui::Slider::new(&mut params.1, 2..=max).text("Frames per side"));
                    ui.add(egui::Slider::new(&mut params.2, 0.01..=1.).text("Strength"));
                    ui.data_mut(|d| d.insert_temp(key, params));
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

    pub(super) fn program(&mut self, ctx: &egui::Context, idle: bool, max: u64) {
        egui::CentralPanel::default()
            .frame(desktop_ui::panel())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Program");
                    ui.label(format!(
                        "{} × {} · {:.2} fps",
                        self.p.width,
                        self.p.height,
                        self.p.fps.num as f64 / self.p.fps.den as f64
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(idle, egui::Button::new("Refresh")).clicked() {
                            self.requested = None;
                        }
                        if ui
                            .add_enabled(
                                cfg!(feature = "native-media"),
                                egui::Checkbox::new(&mut self.audio_enabled, "Audio"),
                            )
                            .changed()
                        {
                            self.stop_playback();
                        }
                    });
                });
                let (r, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), (ui.available_height() - 72.).max(30.)),
                    Sense::hover(),
                );
                ui.painter().rect_filled(r, 9., desktop_ui::rgb(0x04070e));
                if let Some(t) = &self.texture {
                    let sz = t.size_vec2();
                    let k = ((r.width() - 12.) / sz.x)
                        .min((r.height() - 12.) / sz.y)
                        .max(0.01);
                    let dst = Rect::from_center_size(r.center(), sz * k);
                    ui.painter().image(
                        t.id(),
                        dst,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "Loading preview…",
                        egui::FontId::proportional(13.),
                        Color32::LIGHT_GRAY,
                    );
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(desktop_ui::timecode(self.frame, self.p.fps))
                            .monospace()
                            .color(desktop_ui::rgb(0x52e5ff)),
                    );
                    ui.add_space(((ui.available_width() - 280.) * 0.5).max(0.));
                    if ui.button("|<").clicked() {
                        self.stop_playback();
                        self.frame = 0;
                    }
                    if ui.button("<").clicked() {
                        self.stop_playback();
                        self.frame = self.frame.saturating_sub(1);
                    }
                    if ui
                        .add(desktop_ui::primary(if self.is_playing() {
                            "Pause"
                        } else {
                            "Play"
                        }))
                        .clicked()
                    {
                        if self.is_playing() {
                            self.stop_playback();
                        } else {
                            if self.frame >= max {
                                self.frame = 0;
                            }
                            self.start_playback();
                        }
                    }
                    if ui.button(">").clicked() {
                        self.stop_playback();
                        self.frame = self.frame.saturating_add(1).min(max);
                    }
                    if ui.button(">|").clicked() {
                        self.stop_playback();
                        self.frame = max;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.monospace(desktop_ui::timecode(max, self.p.fps));
                    });
                });
                ui.spacing_mut().slider_width = ui.available_width();
                if ui
                    .add(egui::Slider::new(&mut self.frame, 0..=max).show_value(false))
                    .changed()
                {
                    self.stop_playback();
                }
            });
    }
}
