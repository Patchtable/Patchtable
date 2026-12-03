//! Look of the UI: colours, font, style (light/dark, tablet), widget helpers and icons.
//!
//! Goal: like the website – rounded, soft shadows and glow, colour accent from the chosen puck, clear groups.
//! All panels and dialogs get the style through `begin_frame` (egui `Style`); the helper functions here draw the
//! elements that egui does not have itself: pill buttons, icon buttons, cards, rotary knobs, sliders, switches, chips,
//! tab bar and level meter. Animations run through `animate_*_with_time` (redraw only while something is running).
use egui::epaint::{Mesh, PathShape, PathStroke, Shadow};
use egui::{
    pos2, vec2, Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, InnerResponse, Margin, Painter,
    Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Style, TextStyle, Ui, Vec2, Visuals, WidgetInfo, WidgetType,
};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

// ---------------------------------------------------------------------------------------------------------------- Farben

/// colour table (values as in `style.css` of the HTML version; the light version has been contrast-checked, see tests)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pal {
    pub dark: bool,
    /// table background and window background
    pub bg: Color32,
    /// Cards, bars, windows
    pub panel: Color32,
    /// slightly raised (buttons, fields)
    pub raise: Color32,
    pub raise_hover: Color32,
    /// recessed surfaces (input fields, rails)
    pub well: Color32,
    pub line: Color32,
    pub line_strong: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub danger: Color32,
    pub ok: Color32,
    pub warn: Color32,
}

pub const ACCENT_DEFAULT: Color32 = Color32::from_rgb(0x4d, 0x7c, 0xff);

pub fn pal_of(light: bool) -> Pal {
    if light {
        Pal {
            dark: false,
            bg: Color32::from_rgb(0xee, 0xf1, 0xf8),
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            raise: Color32::from_rgb(0xe9, 0xed, 0xf7),
            raise_hover: Color32::from_rgb(0xdc, 0xe3, 0xf3),
            well: Color32::from_rgb(0xe2, 0xe7, 0xf3),
            line: Color32::from_rgba_unmultiplied(40, 55, 100, 48),
            line_strong: Color32::from_rgba_unmultiplied(40, 55, 100, 110),
            text: Color32::from_rgb(0x15, 0x1a, 0x2b),
            muted: Color32::from_rgb(0x52, 0x5d, 0x7e),
            accent: Color32::from_rgb(0x2f, 0x5f, 0xe0),
            danger: Color32::from_rgb(0xc8, 0x2a, 0x4a),
            ok: Color32::from_rgb(0x12, 0x7a, 0x4a),
            warn: Color32::from_rgb(0x9a, 0x62, 0x00),
        }
    } else {
        Pal {
            dark: true,
            bg: Color32::from_rgb(0x07, 0x08, 0x0d),
            panel: Color32::from_rgb(0x12, 0x15, 0x1f),
            raise: Color32::from_rgb(0x1e, 0x23, 0x34),
            raise_hover: Color32::from_rgb(0x2e, 0x36, 0x50),
            well: Color32::from_rgb(0x0a, 0x0c, 0x13),
            line: Color32::from_rgba_unmultiplied(160, 175, 210, 51),
            line_strong: Color32::from_rgba_unmultiplied(160, 175, 210, 115),
            text: Color32::from_rgb(0xe8, 0xec, 0xf8),
            muted: Color32::from_rgb(0x9a, 0xa4, 0xc0),
            accent: ACCENT_DEFAULT,
            danger: Color32::from_rgb(0xff, 0x4d, 0x6d),
            ok: Color32::from_rgb(0x5b, 0xe3, 0xa0),
            warn: Color32::from_rgb(0xff, 0xc9, 0x4d),
        }
    }
}

/// mix of two (opaque) colours, `t` = share of `b`
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
/// colour with opacity `a` (0..1), independent of premultiplication
pub fn alpha(c: Color32, a: f32) -> Color32 { Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8) }

fn lin(v: u8) -> f32 { let s = v as f32 / 255.0; if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) } }
/// relative luminance according to WCAG
pub fn luminance(c: Color32) -> f32 { 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b()) }
/// contrast ratio according to WCAG (1..21)
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}
/// white or almost black – whichever is more legible on `bg`
pub fn readable_on(bg: Color32) -> Color32 {
    let white = Color32::from_rgb(0xff, 0xff, 0xff);
    let ink = Color32::from_rgb(0x0b, 0x0e, 0x16);
    if contrast(bg, white) >= contrast(bg, ink) { white } else { ink }
}
/// fill for "selected" (pill, tab): a mix of card colour and accent, chosen so that white or dark text
/// has at least contrast 4.5 (WCAG AA) – for mid colours (green, yellow) the mix is adjusted
pub fn sel_fill(panel: Color32, accent: Color32, dark: bool) -> Color32 {
    let base = if dark { 0.55 } else { 0.85 };
    let ok = |f: Color32| contrast(f, readable_on(f)) >= 4.5;
    let f0 = mix(panel, accent, base);
    if ok(f0) { return f0; }
    for k in 1..=16 { let f = mix(panel, accent, (base - 0.03 * k as f32).max(0.0)); if ok(f) { return f; } }
    for k in 1..=16 { let f = mix(panel, accent, (base + 0.03 * k as f32).min(1.0)); if ok(f) { return f; } }
    f0
}
/// make the puck colour legible as text/line on the background (darken it on a light background)
pub fn on_surface(c: Color32, light: bool) -> Color32 { if light { mix(c, Color32::BLACK, 0.45) } else { c } }

// ---------------------------------------------------------------------------------------------------------------- State

/// current style inputs (stored in the `Context`)
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cfg {
    light: bool,
    touch: bool,
    accent: [u8; 3],
    scale: u32,
}

/// Reduced motion (setting "reduced motion"): animations jump immediately
pub fn set_reduced_motion(ctx: &Context, v: bool) { ctx.data_mut(|d| d.insert_temp(Id::new("pt_reduced"), v)); }
pub fn reduced_motion(ctx: &Context) -> bool { ctx.data(|d| d.get_temp::<bool>(Id::new("pt_reduced"))).unwrap_or(false) }
fn abt(ctx: &Context, id: Id, on: bool, t: f32) -> f32 { ctx.animate_bool_with_time(id, on, if reduced_motion(ctx) { 0.0 } else { t }) }
fn avt(ctx: &Context, id: Id, v: f32, t: f32) -> f32 { ctx.animate_value_with_time(id, v, if reduced_motion(ctx) { 0.0 } else { t }) }

fn cfg_id() -> Id { Id::new("pt_theme_cfg") }
fn applied_id() -> Id { Id::new("pt_theme_applied") }
fn accent_id() -> Id { Id::new("pt_theme_accent") }

/// font: Inter (text), DejaVu Sans as a fallback for arrows/symbols that Inter lacks.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.otf"))));
    fonts.font_data.insert("inter-semi".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.otf"))));
    fonts.font_data.insert("dejavu".into(), Arc::new(FontData::from_static(include_bytes!("../assets/fonts/DejaVuSans.ttf"))));
    {
        let prop = fonts.families.entry(FontFamily::Proportional).or_default();
        prop.insert(0, "inter".into());
        prop.push("dejavu".into());
    }
    fonts.families.entry(FontFamily::Monospace).or_default().push("dejavu".into());
    fonts.families.insert(FontFamily::Name("semibold".into()), vec!["inter-semi".into(), "dejavu".into()]);
    ctx.set_fonts(fonts);
}

