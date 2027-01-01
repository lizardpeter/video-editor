//! Desktop editing for the same typed keys used by the CLI.
use eframe::egui;
use video_editor::{
    surface::{SurfaceKey, SurfacePin, FULL},
    Clip, Edit,
};

pub fn inspector(ui: &mut egui::Ui, clip: &Clip, local: i64) -> Option<Edit> {
    let mut edit = None;
    let set = |surface| Edit::SetSurface {
        id: clip.id.clone(),
        surface,
    };
    ui.push_id(("surface", &clip.id), |ui| {
        egui::CollapsingHeader::new("Perspective • Corner pin")
            .default_open(clip.surface.is_some())
            .show(ui, |ui| {
                let Some(pin) = &clip.surface else {
                    if ui.button("Fly to full frame").clicked() {
                        edit = Some(Edit::FlyToFullFrame {
                            id: clip.id.clone(),
                        });
                    }
                    if ui.button("Pin to four corners").clicked() {
                        edit = Some(set(Some(SurfacePin {
                            keys: vec![SurfaceKey {
                                tick: local,
                                corners: FULL,
                            }],
                        })));
                    }
                    return;
                };
                if ui.button("Remove corner pin").clicked() {
                    edit = Some(set(None));
                    return;
                }
                let Ok(mut corners) = pin.at(local) else {
                    return;
                };
                let index = pin.keys.binary_search_by_key(&local, |k| k.tick);
                ui.label(format!(
                    "{} keys  •  canvas coordinates in %",
                    pin.keys.len()
                ));
                let mut insert = false;
                egui::Grid::new("points")
                    .num_columns(3)
                    .spacing([6., 4.])
                    .show(ui, |ui| {
                        ui.label("Corner");
                        ui.label("X");
                        ui.label("Y");
                        ui.end_row();
                        for (name, point) in
                            ["Top left", "Top right", "Bottom right", "Bottom left"]
                                .iter()
                                .zip(&mut corners)
                        {
                            ui.label(*name);
                            for coord in point {
                                let mut percent = *coord * 100.;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut percent)
                                            .speed(0.1)
                                            .range(-800.0..=900.0)
                                            .max_decimals(3),
                                    )
                                    .changed()
                                {
                                    *coord = percent / 100.;
                                    insert = true;
                                }
                            }
                            ui.end_row();
                        }
                    });
                ui.horizontal_wrapped(|ui| {
                    insert |= ui
                        .add_enabled(index.is_err(), egui::Button::new("Add key"))
                        .clicked();
                    if ui.button("Fill frame").clicked() {
                        corners = FULL;
                        insert = true;
                    }
                    if let Ok(i) = index {
                        if ui
                            .add_enabled(pin.keys.len() > 1, egui::Button::new("Delete key"))
                            .clicked()
                        {
                            let mut next = pin.clone();
                            next.keys.remove(i);
                            edit = Some(set(Some(next)));
                        }
                    }
                });
                if insert {
                    let mut next = pin.clone();
                    next.set_key(SurfaceKey {
                        tick: local,
                        corners,
                    });
                    edit = Some(set(Some(next)));
                }
            });
    });
    edit
}
