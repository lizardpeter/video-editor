//! Typed inspector bindings. GPUI builds and owns the element tree. Events carry
//! a stable section/field identity so a scroll or a collapsed section can't edit a neighbour.
use super::view::{button, column, row, Texture, Workspace};
use gpui::{prelude::*, *};
use std::{collections::HashSet, ops::RangeInclusive};
#[derive(Default)]
pub struct State {
    pub click: Option<String>,
    pub input: Option<(String, String)>,
    pub focus: Option<super::field::Field>,
    expanded: HashSet<String>,
    menu: Option<String>,
    pub scrub: Option<(String, f32, f64, f64)>,
}
pub struct Form<'a, 'b> {
    cx: &'a mut Context<'b, Workspace>,
    state: &'a mut State,
    nodes: Vec<AnyElement>,
    path: String,
    count: usize,
    width: f32,
    enabled: bool,
    width_hint: Option<f32>,
}
pub struct Response(bool);
impl Response {
    pub fn clicked(&self) -> bool {
        self.0
    }
    pub fn changed(&self) -> bool {
        self.0
    }
}
pub trait Control {
    fn draw(self, ui: &mut Form) -> Response;
}
impl<'a, 'b> Form<'a, 'b> {
    pub fn new(
        cx: &'a mut Context<'b, Workspace>,
        state: &'a mut State,
        name: String,
        width: f32,
    ) -> Self {
        Self {
            cx,
            state,
            path: name,
            width,
            nodes: vec![],
            count: 0,
            enabled: true,
            width_hint: None,
        }
    }
    pub fn finish(self) -> Vec<AnyElement> {
        self.nodes
    }
    pub fn push(&mut self, node: impl IntoElement) {
        self.nodes
            .push(div().flex_none().min_w_0().child(node).into_any_element())
    }
    fn id(&mut self) -> String {
        self.count += 1;
        format!("{}/{}", self.path, self.count)
    }
    fn hit(&mut self, id: &str) -> bool {
        if self.enabled && self.state.click.as_deref() == Some(id) {
            self.state.click = None;
            true
        } else {
            false
        }
    }
    pub fn available_width(&self) -> f32 {
        self.width
    }
    pub fn add(&mut self, control: impl Control) -> Response {
        control.draw(self)
    }
    pub fn add_sized(&mut self, size: [f32; 2], control: impl Control) -> Response {
        self.width_hint = Some(size[0]);
        let r = self.add(control);
        self.width_hint = None;
        r
    }
    pub fn add_enabled(&mut self, b: bool, control: impl Control) -> Response {
        self.add_enabled_ui(b, |ui| ui.add(control))
    }
    pub fn add_enabled_ui<R>(&mut self, b: bool, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.enabled;
        self.enabled &= b;
        let r = f(self);
        self.enabled = old;
        r
    }
    pub fn push_id(&mut self, k: impl std::fmt::Debug, f: impl FnOnce(&mut Self)) {
        let path = std::mem::take(&mut self.path);
        let count = self.count;
        self.path = format!("{path}/{k:?}");
        self.count = 0;
        f(self);
        self.path = path;
        self.count = count;
    }
    fn group(&mut self, d: Div, f: impl FnOnce(&mut Self)) {
        let nodes = std::mem::take(&mut self.nodes);
        let id = self.id();
        self.push_id(id, f);
        let children = std::mem::replace(&mut self.nodes, nodes);
        if !children.is_empty() {
            self.push(d.children(children))
        }
    }
    pub fn horizontal(&mut self, f: impl FnOnce(&mut Self)) {
        self.group(row().flex_wrap().w_full().gap(px(6.)), f)
    }
    pub fn horizontal_wrapped(&mut self, f: impl FnOnce(&mut Self)) {
        self.horizontal(f)
    }
    pub fn vertical_centered(&mut self, f: impl FnOnce(&mut Self)) {
        self.group(column().w_full().items_center().gap_2().text_center(), f)
    }
    pub fn scroll(&mut self, name: &str, h: f32, f: impl FnOnce(&mut Self)) {
        let nodes = std::mem::take(&mut self.nodes);
        self.push_id(name, f);
        let children = std::mem::replace(&mut self.nodes, nodes);
        if !children.is_empty() {
            let id = self.id();
            self.push(
                column()
                    .id(SharedString::from(id))
                    .max_h(px(h))
                    .overflow_y_scroll()
                    .gap_1()
                    .children(children),
            )
        }
    }
    pub fn separator(&mut self) {
        self.push(div().h(px(1.)).w_full().bg(rgb(0x2d4064)))
    }
    pub fn add_space(&mut self, h: f32) {
        self.push(div().h(px(h)))
    }
    pub fn heading(&mut self, label: impl ToString) {
        self.push(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(15.))
                .child(label.to_string()),
        )
    }
    pub fn label(&mut self, label: impl ToString) {
        self.push(div().text_color(rgb(0xc4cfe2)).child(label.to_string()))
    }
    pub fn strong(&mut self, label: impl ToString) {
        self.heading(label)
    }
    pub fn weak(&mut self, label: impl ToString) {
        self.push(
            div()
                .text_color(rgb(0x96a7c3))
                .text_size(px(12.))
                .child(label.to_string()),
        )
    }
    pub fn button(&mut self, label: impl ToString) -> Response {
        self.add(Button::new(label))
    }
    fn choice(&mut self, label: String, selected: bool, primary: bool) -> bool {
        self.icon_choice(label, selected, primary, None)
    }
    fn icon_choice(
        &mut self,
        label: String,
        selected: bool,
        primary: bool,
        icon: Option<&'static str>,
    ) -> bool {
        let key = self.id();
        let hit = self.hit(&key);
        let enabled = self.enabled;
        let icon_only = label.is_empty() && icon.is_some();
        let mut d = button(key.clone(), label, primary, selected);
        if let Some(name) = icon {
            if icon_only {
                d = d.w(px(30.)).px_0();
            }
            d = d.child(super::design::symbol(
                name,
                15.,
                if name == "key-on" { 0xffcb62 } else { 0xbfd9ff },
            ));
        }
        if enabled {
            d = d.on_click(self.cx.listener(move |s, _, _, cx| s.control(&key, cx)))
        } else {
            d = d.opacity(0.42)
        }
        if let Some(w) = self.width_hint {
            d = d.w(px(w.min(self.width)))
        }
        self.push(d);
        hit
    }
    pub fn selectable_value<T: PartialEq>(
        &mut self,
        target: &mut T,
        val: T,
        label: impl ToString,
    ) -> Response {
        let hit = self.choice(label.to_string(), *target == val, false);
        let changed = hit && *target != val;
        if hit {
            *target = val;
            self.state.menu = None;
        }
        Response(changed)
    }
    pub fn reset_value(&mut self) -> Response {
        Response(self.icon_choice(String::new(), false, false, Some("reset")))
    }
    pub fn keyframe(&mut self, active: bool) -> Response {
        Response(self.icon_choice(
            String::new(),
            active,
            false,
            Some(if active { "key-on" } else { "key-off" }),
        ))
    }
    pub fn checkbox(&mut self, t: &mut bool, label: impl ToString) -> Response {
        let hit = self.icon_choice(
            label.to_string(),
            *t,
            false,
            Some(if *t { "checked" } else { "unchecked" }),
        );
        if hit {
            *t = !*t
        }
        Response(hit)
    }
    pub fn collapsing(&mut self, label: impl ToString, f: impl FnOnce(&mut Self)) {
        CollapsingHeader::new(label).show(self, f)
    }
    pub fn text_edit_singleline(&mut self, t: &mut String) -> Response {
        self.add(TextEdit::singleline(t))
    }
    pub fn color_edit_button_srgb(&mut self, t: &mut [u8; 3]) -> Response {
        self.color(t)
    }
    pub fn color_edit_button_srgba_unmultiplied(&mut self, t: &mut [u8; 4]) -> Response {
        self.color(t)
    }
    fn color(&mut self, t: &mut [u8]) -> Response {
        let mut changed = false;
        self.horizontal(|ui| {
            ui.push(
                div()
                    .size(px(23.))
                    .rounded_md()
                    .bg(rgb(u32::from_be_bytes([0, t[0], t[1], t[2]]))),
            );
            for channel in t {
                changed |= ui
                    .add_sized([44., 26.], DragValue::new(channel).range(0..=255))
                    .changed();
            }
        });
        Response(changed)
    }
    pub fn picture(&mut self, t: Texture, h: f32) {
        self.push(
            img(t.image())
                .object_fit(ObjectFit::Contain)
                .w_full()
                .h(px(h)),
        )
    }
    pub fn source(
        &mut self,
        id: &str,
        title: String,
        caption: String,
        generator: Option<&crate::generator::Generator>,
        audio: bool,
        tex: Option<&Texture>,
        queued: Option<std::rc::Rc<std::cell::Cell<bool>>>,
    ) -> (bool, bool, bool) {
        let key = format!("{}/asset/{id}", self.path);
        let inspect = format!("{key}/monitor");
        let open = self.hit(&inspect);
        let right = format!("{key}/relink");
        let hit = self.hit(&key);
        let relink = self.hit(&right);
        let mut tile = div()
            .flex_none()
            .w(px(72.))
            .h(px(48.))
            .rounded_md()
            .overflow_hidden()
            .bg(rgb(0x080c15));
        if let Some(g) = generator {
            let color = |[r, g, b, _]: [u8; 4]| u32::from_be_bytes([0, r, g, b]);
            tile = tile
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(rgba(0x9ec7ff44));
            if let Some(title) = &g.title {
                tile = tile
                    .bg(super::design::wash(0x3a3978, 0x201c44))
                    .text_color(rgb(color(title.fill)))
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Tt");
            } else {
                let b = if g.fill == crate::generator::FillKind::Solid {
                    g.color_a
                } else {
                    g.color_b
                };
                let scale = (62. / g.width as f32).min(38. / g.height as f32);
                tile = tile.child(
                    div()
                        .w(px((g.width as f32 * scale).max(2.)))
                        .h(px((g.height as f32 * scale).max(2.)))
                        .bg(super::design::wash(color(g.color_a), color(b)))
                        .rounded_sm(),
                );
            }
        } else if audio {
            tile = tile
                .flex()
                .justify_center()
                .items_center()
                .bg(super::design::wash(0x175058, 0x122933))
                .child(super::design::symbol("audio", 24., 0x4aebd3));
        } else if let Some(t) = tex {
            tile = tile.child(img(t.image()).size_full().object_fit(ObjectFit::Contain));
        } else if let Some(queued) = queued {
            // Layout determines visibility, so defer the single decode until after layout.
            let workspace = self.cx.weak_entity();
            let id = id.to_owned();
            tile = tile.child(
                canvas(
                    move |bounds, window, cx| {
                        if super::bin::queue_visible(bounds, window.content_mask().bounds, &queued)
                        {
                            cx.defer(move |cx| {
                                let _ = workspace
                                    .update(cx, |s, _| s.editor.request_thumbnail(&s.wake, id));
                            });
                        }
                    },
                    |_, _, _, _| {},
                )
                .size_full(),
            );
        }
        let mut d = row()
            .id(SharedString::from(key.clone()))
            .w_full()
            .h(px(62.))
            .gap_2()
            .px_1()
            .rounded_lg()
            .cursor_pointer()
            .hover(|d| d.bg(rgb(0x213252)))
            .child(tile)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(0x9baec9))
                            .child(caption),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{key}/plus")))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(25.))
                    .h(px(30.))
                    .rounded_md()
                    .text_color(rgb(0x98caff))
                    .hover(|d| d.bg(rgb(0x3755a1)))
                    .text_size(px(18.))
                    .child("+")
                    .on_click(self.cx.listener({
                        let add = key.clone();
                        move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.control(&add, cx)
                        }
                    })),
            );
        if self.enabled {
            let target = if generator.is_none() { inspect } else { key };
            d = d
                .on_click(self.cx.listener(move |s, _, _, cx| s.control(&target, cx)))
                .on_mouse_down(
                    MouseButton::Right,
                    self.cx.listener(move |s, _, _, cx| s.control(&right, cx)),
                );
        }
        self.push(d);
        (hit, relink, open)
    }
    pub fn graph(
        &mut self,
        values: &[f64],
        lo: f64,
        hi: f64,
        cursor: Option<f32>,
        base: Option<Vec<f64>>,
    ) {
        let values = values.to_vec();
        self.push(
            div()
                .w_full()
                .h(px(98.))
                .bg(rgb(0x090f1b))
                .rounded_md()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, w, _| {
                            let mut line = |v: &[f64], color: u32| {
                                let mut p = PathBuilder::stroke(px(1.6));
                                for (i, n) in v.iter().enumerate() {
                                    let pos = b.origin
                                        + point(
                                            b.size.width * (i as f32 / (v.len() - 1).max(1) as f32),
                                            b.size.height * ((hi - n) / (hi - lo).max(1e-9)) as f32,
                                        );
                                    if i == 0 {
                                        p.move_to(pos)
                                    } else {
                                        p.line_to(pos)
                                    }
                                }
                                if let Ok(p) = p.build() {
                                    w.paint_path(p, rgb(color));
                                }
                            };
                            if let Some(v) = base {
                                line(&v, 0xe2ad65)
                            }
                            line(&values, 0x5abaff);
                            if let Some(f) = cursor {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        b.origin + point(b.size.width * f, px(0.)),
                                        size(px(1.), b.size.height),
                                    ),
                                    rgb(0xff906f),
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
        );
    }
    pub fn strip(&mut self, a: f32, b: f32, on: bool, weight: f32) {
        self.push(
            div()
                .w_full()
                .h(px(8.))
                .rounded_md()
                .bg(rgb(0x080d18))
                .child(
                    div()
                        .ml(relative(a))
                        .w(relative((b - a).max(0.)))
                        .h_full()
                        .bg(rgb(if on { 0x448aff } else { 0x475362 }))
                        .opacity(weight.clamp(0.25, 1.)),
                ),
        );
    }
}
pub struct Button(String, bool);
impl Button {
    pub fn new(t: impl ToString) -> Self {
        Self(t.to_string(), false)
    }
    pub fn primary(mut self) -> Self {
        self.1 = true;
        self
    }
}
impl Control for Button {
    fn draw(self, ui: &mut Form) -> Response {
        Response(ui.choice(self.0, false, self.1))
    }
}
pub struct Label(String);
impl Label {
    pub fn new(t: impl ToString) -> Self {
        Self(t.to_string())
    }
}
impl Control for Label {
    fn draw(self, ui: &mut Form) -> Response {
        let mut d = div().truncate().text_color(rgb(0xcbd7ea)).child(self.0);
        if let Some(w) = ui.width_hint {
            d = d.w(px(w))
        }
        ui.push(d);
        Response(false)
    }
}
pub struct CollapsingHeader(String, bool);
impl CollapsingHeader {
    pub fn new(t: impl ToString) -> Self {
        Self(t.to_string(), false)
    }
    pub fn default_open(mut self, b: bool) -> Self {
        self.1 = b;
        self
    }
    pub fn show<'a, 'b>(self, ui: &mut Form<'a, 'b>, f: impl FnOnce(&mut Form<'a, 'b>)) {
        let key = format!("{}/section/{}", ui.path, self.0);
        if ui.hit(&key) && !ui.state.expanded.remove(&key) {
            ui.state.expanded.insert(key.clone());
        }
        let open = ui.state.expanded.contains(&key) ^ self.1;
        let mut d = row()
            .id(SharedString::from(key.clone()))
            .h(px(30.))
            .rounded_md()
            .px_2()
            .gap_2()
            .w_full()
            .bg(rgb(0x1c3054))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(0x273958)))
            .font_weight(FontWeight::SEMIBOLD)
            .child(super::design::symbol(
                if open { "expand" } else { "next" },
                13.,
                0x7aceff,
            ))
            .child(self.0);
        let route = key.clone();
        if ui.enabled {
            d = d.on_click(ui.cx.listener(move |s, _, _, cx| s.control(&route, cx)))
        }
        ui.push(d);
        if open {
            ui.push_id(key, f)
        }
    }
}
pub struct ComboBox(String, String);
impl ComboBox {
    pub fn from_id_salt(id: impl std::fmt::Debug) -> Self {
        Self(format!("{id:?}"), String::new())
    }
    pub fn selected_text(mut self, t: impl ToString) -> Self {
        self.1 = t.to_string();
        self
    }
    pub fn show_ui(self, ui: &mut Form, f: impl FnOnce(&mut Form)) {
        let id = format!("{}/menu/{}", ui.path, self.0);
        if ui.icon_choice(self.1, false, false, Some("expand")) {
            ui.state.menu = if ui.state.menu.as_ref() == Some(&id) {
                None
            } else {
                Some(id.clone())
            };
        }
        if ui.state.menu.as_ref() == Some(&id) {
            ui.scroll(&id, 215., f);
        }
    }
}
pub struct TextEdit<'a> {
    value: &'a mut String,
    hint: String,
    limit: usize,
    rows: usize,
}
impl<'a> TextEdit<'a> {
    pub fn singleline(value: &'a mut String) -> Self {
        Self {
            value,
            hint: String::new(),
            limit: usize::MAX,
            rows: 1,
        }
    }
    pub fn multiline(value: &'a mut String) -> Self {
        Self {
            rows: 3,
            ..Self::singleline(value)
        }
    }
    pub fn char_limit(mut self, n: usize) -> Self {
        self.limit = n;
        self
    }
    pub fn desired_rows(mut self, n: usize) -> Self {
        self.rows = n;
        self
    }
    pub fn hint_text(mut self, s: impl ToString) -> Self {
        self.hint = s.to_string();
        self
    }
}
impl Control for TextEdit<'_> {
    fn draw(self, u: &mut Form) -> Response {
        let key = u.id();
        let mut changed = false;
        if u.enabled && u.state.input.as_ref().is_some_and(|i| i.0 == key) {
            let (_, val) = u.state.input.take().unwrap();
            *self.value = val.chars().take(self.limit).collect();
            changed = true;
        }
        let focus = u.state.focus.as_ref().filter(|i| i.id == key);
        let text = self.value.to_owned();
        let mut d = div()
            .id(SharedString::from(key.clone()))
            .w_full()
            .min_h(px(self.rows as f32 * 21. + 8.))
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_text()
            .bg(rgb(0x0a132c))
            .border_1()
            .border_color(rgb(if focus.is_some() { 0x498fff } else { 0x304672 }))
            .child(if let Some(f) = focus {
                f.label()
            } else if text.is_empty() {
                StyledText::new(self.hint)
            } else {
                StyledText::new(text.clone())
            });
        if u.enabled {
            d = d.on_click(u.cx.listener(move |s, _, _, cx| {
                s.controls.focus = Some(super::field::Field::new(
                    key.clone(),
                    text.clone(),
                    false,
                    self.rows > 1,
                    self.limit,
                ));
                cx.notify()
            }))
        }
        u.push(d);
        Response(changed)
    }
}
pub trait Numeric: Copy + std::fmt::Display + PartialEq {
    fn number(self) -> f64;
    fn set(n: f64) -> Self;
    const INTEGER: bool;
}
macro_rules! numeric{($($ty:ty),*)=>{$(impl Numeric for $ty{fn number(self)->f64{self as f64}fn set(n:f64)->Self{n.round() as Self}const INTEGER:bool=true;})*};}
numeric!(u8, u16, u32, u64, usize, i8, i16, i32, i64);
impl Numeric for f32 {
    fn number(self) -> f64 {
        self as f64
    }
    fn set(n: f64) -> Self {
        n as Self
    }
    const INTEGER: bool = false;
}
impl Numeric for f64 {
    fn number(self) -> f64 {
        self
    }
    fn set(n: f64) -> Self {
        n
    }
    const INTEGER: bool = false;
}
pub struct DragValue<'a, T> {
    value: &'a mut T,
    limits: (f64, f64),
    step: f64,
    pre: String,
    post: String,
    digits: usize,
}
impl<'a, T: Numeric> DragValue<'a, T> {
    pub fn new(value: &'a mut T) -> Self {
        Self {
            value,
            limits: (-f64::MAX, f64::MAX),
            step: if T::INTEGER { 1. } else { 0.01 },
            pre: String::new(),
            post: String::new(),
            digits: 4,
        }
    }
    pub fn range(mut self, limits: RangeInclusive<T>) -> Self {
        self.limits = (limits.start().number(), limits.end().number());
        self
    }
    pub fn speed(mut self, t: impl Into<f64>) -> Self {
        self.step = t.into();
        self
    }
    pub fn prefix(mut self, t: impl ToString) -> Self {
        self.pre = t.to_string();
        self
    }
    pub fn suffix(mut self, t: impl ToString) -> Self {
        self.post = t.to_string();
        self
    }
    pub fn text(self, t: impl ToString) -> Self {
        self.prefix(format!("{}   ", t.to_string()))
    }
    pub fn max_decimals(mut self, n: usize) -> Self {
        self.digits = n;
        self
    }
}
pub struct Slider;
impl Slider {
    pub fn new<T: Numeric>(value: &mut T, r: RangeInclusive<T>) -> DragValue<'_, T> {
        let delta = (r.end().number() - r.start().number()) / 200.;
        DragValue::new(value)
            .range(r)
            .speed(if T::INTEGER { delta.max(1.) } else { delta })
    }
}
impl<T: Numeric> Control for DragValue<'_, T> {
    fn draw(self, ui: &mut Form) -> Response {
        let key = ui.id();
        let old = *self.value;
        if ui.enabled && ui.state.input.as_ref().is_some_and(|e| e.0 == key) {
            let (_, src) = ui.state.input.take().unwrap();
            if let Ok(v) = src.parse::<f64>() {
                if v.is_finite() && self.limits.0 <= self.limits.1 {
                    *self.value = T::set(v.clamp(self.limits.0, self.limits.1));
                }
            }
        }
        let v = self.value.number();
        let text = if T::INTEGER {
            self.value.to_string()
        } else {
            format!("{:.*}", self.digits, v)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        };
        let label = if let Some(f) = ui.state.focus.as_ref().filter(|e| e.id == key) {
            f.label()
        } else {
            StyledText::new(format!("{}{}{}", self.pre, text, self.post))
        };
        let mut d = row()
            .id(SharedString::from(key.clone()))
            .h(px(27.))
            .min_w(px(41.))
            .px_2()
            .justify_center()
            .rounded_md()
            .bg(rgb(0x23385e))
            .hover(|s| s.bg(rgb(0x2d476a)))
            .child(label);
        if let Some(w) = ui.width_hint {
            d = d.w(px(w))
        }
        if ui.enabled {
            d = d.cursor_col_resize().on_mouse_down(
                MouseButton::Left,
                ui.cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    s.scrub_revision = Some(s.editor.revision);
                    s.controls.scrub = Some((key.clone(), e.position.x.into(), v, self.step));
                    s.controls.focus = None;
                    cx.notify();
                }),
            );
        } else {
            d = d.opacity(0.45)
        }
        ui.push(d);
        Response(old != *self.value)
    }
}