pub fn semibold() -> FontFamily { FontFamily::Name("semibold".into()) }
pub fn font(size: f32) -> FontId { FontId::new(size, FontFamily::Proportional) }
pub fn font_bold(size: f32) -> FontId { FontId::new(size, semibold()) }

/// set tablet/touch mode (large targets ≥ 44) and colour accent of the chosen puck; rebuilds the style only on change.
/// `accent`: colour of the chosen puck (None = default blue). The accent is softly crossfaded.
pub fn begin_frame(ctx: &Context, light: bool, touch: bool, accent: Option<Color32>) {
    let target = accent.unwrap_or(pal_of(light).accent);
    let r = avt(ctx, accent_id().with("r"), target.r() as f32, 0.28);
    let g = avt(ctx, accent_id().with("g"), target.g() as f32, 0.28);
    let b = avt(ctx, accent_id().with("b"), target.b() as f32, 0.28);
    let cfg = Cfg { light, touch, accent: [r.round() as u8, g.round() as u8, b.round() as u8], scale: (ctx.zoom_factor() * 100.0) as u32 };
    let last: Option<Cfg> = ctx.data(|d| d.get_temp(applied_id()));
    ctx.data_mut(|d| d.insert_temp(cfg_id(), cfg));
    if last != Some(cfg) {
        let st = Arc::new(style_for(&cfg));
        ctx.set_style_of(egui::Theme::Dark, st.clone());
        ctx.set_style_of(egui::Theme::Light, st);
        ctx.data_mut(|d| d.insert_temp(applied_id(), cfg));
    }
}

/// rebuild the style at the next `begin_frame` (after switching light/dark or zoom)
pub fn invalidate(ctx: &Context) { ctx.data_mut(|d| d.remove::<Cfg>(applied_id())); }

pub fn is_light(ctx: &Context) -> bool { ctx.data(|d| d.get_temp::<Cfg>(cfg_id())).map(|c| c.light).unwrap_or(false) }
pub fn is_touch(ctx: &Context) -> bool { ctx.data(|d| d.get_temp::<Cfg>(cfg_id())).map(|c| c.touch).unwrap_or(false) }
/// palette of the running UI (with the current accent)
pub fn pal(ctx: &Context) -> Pal {
    let cfg: Option<Cfg> = ctx.data(|d| d.get_temp(cfg_id()));
    let mut p = pal_of(cfg.map(|c| c.light).unwrap_or(false));
    if let Some(c) = cfg { p.accent = Color32::from_rgb(c.accent[0], c.accent[1], c.accent[2]); }
    p
}
/// aktueller Akzent
pub fn accent(ctx: &Context) -> Color32 { pal(ctx).accent }
/// minimum size of a control (height): ≥ 44 with a finger, otherwise compact
pub fn target_h(ctx: &Context) -> f32 { if is_touch(ctx) { 44.0 } else { 30.0 } }

fn wv(bg: Color32, weak: Color32, stroke: Stroke, fg: Stroke, r: u8, exp: f32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals { bg_fill: bg, weak_bg_fill: weak, bg_stroke: stroke, corner_radius: CornerRadius::same(r), fg_stroke: fg, expansion: exp }
}

fn style_for(cfg: &Cfg) -> Style {
    let mut p = pal_of(cfg.light);
    let accent = Color32::from_rgb(cfg.accent[0], cfg.accent[1], cfg.accent[2]);
    p.accent = accent;
    let touch = cfg.touch;
    let mut st = Style::default();
    // Schrift
    st.text_styles.insert(TextStyle::Body, font(if touch { 15.5 } else { 14.0 }));
    st.text_styles.insert(TextStyle::Button, font(if touch { 15.5 } else { 14.0 }));
    st.text_styles.insert(TextStyle::Small, font(if touch { 12.5 } else { 11.5 }));
    st.text_styles.insert(TextStyle::Heading, font_bold(if touch { 21.0 } else { 19.0 }));
    st.text_styles.insert(TextStyle::Monospace, FontId::new(if touch { 14.5 } else { 13.0 }, FontFamily::Monospace));
    // spacing
    let sp = &mut st.spacing;
    sp.item_spacing = if touch { vec2(10.0, 10.0) } else { vec2(8.0, 7.0) };
    sp.button_padding = if touch { vec2(16.0, 10.0) } else { vec2(12.0, 5.0) };
    sp.interact_size = if touch { vec2(44.0, 44.0) } else { vec2(34.0, 28.0) };
    sp.window_margin = Margin::same(18);
    sp.menu_margin = Margin::same(8);
    sp.indent = 16.0;
    sp.slider_width = 150.0;
    sp.slider_rail_height = if touch { 8.0 } else { 6.0 };
    sp.combo_width = 90.0;
    sp.icon_width = if touch { 24.0 } else { 18.0 };
    sp.icon_width_inner = if touch { 12.0 } else { 9.0 };
    sp.scroll = egui::style::ScrollStyle::floating();
    sp.scroll.bar_width = if touch { 12.0 } else { 9.0 };
    sp.tooltip_width = 320.0;
    st.animation_time = 0.14;
    st.interaction.tooltip_delay = 0.35;
    st.interaction.resize_grab_radius_side = if touch { 14.0 } else { 6.0 };

    // Farben
    let mut v = if p.dark { Visuals::dark() } else { Visuals::light() };
    v.override_text_color = None;
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.well;
    v.faint_bg_color = alpha(p.line, 0.35);
    v.code_bg_color = p.well;
    v.window_corner_radius = CornerRadius::same(20);
    v.menu_corner_radius = CornerRadius::same(16);
    v.window_stroke = Stroke::new(1.0, p.line_strong);
    v.window_shadow = Shadow { offset: [0, 16], blur: 48, spread: 2, color: Color32::from_black_alpha(if p.dark { 150 } else { 60 }) };
    v.popup_shadow = Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(if p.dark { 130 } else { 50 }) };
    v.resize_corner_size = 10.0;
    v.hyperlink_color = if p.dark { mix(accent, Color32::WHITE, 0.35) } else { mix(accent, Color32::BLACK, 0.1) };
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.danger;
    v.weak_text_alpha = 1.0;
    v.weak_text_color = Some(p.muted);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.collapsing_header_frame = false;
    v.striped = false;
    v.indent_has_left_vline = false;
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);

    let sel_fill = sel_fill(p.panel, accent, p.dark);
    v.selection.bg_fill = sel_fill;
    v.selection.stroke = Stroke::new(1.0, readable_on(sel_fill));

    let r = if touch { 16 } else { 13 };
    let w = &mut v.widgets;
    w.noninteractive = wv(p.panel, p.panel, Stroke::new(1.0, p.line), Stroke::new(1.0, p.text), r, 0.0);
    w.inactive = wv(p.raise, p.raise, Stroke::new(1.0, p.line), Stroke::new(1.0, p.text), r, 0.0);
    w.hovered = wv(p.raise_hover, p.raise_hover, Stroke::new(1.5, alpha(accent, 0.75)), Stroke::new(1.5, p.text), r, 1.0);
    w.active = wv(mix(p.raise_hover, accent, 0.3), mix(p.raise_hover, accent, 0.3), Stroke::new(1.5, accent), Stroke::new(2.0, p.text), r, 0.0);
    w.open = wv(p.raise_hover, p.raise_hover, Stroke::new(1.0, p.line_strong), Stroke::new(1.0, p.text), r, 0.0);
    st.visuals = v;
    st
}

