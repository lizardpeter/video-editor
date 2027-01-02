//! Geometry and lighting shared by the desktop and WebAssembly views.
use super::view::{column, row};
use gpui::{prelude::*, *};

pub fn glow(color: u32, r: f32) -> BoxShadow {
    BoxShadow {
        color: rgba(color).into(),
        offset: point(px(0.), px(1.)),
        blur_radius: px(r),
        spread_radius: px(0.),
        inset: false,
    }
}
pub fn wash(a: u32, b: u32) -> Background {
    linear_gradient(
        160.,
        linear_color_stop(rgb(a), 0.),
        linear_color_stop(rgb(b), 1.),
    )
}
pub fn symbol(name: &'static str, size: f32, color: u32) -> Div {
    div().flex_none().size(px(size)).child(
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let mut draw = |v: &[(i32, i32)], fill: bool, col: u32| {
                    let pos = |(x, y): (i32, i32)| {
                        bounds.origin + point(px(size * x as f32 / 24.), px(size * y as f32 / 24.))
                    };
                    let mut path = if fill {
                        PathBuilder::fill()
                    } else {
                        PathBuilder::stroke(px((size * 0.083).max(1.45)))
                    };
                    path.move_to(pos(v[0]));
                    for &p in &v[1..] {
                        path.line_to(pos(p))
                    }
                    if fill {
                        path.close()
                    }
                    if let Ok(p) = path.build() {
                        w.paint_path(p, rgb(col))
                    }
                };
                let lines: &[&[(i32, i32)]] = match name {
                    "logo" => {
                        draw(
                            &[(2, 4), (10, 4), (15, 12), (10, 20), (2, 20), (7, 12)],
                            true,
                            0xffffff,
                        );
                        draw(
                            &[(12, 4), (21, 10), (21, 14), (12, 20), (17, 12)],
                            true,
                            0x6ce7ff,
                        );
                        &[]
                    }
                    "play" => {
                        draw(&[(6, 3), (21, 12), (6, 21)], true, color);
                        &[]
                    }
                    "pause" => {
                        draw(&[(5, 4), (10, 4), (10, 20), (5, 20)], true, color);
                        draw(&[(14, 4), (19, 4), (19, 20), (14, 20)], true, color);
                        &[]
                    }
                    "next" => &[&[(8, 4), (16, 12), (8, 20)]],
                    "prev" => &[&[(16, 4), (8, 12), (16, 20)]],
                    "last" => &[&[(5, 5), (14, 12), (5, 19)], &[(18, 4), (18, 20)]],
                    "first" => &[&[(19, 5), (10, 12), (19, 19)], &[(6, 4), (6, 20)]],
                    "reset" => &[
                        &[(3, 3), (3, 10), (10, 10)],
                        &[
                            (3, 10),
                            (7, 5),
                            (12, 4),
                            (17, 6),
                            (20, 10),
                            (19, 16),
                            (15, 20),
                            (9, 20),
                            (5, 17),
                        ],
                    ],
                    "undo" => &[
                        &[(9, 5), (3, 11), (9, 17)],
                        &[(4, 11), (15, 11), (19, 13), (21, 18)],
                    ],
                    "redo" => &[
                        &[(15, 5), (21, 11), (15, 17)],
                        &[(20, 11), (9, 11), (5, 13), (3, 18)],
                    ],
                    "folder" => &[
                        &[(2, 6), (10, 6), (12, 9), (22, 9), (22, 20), (2, 20), (2, 5)],
                        &[(3, 12), (21, 12)],
                    ],
                    "inspector" => &[
                        &[(3, 6), (12, 6)],
                        &[(16, 6), (21, 6)],
                        &[(3, 17), (7, 17)],
                        &[(11, 17), (21, 17)],
                        &[(12, 3), (16, 3), (16, 9), (12, 9), (12, 3)],
                        &[(7, 14), (11, 14), (11, 20), (7, 20), (7, 14)],
                    ],
                    "timeline" => &[
                        &[(3, 5), (12, 5), (12, 10), (3, 10), (3, 5)],
                        &[(9, 14), (21, 14), (21, 19), (9, 19), (9, 14)],
                        &[(16, 2), (16, 12)],
                    ],
                    "monitor" => &[
                        &[(2, 4), (22, 4), (22, 17), (2, 17), (2, 4)],
                        &[(12, 17), (12, 21)],
                        &[(7, 21), (17, 21)],
                    ],
                    "upload" => &[
                        &[(5, 10), (12, 3), (19, 10)],
                        &[(12, 4), (12, 16)],
                        &[(3, 15), (3, 21), (21, 21), (21, 15)],
                    ],
                    "save" => &[
                        &[(4, 3), (16, 3), (21, 8), (21, 21), (4, 21), (4, 3)],
                        &[(8, 3), (8, 9), (16, 9), (16, 3)],
                        &[(8, 21), (8, 14), (17, 14), (17, 21)],
                    ],
                    "key-off" => &[&[(12, 2), (22, 12), (12, 22), (2, 12), (12, 2)]],
                    "key-on" => {
                        draw(&[(12, 2), (22, 12), (12, 22), (2, 12)], true, color);
                        &[]
                    }
                    "checked" => &[&[(3, 12), (9, 18), (21, 5)]],
                    "unchecked" => &[&[(4, 4), (20, 4), (20, 20), (4, 20), (4, 4)]],
                    "expand" => &[&[(5, 9), (12, 16), (19, 9)]],
                    "video" => &[
                        &[(2, 6), (15, 6), (15, 18), (2, 18), (2, 6)],
                        &[(15, 10), (22, 6), (22, 18), (15, 14)],
                    ],
                    "edit" => &[
                        &[(3, 17), (16, 4), (20, 8), (7, 21), (3, 21), (3, 17)],
                        &[(13, 7), (17, 11)],
                    ],
                    "color" => &[
                        &[(3, 9), (3, 19)],
                        &[(9, 3), (9, 19)],
                        &[(15, 7), (15, 19)],
                        &[(21, 11), (21, 19)],
                    ],
                    "create" => &[&[
                        (12, 2),
                        (15, 9),
                        (22, 12),
                        (15, 15),
                        (12, 22),
                        (9, 15),
                        (2, 12),
                        (9, 9),
                        (12, 2),
                    ]],
                    "plus" => &[&[(12, 4), (12, 20)], &[(4, 12), (20, 12)]],
                    "audio" => &[
                        &[(2, 9), (6, 9), (11, 5), (11, 19), (6, 15), (2, 15), (2, 9)],
                        &[(15, 8), (17, 12), (15, 16)],
                        &[(18, 4), (22, 12), (18, 20)],
                    ],
                    "muted" => &[
                        &[(2, 9), (6, 9), (11, 5), (11, 19), (6, 15), (2, 15), (2, 9)],
                        &[(15, 9), (21, 15)],
                        &[(15, 15), (21, 9)],
                    ],
                    _ => &[],
                };
                for v in lines {
                    draw(v, false, color)
                }
            },
        )
        .size_full(),
    )
}
pub fn heading(icon: &'static str, text: &'static str) -> Div {
    row()
        .gap(px(9.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(15.))
        .child(symbol(icon, 17., 0x63daff))
        .child(text)
}
pub fn emblem() -> Div {
    let card = |x, y, a, b| {
        div()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(70.))
            .h(px(47.))
            .rounded(px(10.))
            .border_1()
            .border_color(rgba(0xb9d9ff65))
            .bg(wash(a, b))
    };
    div()
        .relative()
        .w(px(102.))
        .h(px(73.))
        .flex_none()
        .child(card(2., 1., 0x4153bf, 0x201959))
        .child(card(29., 9., 0x2eaacb, 0x22419f))
        .child(
            card(15., 19., 0x509cff, 0x2932d3)
                .shadow(vec![glow(0x3456ff92, 42.)])
                .flex()
                .items_center()
                .justify_center()
                .child(symbol("play", 24., 0xffffff)),
        )
}
pub fn details(title: &str, entries: Vec<(&'static str, String)>) -> Div {
    let mut panel = column()
        .w_full()
        .gap(px(13.))
        .p_3()
        .rounded_lg()
        .bg(rgba(0x09112674))
        .border_1()
        .border_color(rgba(0x819ced29))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        );
    for (name, val) in entries {
        panel = panel.child(
            row()
                .justify_between()
                .text_size(px(13.))
                .child(div().text_color(rgb(0x9db1d4)).child(name))
                .child(div().font_weight(FontWeight::MEDIUM).child(val)),
        )
    }
    panel
}