// ---------------------------------------------------------------------------------------------------------------- gradients and glow

/// soft glow (centre `col`, fading outwards); `plateau` = share of `r_out` up to which the colour stays full
pub fn glow(p: &Painter, c: Pos2, r_out: f32, plateau: f32, col: Color32) {
    if col.a() == 0 || r_out < 1.0 { return; }
    const N: usize = 36;
    let rings = [(r_out * plateau, 1.0f32), (r_out * (plateau + (1.0 - plateau) * 0.45), 0.34), (r_out, 0.0)];
    let mut m = Mesh::default();
    m.colored_vertex(c, col);
    for (r, k) in rings {
        let cc = col.gamma_multiply(k);
        for i in 0..N { let a = i as f32 / N as f32 * TAU; m.colored_vertex(pos2(c.x + a.cos() * r, c.y + a.sin() * r), cc); }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i as u32, 1 + j as u32);
        for k in 0..2u32 {
            let a0 = 1 + k * N as u32;
            let a1 = a0 + N as u32;
            m.add_triangle(a0 + i as u32, a1 + i as u32, a1 + j as u32);
            m.add_triangle(a0 + i as u32, a1 + j as u32, a0 + j as u32);
        }
    }
    p.add(Shape::mesh(m));
}

/// disc with a gradient: centre `inner` (shifted by `hl`, for the highlight), edge `outer`
pub fn disc(p: &Painter, c: Pos2, r: f32, inner: Color32, outer: Color32, hl: Vec2) {
    const N: usize = 40;
    let mut m = Mesh::default();
    m.colored_vertex(c + hl, inner);
    for i in 0..N { let a = i as f32 / N as f32 * TAU; m.colored_vertex(pos2(c.x + a.cos() * r, c.y + a.sin() * r), outer); }
    for i in 0..N { m.add_triangle(0, 1 + i as u32, 1 + ((i + 1) % N) as u32); }
    p.add(Shape::mesh(m));
}

/// vertical gradient in a rectangle (rounding via the outer shape is not possible – for stripes and headers)
pub fn v_gradient(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bottom);
    m.colored_vertex(rect.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// waagrechter Verlauf (Randverlauf an Bildlaufbereichen): links `a`, rechts `b`
pub fn h_gradient(p: &Painter, rect: Rect, a: Color32, b: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(rect.left_top(), a);
    m.colored_vertex(rect.right_top(), b);
    m.colored_vertex(rect.right_bottom(), b);
    m.colored_vertex(rect.left_bottom(), a);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// arc as a rounded line (angles in radians, 0 = top, clockwise)
pub fn arc_line(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, width: f32, col: Color32) {
    if (a1 - a0).abs() < 1e-3 { return; }
    let n = (((a1 - a0).abs() * 14.0).ceil() as usize).max(3);
    let pts: Vec<Pos2> = (0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; pos2(c.x + a.sin() * r, c.y - a.cos() * r) }).collect();
    let (first, last) = (pts[0], pts[n]);
    p.add(Shape::line(pts, Stroke::new(width, col)));
    p.circle_filled(first, width / 2.0, col);
    p.circle_filled(last, width / 2.0, col);
}

/// line with round ends
pub fn round_line(p: &Painter, a: Pos2, b: Pos2, width: f32, col: Color32) {
    p.line_segment([a, b], Stroke::new(width, col));
    p.circle_filled(a, width / 2.0, col);
    p.circle_filled(b, width / 2.0, col);
}

/// polyline with round joints and ends
pub fn round_poly(p: &Painter, pts: &[Pos2], width: f32, col: Color32) {
    if pts.len() < 2 { return; }
    p.add(Shape::line(pts.to_vec(), Stroke::new(width, col)));
    for q in pts { p.circle_filled(*q, width / 2.0, col); }
}

/// line with a gradient from `a` to `b` along the path (cable)
pub fn gradient_path(p: &Painter, pts: Vec<Pos2>, width: f32, ca: Color32, cb: Color32) {
    if pts.len() < 2 { return; }
    let (a, b) = (pts[0], *pts.last().unwrap());
    let d = b - a;
    let len2 = d.length_sq().max(1.0);
    let stroke = PathStroke::new_uv(width, move |_r, q| {
        let t = (((q - a).x * d.x + (q - a).y * d.y) / len2).clamp(0.0, 1.0);
        Color32::from_rgba_premultiplied(
            (ca.r() as f32 + (cb.r() as f32 - ca.r() as f32) * t) as u8,
            (ca.g() as f32 + (cb.g() as f32 - ca.g() as f32) * t) as u8,
            (ca.b() as f32 + (cb.b() as f32 - ca.b() as f32) * t) as u8,
            (ca.a() as f32 + (cb.a() as f32 - ca.a() as f32) * t) as u8,
        )
    });
    p.add(Shape::Path(PathShape { points: pts, closed: false, fill: Color32::TRANSPARENT, stroke }));
}

// ---------------------------------------------------------------------------------------------------------------- Symbole

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Play, Pause, Rewind, Rec, Undo, Redo, Cable, Bank, Mixer, Fit, Tap, Menu, ChevL, ChevR, ChevU, ChevD, Close, Search, SidePanel, Plus, Note, Sliders, Eye, Wand, Grid,
    /// side bar: puck, motion, MIDI, learning, history
    Puck, Wave, Midi, People, Book, Clock,
}

/// draws an icon with half size `s` around `c` (vector, independent of the font)
pub fn paint_icon(p: &Painter, icon: Icon, c: Pos2, s: f32, col: Color32) {
    let w = (s * 0.2).clamp(1.4, 3.0);
    let q = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    match icon {
        Icon::Play => {
            let tri = vec![q(-0.45, -0.7), q(0.75, 0.0), q(-0.45, 0.7)];
            p.add(Shape::convex_polygon(tri.clone(), col, Stroke::new(w, col)));
        }
        Icon::Pause => {
            for x in [-0.4f32, 0.4] { p.rect_filled(Rect::from_center_size(q(x, 0.0), vec2(s * 0.42, s * 1.4)), CornerRadius::same((s * 0.14) as u8 + 1), col); }
        }
        Icon::Rewind => {
            p.rect_filled(Rect::from_center_size(q(-0.72, 0.0), vec2(s * 0.24, s * 1.4)), CornerRadius::same(1), col);
            let tri = vec![q(0.8, -0.7), q(-0.55, 0.0), q(0.8, 0.7)];
            p.add(Shape::convex_polygon(tri, col, Stroke::new(w * 0.7, col)));
        }
        Icon::Rec => { p.circle_filled(c, s * 0.62, col); }
        Icon::Undo | Icon::Redo => {
            let f = if icon == Icon::Undo { 1.0 } else { -1.0 };
            let mut pts = vec![];
            for i in 0..=14 { let a = PI * 1.15 * i as f32 / 14.0 - PI * 0.15; pts.push(q(f * (-0.05 + a.cos() * 0.62), 0.12 - a.sin() * 0.62)); }
            round_poly(p, &pts, w, col);
            round_poly(p, &[q(f * -0.67, -0.52), q(f * -0.67, 0.0), q(f * -0.15, 0.0)], w, col);
        }
        Icon::Cable => {
            let pts: Vec<Pos2> = (0..=16).map(|i| { let t = i as f32 / 16.0; q(-0.85 + t * 1.7, (t * TAU).sin() * -0.38) }).collect();
            round_poly(p, &pts, w, col);
            p.circle_filled(q(-0.85, 0.0), s * 0.2, col);
            p.circle_filled(q(0.85, 0.0), s * 0.2, col);
        }
        Icon::Bank => {
            for i in 0..3 { let y = -0.55 + i as f32 * 0.55; p.rect_stroke(Rect::from_center_size(q(0.0, y), vec2(s * 1.5, s * 0.42)), CornerRadius::same((s * 0.2) as u8 + 1), Stroke::new(w * 0.8, col), StrokeKind::Inside); }
        }
        Icon::Mixer | Icon::Sliders => {
            for (x, k) in [(-0.6f32, 0.3f32), (0.0, -0.35), (0.6, 0.15)] {
                round_line(p, q(x, -0.8), q(x, 0.8), w * 0.8, alpha(col, 0.55));
                p.circle_filled(q(x, k), s * 0.26, col);
            }
        }
        Icon::Fit => {
            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                round_poly(p, &[q(sx * 0.85, sy * 0.35), q(sx * 0.85, sy * 0.85), q(sx * 0.35, sy * 0.85)], w, col);
            }
            p.circle_filled(c, s * 0.18, col);
        }
        Icon::Tap => {
            p.circle_stroke(c, s * 0.75, Stroke::new(w, col));
            p.circle_filled(c, s * 0.28, col);
        }
        Icon::Menu => { for y in [-0.55f32, 0.0, 0.55] { round_line(p, q(-0.75, y), q(0.75, y), w, col); } }
        Icon::ChevL => round_poly(p, &[q(0.3, -0.7), q(-0.4, 0.0), q(0.3, 0.7)], w * 1.1, col),
        Icon::ChevR => round_poly(p, &[q(-0.3, -0.7), q(0.4, 0.0), q(-0.3, 0.7)], w * 1.1, col),
        Icon::ChevU => round_poly(p, &[q(-0.7, 0.3), q(0.0, -0.4), q(0.7, 0.3)], w * 1.1, col),
        Icon::ChevD => round_poly(p, &[q(-0.7, -0.3), q(0.0, 0.4), q(0.7, -0.3)], w * 1.1, col),
        Icon::Close => { round_line(p, q(-0.6, -0.6), q(0.6, 0.6), w, col); round_line(p, q(0.6, -0.6), q(-0.6, 0.6), w, col); }
        Icon::Search => { p.circle_stroke(q(-0.15, -0.15), s * 0.55, Stroke::new(w, col)); round_line(p, q(0.25, 0.25), q(0.8, 0.8), w, col); }
        Icon::SidePanel => {
            p.rect_stroke(Rect::from_center_size(c, vec2(s * 1.7, s * 1.4)), CornerRadius::same((s * 0.28) as u8 + 1), Stroke::new(w * 0.9, col), StrokeKind::Inside);
            p.rect_filled(Rect::from_min_max(q(0.2, -0.55), q(0.72, 0.55)), CornerRadius::same(2), col);
        }
        Icon::Plus => { round_line(p, q(-0.7, 0.0), q(0.7, 0.0), w, col); round_line(p, q(0.0, -0.7), q(0.0, 0.7), w, col); }
        Icon::Note => {
            p.circle_filled(q(-0.3, 0.55), s * 0.34, col);
            round_line(p, q(0.0, 0.5), q(0.0, -0.8), w, col);
            round_poly(p, &[q(0.0, -0.8), q(0.55, -0.55), q(0.55, -0.2)], w, col);
        }
        Icon::Eye => {
            let top: Vec<Pos2> = (0..=10).map(|i| { let t = i as f32 / 10.0; q(-0.9 + 1.8 * t, -(t * PI).sin() * 0.55) }).collect();
            let bot: Vec<Pos2> = (0..=10).map(|i| { let t = i as f32 / 10.0; q(-0.9 + 1.8 * t, (t * PI).sin() * 0.55) }).collect();
            round_poly(p, &top, w * 0.9, col);
            round_poly(p, &bot, w * 0.9, col);
            p.circle_filled(c, s * 0.26, col);
        }
        Icon::Wand => {
            round_line(p, q(-0.7, 0.7), q(0.4, -0.4), w * 1.2, col);
            for (x, y, r) in [(0.55f32, -0.65f32, 0.22f32), (0.8, 0.0, 0.14), (0.05, -0.85, 0.14)] { p.circle_filled(q(x, y), s * r, col); }
        }
        Icon::Puck => {
            p.circle_stroke(c, s * 0.8, Stroke::new(w, alpha(col, 0.6)));
            p.circle_filled(c, s * 0.36, col);
            p.circle_filled(q(0.57, -0.57), s * 0.16, col);
        }
        Icon::Wave => {
            let pts: Vec<Pos2> = (0..=20).map(|i| { let t = i as f32 / 20.0; q(-0.9 + t * 1.8, (t * TAU * 1.5).sin() * -0.45) }).collect();
            round_poly(p, &pts, w, col);
        }
        Icon::Midi => {
            p.circle_stroke(c, s * 0.85, Stroke::new(w * 0.9, col));
            for (x, y) in [(-0.5f32, 0.05f32), (-0.27, -0.42), (0.0, -0.55), (0.27, -0.42), (0.5, 0.05)] { p.circle_filled(q(x, y), s * 0.11, col); }
            p.rect_filled(Rect::from_center_size(q(0.0, 0.62), vec2(s * 0.5, s * 0.14)), CornerRadius::same(1), col);
        }
        Icon::People => {
            for (x, r, k) in [(-0.38f32, 0.28f32, 1.0f32), (0.42, 0.22, 0.8)] {
                p.circle_filled(q(x, -0.35), s * r, col);
                let arc: Vec<Pos2> = (0..=8).map(|i| { let a = PI * i as f32 / 8.0; q(x + a.cos() * 0.5 * k, 0.78 - a.sin() * 0.5 * k) }).collect();
                round_poly(p, &arc, w, col);
            }
        }
        Icon::Book => {
            round_poly(p, &[q(0.0, -0.55), q(-0.85, -0.7), q(-0.85, 0.6), q(0.0, 0.75), q(0.85, 0.6), q(0.85, -0.7), q(0.0, -0.55)], w * 0.9, col);
            round_line(p, q(0.0, -0.55), q(0.0, 0.75), w * 0.8, col);
        }
        Icon::Clock => {
            p.circle_stroke(c, s * 0.85, Stroke::new(w, col));
            round_poly(p, &[q(0.0, -0.5), q(0.0, 0.0), q(0.38, 0.28)], w, col);
        }
        Icon::Grid => {
            for i in 0..2 { for j in 0..2 { p.rect_filled(Rect::from_center_size(q(-0.42 + i as f32 * 0.84, -0.42 + j as f32 * 0.84), vec2(s * 0.7, s * 0.7)), CornerRadius::same(2), col); } }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- helpers for controls

pub fn hover_anim(ui: &Ui, id: Id, on: bool) -> f32 { abt(ui.ctx(), id.with("h"), on, 0.14) }
fn press_anim(ui: &Ui, id: Id, on: bool) -> f32 { abt(ui.ctx(), id.with("p"), on, 0.09) }

/// shared drawing of pills: frame, glow on hover/selection, slight spring when pressed
fn paint_pill(ui: &Ui, rect: Rect, id: Id, resp: &Response, selected: bool, accent: Color32, danger: bool, enabled: bool) -> (Rect, Color32) {
    let p = pal(ui.ctx());
    let h = hover_anim(ui, id, resp.hovered() || resp.has_focus());
    let d = press_anim(ui, id, resp.is_pointer_button_down_on());
    let k = 1.0 + 0.025 * h - 0.05 * d;
    let r = rect.scale_from_center(k);
    let rad = CornerRadius::same(255);
    let acc = if danger { p.danger } else { accent };
    let (fill, stroke, fg) = if selected {
        let f = sel_fill(p.panel, acc, p.dark);
        (mix(f, Color32::WHITE, 0.08 * h), Stroke::new(1.5, alpha(acc, 0.95)), readable_on(f))
    } else {
        let f = mix(p.raise, p.raise_hover, h);
        (f, Stroke::new(1.0, mix(p.line, alpha(acc, 0.8), h)), if danger { mix(p.text, p.danger, 0.6) } else { p.text })
    };
    let painter = ui.painter();
    if (selected || h > 0.01) && enabled { glow_rect(painter, r, acc, if selected { 0.16 } else { 0.22 * h }); }
    painter.rect(r, rad, fill, stroke, StrokeKind::Inside);
    if resp.has_focus() { painter.rect_stroke(r.expand(3.0), rad, Stroke::new(2.0, Color32::WHITE), StrokeKind::Outside); }
    (r, if enabled { fg } else { alpha(fg, 0.4) })
}

/// soft glow behind a pill/card
pub fn glow_rect(p: &Painter, r: Rect, col: Color32, strength: f32) {
    if strength <= 0.01 { return; }
    let sh = Shadow { offset: [0, 0], blur: 14, spread: 1, color: alpha(col, strength) };
    p.add(sh.as_shape(r, CornerRadius::same(255)));
}

fn measure(ui: &Ui, text: &str, f: FontId, col: Color32) -> Arc<egui::Galley> { ui.painter().layout_no_wrap(text.to_string(), f, col) }

/// pill button with text. `selected` = switched on (accent colour), `accent` overrides the accent
pub fn pill_button(ui: &mut Ui, text: &str, selected: bool, accent: Option<Color32>) -> Response { pill_inner(ui, None, text, selected, accent, false) }
/// pill button with icon and text
pub fn icon_text_button(ui: &mut Ui, icon: Icon, text: &str, selected: bool, accent: Option<Color32>) -> Response { pill_inner(ui, Some(icon), text, selected, accent, false) }
/// pill button for dangerous actions
pub fn danger_button(ui: &mut Ui, text: &str) -> Response { pill_inner(ui, None, text, false, None, true) }

fn pill_inner(ui: &mut Ui, icon: Option<Icon>, text: &str, selected: bool, accent: Option<Color32>, danger: bool) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let enabled = ui.is_enabled();
    let h = target_h(&ctx);
    let f = font_bold(if is_touch(&ctx) { 15.0 } else { 13.5 });
    let g = measure(ui, text, f.clone(), p.text);
    let isz = if icon.is_some() { h * 0.34 } else { 0.0 };
    let pad = if is_touch(&ctx) { 18.0 } else { 14.0 };
    let w = (g.size().x + 2.0 * pad + if icon.is_some() { isz * 2.0 + 6.0 } else { 0.0 }).max(h);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), if enabled { Sense::click() } else { Sense::hover() });
    let acc = accent.unwrap_or(p.accent);
    let (r, fg) = paint_pill(ui, rect, resp.id, &resp, selected, acc, danger, enabled);
    let mut x = r.min.x + pad;
    if let Some(ic) = icon { paint_icon(ui.painter(), ic, pos2(x + isz, r.center().y), isz, fg); x += isz * 2.0 + 6.0; }
    if icon.is_some() || g.size().x + 2.0 * pad > w - 1.0 { ui.painter().galley(pos2(x, r.center().y - g.size().y / 2.0), measure(ui, text, f, fg), fg); }
    else { ui.painter().galley(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), measure(ui, text, f, fg), fg); }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, selected, text));
    resp
}

/// round icon button (size = minimum target, ≥ 44 with a finger). `tip` is the tooltip and the name for screen readers.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, selected: bool, accent: Option<Color32>) -> Response {
    icon_button_sized(ui, icon, tip, selected, accent, 1.0)
}
pub fn icon_button_sized(ui: &mut Ui, icon: Icon, tip: &str, selected: bool, accent: Option<Color32>, scale: f32) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let enabled = ui.is_enabled();
    let s = target_h(&ctx) * scale;
    let (rect, resp) = ui.allocate_exact_size(vec2(s, s), if enabled { Sense::click() } else { Sense::hover() });
    let acc = accent.unwrap_or(p.accent);
    let (r, fg) = paint_pill(ui, rect, resp.id, &resp, selected, acc, false, enabled);
    paint_icon(ui.painter(), icon, r.center(), r.height() * 0.24, fg);
    let tip_s = tip.to_string();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, enabled, selected, &tip_s));
    resp.on_hover_text(tip)
}

/// small icon in the flow of the row (without a button)
pub fn paint_icon_inline(ui: &mut Ui, icon: Icon, half: f32, col: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(half * 2.0 + 4.0, half * 2.0 + 4.0), Sense::hover());
    paint_icon(ui.painter(), icon, r.center(), half, col);
}

/// large round play button (gradient in the accent colour, pulses in time via `pulse` 0..1)
pub fn play_button(ui: &mut Ui, playing: bool, tip: &str, pulse: f32) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let s = target_h(&ctx) * 1.25;
    let (rect, resp) = ui.allocate_exact_size(vec2(s, s), Sense::click());
    let id = resp.id;
    let h = hover_anim(ui, id, resp.hovered() || resp.has_focus());
    let d = press_anim(ui, id, resp.is_pointer_button_down_on());
    let on = abt(&ctx, id.with("on"), playing, 0.2);
    let k = 1.0 + 0.04 * h - 0.07 * d + 0.03 * pulse * on;
    let r = rect.scale_from_center(k);
    let c = r.center();
    let rad = r.width() / 2.0;
    let base = mix(p.accent, if p.dark { Color32::WHITE } else { Color32::BLACK }, 0.0);
    let top = mix(base, Color32::WHITE, 0.22);
    glow(ui.painter(), c, rad * (1.9 + 0.25 * on + 0.15 * pulse * on), 0.4, alpha(p.accent, 0.20 + 0.14 * h + 0.2 * on));
    disc(ui.painter(), c, rad, top, mix(base, Color32::BLACK, 0.25), vec2(-rad * 0.25, -rad * 0.3));
    ui.painter().circle_stroke(c, rad - 0.5, Stroke::new(1.0, alpha(Color32::WHITE, 0.35)));
    if resp.has_focus() { ui.painter().circle_stroke(c, rad + 3.0, Stroke::new(2.0, Color32::WHITE)); }
    let fg = readable_on(mix(base, Color32::BLACK, 0.1));
    paint_icon(ui.painter(), if playing { Icon::Pause } else { Icon::Play }, c, rad * 0.44, fg);
    let tip_s = tip.to_string();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, playing, &tip_s));
    resp.on_hover_text(tip)
}

/// small label (chip) in one colour; clickable
pub fn chip(ui: &mut Ui, text: &str, color: Color32, selected: bool) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let f = font_bold(11.5);
    let col = on_surface(color, !p.dark);
    let g = measure(ui, text, f.clone(), col);
    let h = if is_touch(&ctx) { 32.0 } else { 22.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 20.0, h), Sense::click());
    let hv = hover_anim(ui, resp.id, resp.hovered());
    let fill = if selected { sel_fill(p.panel, color, p.dark) } else { alpha(color, 0.12 + 0.12 * hv) };
    let fg = if selected { readable_on(sel_fill(p.panel, color, p.dark)) } else { col };
    ui.painter().rect(rect, CornerRadius::same(255), fill, Stroke::new(1.0, alpha(color, if selected { 0.95 } else { 0.5 })), StrokeKind::Inside);
    ui.painter().galley(rect.center() - g.size() / 2.0, measure(ui, text, f, fg), fg);
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, text));
    resp
}

/// Card: rounded, soft shadow, optional coloured stripe on top (the puck's colour)
pub fn card<R>(ui: &mut Ui, accent: Option<Color32>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = pal(ui.ctx());
    let out = Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(14))
        .shadow(Shadow { offset: [0, 6], blur: 22, spread: 0, color: Color32::from_black_alpha(if p.dark { 90 } else { 28 }) })
        .show(ui, add);
    if let Some(c) = accent {
        let r = out.response.rect;
        let bar = Rect::from_min_max(pos2(r.min.x + 22.0, r.min.y), pos2(r.max.x - 22.0, r.min.y + 3.0));
        ui.painter().rect_filled(bar, CornerRadius::same(2), c);
    }
    out
}

/// frame for floating side bars (inspector, bank): like `card`, with an outer margin to the window edge
pub fn side_frame(ctx: &Context, accent: Option<Color32>) -> Frame {
    let p = pal(ctx);
    let _ = accent;
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(12, 10))
        .outer_margin(Margin { left: 6, right: 10, top: 8, bottom: 8 })
        .shadow(Shadow { offset: [0, 8], blur: 26, spread: 0, color: Color32::from_black_alpha(if p.dark { 110 } else { 34 }) })
}

/// frame of the top and bottom bars (flat, soft gradient, divider line)
pub fn bar_frame(ctx: &Context, top: bool) -> Frame {
    let p = pal(ctx);
    let _ = top;
    Frame::new().fill(p.panel).inner_margin(Margin::symmetric(12, 7)).stroke(Stroke::NONE)
}

/// draws the divider line of a bar (at the bottom or top of `r`)
pub fn bar_line(ui: &Ui, r: Rect, bottom: bool) {
    let p = pal(ui.ctx());
    let y = if bottom { r.max.y - 0.5 } else { r.min.y + 0.5 };
    ui.painter().line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(1.0, p.line));
}

/// mark at the left of the menu bar: small puck with glow and name
pub fn brand(ui: &mut Ui) {
    let p = pal(ui.ctx());
    let (r, _) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::hover());
    let c = r.center();
    glow(ui.painter(), c, 14.0, 0.3, alpha(p.accent, 0.4));
    disc(ui.painter(), c, 8.0, mix(p.raise_hover, Color32::WHITE, 0.1), p.well, vec2(-2.0, -2.0));
    ui.painter().circle_stroke(c, 8.0, Stroke::new(2.0, p.accent));
    ui.painter().circle_filled(pos2(c.x + 5.7, c.y - 5.7), 2.0, Color32::from_rgb(0xff, 0xd2, 0x4d));
    ui.label(egui::RichText::new("Patchtable").font(font_bold(14.5)).color(p.text));
    ui.add_space(8.0);
}

/// name of the table as a pill; dot in warning colour for unsaved changes
pub fn doc_chip(ui: &mut Ui, title: &str, dirty: bool) {
    let p = pal(ui.ctx());
    let g = measure(ui, title, font(12.5), p.muted);
    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 34.0, 22.0), Sense::hover());
    ui.painter().rect(r, CornerRadius::same(255), alpha(p.well, 0.9), Stroke::new(1.0, p.line), StrokeKind::Inside);
    ui.painter().circle_filled(pos2(r.min.x + 12.0, r.center().y), 3.5, if dirty { p.warn } else { p.ok });
    ui.painter().galley(pos2(r.min.x + 22.0, r.center().y - g.size().y / 2.0), g, p.muted);
    resp.on_hover_text(if dirty { crate::i18n::tr("Ungespeicherte Änderungen") } else { crate::i18n::tr("Gespeichert") });
}

/// group capsule in the toolbar: what belongs together sits in one pill
pub fn capsule<R>(ui: &mut Ui, tint: Option<Color32>, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = pal(ui.ctx());
    let fill = match tint { Some(t) => mix(p.panel, t, if p.dark { 0.14 } else { 0.10 }), None => mix(p.panel, p.well, 0.6) };
    let stroke = match tint { Some(t) => alpha(t, 0.45), None => p.line };
    Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(CornerRadius::same(255)).inner_margin(Margin::symmetric(6, 3)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.horizontal(add).inner
    })
}

/// Section header: coloured dot, title, thin line
pub fn section_header(ui: &mut Ui, title: &str, accent: Option<Color32>) {
    let p = pal(ui.ctx());
    let col = accent.unwrap_or(p.accent);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.5, col);
        glow(ui.painter(), r.center(), 8.0, 0.2, alpha(col, 0.35));
        ui.label(egui::RichText::new(title).font(font_bold(12.5)).color(p.muted));
        let rest = ui.available_width();
        if rest > 8.0 {
            let (r, _) = ui.allocate_exact_size(vec2(rest, 14.0), Sense::hover());
            ui.painter().line_segment([pos2(r.min.x + 4.0, r.center().y), pos2(r.max.x, r.center().y)], Stroke::new(1.0, p.line));
        }
    });
}

/// tab bar of pills (selection in the accent colour). Returns `true` if the selection changed.
pub fn tab_bar<T: PartialEq + Clone>(ui: &mut Ui, items: &[(T, String)], current: &mut T, accent: Option<Color32>) -> bool {
    let mut changed = false;
    for (id, name) in items {
        if pill_button(ui, name, *current == *id, accent).clicked() && *current != *id { *current = id.clone(); changed = true; }
    }
    changed
}

/// switch (pill with a round knob, slides)
pub fn toggle_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let h = if is_touch(&ctx) { 28.0 } else { 20.0 };
    let w = h * 1.8;
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, target_h(&ctx).max(h)), Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    let t = abt(&ctx, resp.id, *on, 0.16);
    let tr = Rect::from_center_size(rect.center(), vec2(w, h));
    let fill = mix(p.well, p.accent, t);
    ui.painter().rect(tr, CornerRadius::same(255), fill, Stroke::new(1.0, mix(p.line_strong, p.accent, t)), StrokeKind::Inside);
    let kx = tr.min.x + h / 2.0 + (w - h) * t;
    glow(ui.painter(), pos2(kx, tr.center().y), h * 0.9, 0.3, alpha(p.accent, 0.35 * t));
    ui.painter().circle_filled(pos2(kx, tr.center().y), h / 2.0 - 3.0, if *on { readable_on(fill) } else { p.muted });
    let l = label.to_string();
    resp.widget_info(|| WidgetInfo::selected(WidgetType::CheckBox, true, *on, &l));
    resp
}

/// level meter (pill with a gradient green → yellow → red); `frac` 0..1, `peak` 0..1 (hold mark)
pub fn level_meter(ui: &mut Ui, size: Vec2, frac: f32, peak: f32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    level_meter_at(ui, rect, frac, peak);
}

/// like `level_meter`, but draws into an already reserved rectangle.
pub fn level_meter_at(ui: &Ui, rect: Rect, frac: f32, peak: f32) {
    let p = pal(ui.ctx());
    let rad = CornerRadius::same(255);
    ui.painter().rect_filled(rect, rad, p.well);
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(0.0);
    if w > 1.0 {
        let fill = Rect::from_min_size(rect.min, vec2(w.max(rect.height()), rect.height()));
        let mut m = Mesh::default();
        let steps = 12;
        let col_at = |t: f32| if t < 0.7 { mix(Color32::from_rgb(0x3d, 0xd6, 0x8c), Color32::from_rgb(0xff, 0xc9, 0x4d), (t / 0.7).powi(2)) } else { mix(Color32::from_rgb(0xff, 0xc9, 0x4d), Color32::from_rgb(0xff, 0x4d, 0x6d), (t - 0.7) / 0.3) };
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let x = fill.min.x + fill.width() * t;
            let c = col_at(t * frac.clamp(0.0, 1.0));
            m.colored_vertex(pos2(x, fill.min.y), c);
            m.colored_vertex(pos2(x, fill.max.y), c);
        }
        for i in 0..steps as u32 { let a = i * 2; m.add_triangle(a, a + 1, a + 3); m.add_triangle(a, a + 3, a + 2); }
        let clip = ui.painter().with_clip_rect(rect);
        clip.add(Shape::mesh(m));
    }
    if peak > 0.02 { let x = rect.min.x + rect.width() * peak.clamp(0.0, 1.0); ui.painter().line_segment([pos2(x, rect.min.y + 1.0), pos2(x, rect.max.y - 1.0)], Stroke::new(1.5, alpha(p.text, 0.7))); }
    ui.painter().rect_stroke(rect, rad, Stroke::new(1.0, p.line), StrokeKind::Inside);
}

// ---------------------------------------------------------------------------------------------------------------- controls

/// input for rotary knobs and sliders: drag (vertical + horizontal), mouse wheel, keyboard (arrows; shift = fine)
fn knob_input(ui: &Ui, resp: &Response, v: &mut f32, per_px: f32) -> bool {
    let mut changed = false;
    let fine = ui.input(|i| i.modifiers.shift);
    if resp.dragged() {
        let d = resp.drag_delta();
        let dv = (d.x - d.y) * per_px * if fine { 0.2 } else { 1.0 };
        if dv != 0.0 { *v = (*v + dv).clamp(0.0, 1.0); changed = true; }
    }
    if resp.hovered() {
        let sc = ui.input(|i| i.smooth_scroll_delta.y);
        if sc != 0.0 { *v = (*v + sc * 0.0015 * if fine { 0.2 } else { 1.0 }).clamp(0.0, 1.0); changed = true; }
    }
    if resp.has_focus() {
        let (l, r, u, d) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
        let step = if fine { 0.005 } else { 0.02 };
        if r || u { *v = (*v + step).clamp(0.0, 1.0); changed = true; }
        if l || d { *v = (*v - step).clamp(0.0, 1.0); changed = true; }
    }
    changed
}

/// angle (0 = top, clockwise) of the 270° range for value 0..1
pub fn dial_angle(t: f32) -> f32 { (-135.0 + 270.0 * t.clamp(0.0, 1.0)).to_radians() }

/// round rotary knob (value 0..1): arc in `color`, pointer, glow when touched; name below, the value as text underneath.
/// Returns the response; `changed()` is true if the value changed.
pub fn knob(ui: &mut Ui, label: &str, v: &mut f32, text: &str, color: Color32) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let touch = is_touch(&ctx);
    let d: f32 = if touch { 64.0 } else { 52.0 };
    let wd: f32 = d.max(70.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(wd, d + 34.0), Sense::click_and_drag());
    resp.sense = Sense::click_and_drag();
    let changed = knob_input(ui, &resp, v, 0.006);
    if changed { resp.mark_changed(); }
    let id = resp.id;
    let h = hover_anim(ui, id, resp.hovered() || resp.dragged() || resp.has_focus());
    let col = on_surface(color, !p.dark);
    let c = pos2(rect.center().x, rect.min.y + d / 2.0);
    let r = d / 2.0 - 3.0;
    let painter = ui.painter();
    glow(painter, c, r * 1.9, 0.5, alpha(col, 0.10 + 0.22 * h));
    disc(painter, c, r - 4.0, mix(p.raise_hover, p.raise, 0.2), p.well, vec2(-r * 0.18, -r * 0.22));
    arc_line(painter, c, r, dial_angle(0.0), dial_angle(1.0), 5.0, alpha(p.muted, 0.28));
    let val = v.clamp(0.0, 1.0);
    if val > 0.003 { arc_line(painter, c, r, dial_angle(0.0), dial_angle(val), 5.0, col); }
    let a = dial_angle(val);
    let tip = pos2(c.x + a.sin() * (r - 6.0), c.y - a.cos() * (r - 6.0));
    let base = pos2(c.x + a.sin() * (r * 0.38), c.y - a.cos() * (r * 0.38));
    round_line(painter, base, tip, 3.0, if p.dark { Color32::WHITE } else { p.text });
    if resp.has_focus() { painter.circle_stroke(c, r + 5.0, Stroke::new(2.0, Color32::WHITE)); }
    let lf = font(11.5);
    let l = painter.layout(tr_label(label), lf.clone(), p.muted, wd);
    painter.galley(pos2(rect.center().x - l.size().x / 2.0, rect.min.y + d + 1.0), l, p.muted);
    let tv = painter.layout_no_wrap(text.to_string(), font_bold(12.0), p.text);
    let tw = tv.size().x.min(wd);
    painter.galley(pos2(rect.center().x - tw / 2.0, rect.min.y + d + 17.0), tv, p.text);
    let lab = label.to_string();
    let vv = *v as f64;
    resp.widget_info(|| WidgetInfo::slider(true, vv, &lab));
    resp.on_hover_text(format!("{label}: {text}"))
}

fn tr_label(s: &str) -> String { s.to_string() }

/// slider as a pill with value display (value 0..1) – for long lists of controls where rotary knobs need too much space.
/// `label_w` = width of the label on the left (0 = without).
pub fn slider_row(ui: &mut Ui, label: &str, label_w: f32, v: &mut f32, text: &str, color: Color32) -> Response {
    let ctx = ui.ctx().clone();
    let p = pal(&ctx);
    let touch = is_touch(&ctx);
    let h = if touch { 44.0 } else { 28.0 };
    let full = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(vec2(full, h), Sense::click_and_drag());
    let col = on_surface(color, !p.dark);
    let vg = ui.painter().layout_no_wrap(text.to_string(), font(11.5), p.text);
    let vw = if text.is_empty() { 0.0 } else { (vg.size().x + 18.0).clamp(56.0, 150.0) };
    let rail = Rect::from_min_max(pos2(rect.min.x + label_w + 4.0, rect.center().y - 3.0), pos2(rect.max.x - vw - 10.0, rect.center().y + 3.0));
    let hpad = h * 0.4;
    let track = Rect::from_min_max(pos2(rail.min.x + hpad.min(10.0), rect.min.y), pos2(rail.max.x - hpad.min(10.0), rect.max.y));
    if let Some(pp) = resp.interact_pointer_pos() {
        if resp.dragged() || resp.clicked() || resp.drag_started() {
            let fine = ui.input(|i| i.modifiers.shift);
            if fine && resp.dragged() { let d = resp.drag_delta().x; *v = (*v + d / track.width() * 0.2).clamp(0.0, 1.0); } else { *v = ((pp.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0); }
            resp.mark_changed();
        }
    } else if knob_input(ui, &resp, v, 0.0) { resp.mark_changed(); }
    let hv = hover_anim(ui, resp.id, resp.hovered() || resp.dragged() || resp.has_focus());
    let painter = ui.painter();
    if label_w > 0.0 {
        let g = painter.layout(label.to_string(), font(if touch { 14.0 } else { 12.5 }), p.muted, label_w);
        painter.galley(pos2(rect.min.x + 2.0, rect.center().y - g.size().y / 2.0), g, p.muted);
    }
    let rad = CornerRadius::same(255);
    painter.rect_filled(rail, rad, mix(p.well, p.line_strong, 0.35));
    let x = track.min.x + track.width() * v.clamp(0.0, 1.0);
    let fill = Rect::from_min_max(rail.min, pos2(x, rail.max.y));
    if fill.width() > 1.0 { painter.rect_filled(fill, rad, mix(col, if p.dark { Color32::WHITE } else { Color32::BLACK }, 0.05)); }
    let hr = if touch { 12.0 } else { 8.5 } + 1.5 * hv;
    glow(painter, pos2(x, rail.center().y), hr * 2.6, 0.3, alpha(col, 0.15 + 0.35 * hv));
    painter.circle_filled(pos2(x, rail.center().y), hr, if p.dark { Color32::WHITE } else { p.panel });
    painter.circle_stroke(pos2(x, rail.center().y), hr, Stroke::new(2.0, col));
    if resp.has_focus() { painter.circle_stroke(pos2(x, rail.center().y), hr + 4.0, Stroke::new(2.0, if p.dark { Color32::WHITE } else { p.text })); }
    if vw > 0.0 {
        let pill = Rect::from_min_max(pos2(rect.max.x - vw - 4.0, rect.center().y - 11.0), pos2(rect.max.x, rect.center().y + 11.0));
        painter.rect_filled(pill, rad, alpha(p.well, 0.9));
        let gw = vg.size().x.min(pill.width() - 6.0);
        painter.with_clip_rect(pill).galley(pos2(pill.center().x - gw / 2.0, pill.center().y - vg.size().y / 2.0), vg, p.text);
    }
    let lab = label.to_string();
    let vv = *v as f64;
    resp.widget_info(|| WidgetInfo::slider(true, vv, &lab));
    resp
}

/// choice from a few options as connected pills. Returns `true` if the selection changes.
pub fn segmented(ui: &mut Ui, items: &[&str], current: &mut usize, accent: Option<Color32>) -> bool {
    let mut ch = false;
    let p = pal(ui.ctx());
    let acc = accent.unwrap_or(p.accent);
    Frame::new().fill(p.well).corner_radius(CornerRadius::same(255)).inner_margin(Margin::same(3)).stroke(Stroke::new(1.0, p.line)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (i, n) in items.iter().enumerate() {
                if pill_button(ui, n, *current == i, Some(acc)).clicked() && *current != i { *current = i; ch = true; }
            }
        });
    });
    ch
}

// ---------------------------------------------------------------------------------------------------------------- Einklappen

fn fold_id(name: &str) -> Id { Id::new(("pt_fold", name.to_string())) }
/// Is the panel `name` collapsed? (for the session only; default `default`)
pub fn is_collapsed(ctx: &Context, name: &str, default: bool) -> bool { ctx.data(|d| d.get_temp::<bool>(fold_id(name))).unwrap_or(default) }
pub fn set_collapsed(ctx: &Context, name: &str, v: bool) { ctx.data_mut(|d| d.insert_temp(fold_id(name), v)); }
pub fn toggle_collapsed(ctx: &Context, name: &str, default: bool) { let c = is_collapsed(ctx, name, default); set_collapsed(ctx, name, !c); }

/// soft fade-in of an area (0..1) – for panels that newly appear
pub fn appear(ctx: &Context, id: impl std::hash::Hash + std::fmt::Debug, show: bool) -> f32 { abt(ctx, Id::new(("pt_appear", id)), show, 0.18) }

/// horizontal space that fills the rest of the row
pub fn fill_space(ui: &mut Ui) { let w = ui.available_width(); if w > 0.0 { ui.add_space(w); } }

pub fn text_in(ui: &mut Ui, pos: Pos2, align: Align2, text: &str, f: FontId, col: Color32) -> Rect { ui.painter().text(pos, align, text, f, col) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn text_contrast_wcag_aa() {
        for light in [false, true] {
            let p = pal_of(light);
            assert!(contrast(p.text, p.panel) >= 7.0, "Text auf Karte");
            assert!(contrast(p.text, p.bg) >= 7.0, "Text auf Grund");
            assert!(contrast(p.muted, p.panel) >= 4.5, "gedämpfter Text auf Karte light={light}: {}", contrast(p.muted, p.panel));
            assert!(contrast(p.muted, p.bg) >= 4.5, "gedämpfter Text auf Grund light={light}");
            assert!(contrast(p.muted, p.raise) >= 4.5, "gedämpfter Text auf Knopf light={light}");
            assert!(contrast(p.text, p.raise_hover) >= 7.0);
            assert!(contrast(p.accent, p.panel) >= 3.0, "Akzent als Grafik light={light}");
            assert!(contrast(p.danger, p.panel) >= 3.0);
        }
    }
    #[test] fn selected_pill_is_readable_for_every_puck_color() {
        for light in [false, true] {
            let p = pal_of(light);
            for hex in ["#ff4d6d", "#ffc94d", "#4d7cff", "#5be3a0", "#c77dff", "#4dd0e1", "#ffd24d", "#ffffff", "#000000", "#ff8a4d"] {
                let n = u32::from_str_radix(&hex[1..], 16).unwrap();
                let c = Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8);
                let f = sel_fill(p.panel, c, p.dark);
                assert!(contrast(f, readable_on(f)) >= 4.5, "{hex} light={light}: {}", contrast(f, readable_on(f)));
            }
        }
    }
    #[test] fn mix_ends() {
        let a = Color32::from_rgb(10, 20, 30);
        let b = Color32::from_rgb(210, 220, 230);
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
        assert_eq!(mix(a, b, 0.5), Color32::from_rgb(110, 120, 130));
    }
    #[test] fn dial_range() {
        assert!((dial_angle(0.0) + 135f32.to_radians()).abs() < 1e-5);
        assert!((dial_angle(1.0) - 135f32.to_radians()).abs() < 1e-5);
        assert!(dial_angle(0.5).abs() < 1e-5);
    }
    #[test] fn touch_targets_are_44() {
        let st = style_for(&Cfg { light: false, touch: true, accent: [77, 124, 255], scale: 100 });
        assert!(st.spacing.interact_size.y >= 44.0 && st.spacing.interact_size.x >= 44.0);
        let st = style_for(&Cfg { light: true, touch: false, accent: [47, 95, 224], scale: 100 });
        assert!(st.spacing.interact_size.y < 44.0);
    }
}
