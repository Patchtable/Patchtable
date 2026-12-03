//! Operating the table: pointer state, dragging, controls, steps, cables, selection frame, moving, zoom.
use super::camera::{Camera, Tween, View};
use super::draw::{self, DrawState};
use super::ghost::{self, Ghost};
use super::hit::{self, Chip, Hit, HitCtx, Zone};
use super::touch::{self, LongPress};
use crate::doc::Doc;
use crate::i18n::tr;
use crate::scene_ext::{self as se, ZOOM_MAX, ZOOM_MIN};
use egui::{pos2, vec2, Color32, CursorIcon, Key, Pos2, Rect, Sense, Ui};
use pt_core::automation::Param;
use pt_core::world::{self, Dest, Links};
use pt_core::{catalog, PuckId, Scene};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// type dragged from the puck bar (egui drag-and-drop payload)
#[derive(Debug, Clone)]
pub struct PaletteDrag(pub String);
/// puck pack from the bank dragged onto the table (index in the bank entry)
#[derive(Debug, Clone)]
pub struct BankDrag(pub usize);

#[derive(Debug, Clone, PartialEq)]
pub enum TableEvent {
    Selected(Vec<PuckId>),
    Added(PuckId, String),
    Deleted(usize),
    Moved,
    Knob(PuckId, char),
    Step(PuckId),
    Cable,
    Chip(PuckId, Chip),
    Zoomed,
    Panned,
    DropBank(usize, f32, f32),
    ToBank(Vec<PuckId>),
    Info(String),
    Limit(String),
}

#[derive(Debug, Clone)]
enum Drag {
    None,
    Move { orig: Vec<(PuckId, f32, f32)>, start: (f32, f32), moved: bool },
    Knob { id: PuckId, ring: bool, changed: bool },
    Steps { id: PuckId, value: bool, last: usize, changed: bool },
    Box { start: Pos2, additive: bool, base: HashSet<PuckId> },
    Cable { from: PuckId, extra: bool, lp: Option<LongPress> },
    /// one finger on an empty area: drag = move the table, long press = selection frame
    Touch { lp: LongPress, panning: bool },
    Secondary { start: Pos2, target: Option<(PuckId, bool)>, panned: bool },
    Pan,
}

pub struct TableState {
    pub selected: HashSet<PuckId>,
    pub hover: Option<Hit>,
    drag: Drag,
    pub view_bar: HashMap<PuckId, usize>,
    pub flash: HashMap<PuckId, f32>,
    pub chip_alpha: HashMap<PuckId, f32>,
    pub tween: Option<Tween>,
    pub solo: Option<PuckId>,
    links: Links,
    links_rev: u64,
    #[allow(dead_code)]
    last_wheel_t: f64,
    pub rect: Rect,
    pub fit_pending: bool,
    pub cable_pos: Option<(f32, f32)>,
    /// step cursor of the keyboard mode (Q/W/E): (puck, step)
    pub step_cursor: Option<(PuckId, usize)>,
    /// finger is on the screen / was used last (larger hit areas) / two-finger gesture running / control of the gesture
    pub touching: bool,
    pub touch_seen: bool,
    pub gesture_lock: bool,
    pub gesture_edit: Option<PuckId>,
    /// multi-selection by tapping (replacement for the shift key on tablets)
    pub multi_select: bool,
    /// keyboard mode `V`: cable from this puck to the world position of the chosen target (for display)
    pub cable_kb: Option<(PuckId, (f32, f32))>,
    /// preview of a puck just being dragged from the puck bar (only while the pointer is over the table)
    pub ghost: Option<Ghost>,
}
impl Default for TableState {
    fn default() -> Self {
        TableState {
            selected: HashSet::new(), hover: None, drag: Drag::None, view_bar: HashMap::new(), flash: HashMap::new(), chip_alpha: HashMap::new(),
            tween: None, solo: None, links: Links::default(), links_rev: u64::MAX, last_wheel_t: 0.0,
            rect: Rect::NOTHING, fit_pending: true, cable_pos: None, step_cursor: None,
            touching: false, touch_seen: false, gesture_lock: false, gesture_edit: None, multi_select: false, cable_kb: None, ghost: None,
        }
    }
}

impl TableState {
    pub fn select_one(&mut self, id: PuckId) { self.selected.clear(); self.selected.insert(id); }
    pub fn single(&self) -> Option<PuckId> { if self.selected.len() == 1 { self.selected.iter().next().copied() } else { None } }
    pub fn sorted(&self) -> Vec<PuckId> { let mut v: Vec<_> = self.selected.iter().copied().collect(); v.sort(); v }
    pub fn links(&self) -> &Links { &self.links }
    pub fn dragging(&self) -> bool { !matches!(self.drag, Drag::None) }
    pub fn prune(&mut self, scene: &Scene) {
        self.selected.retain(|i| scene.puck(*i).is_some());
        self.view_bar.retain(|i, _| scene.puck(*i).is_some());
        if let Some(s) = self.solo { if scene.puck(s).is_none() { self.solo = None; } }
    }
    pub fn refresh_links(&mut self, doc: &Doc) {
        if self.links_rev != doc.rev { self.links = world::compute_links(&doc.scene); self.links_rev = doc.rev; }
    }
    pub fn fly_to(&mut self, cam: Camera) { self.tween = Some(Tween { target: cam }); }
}

pub struct TableEnv<'a> {
    pub doc: &'a mut Doc,
    pub playing: bool,
    pub play_step: Option<i64>,
    pub time: f32,
    pub dt: f32,
    pub coarse: bool,
    pub light: bool,
    pub can_edit: bool,
    pub prog_bar: usize,
    /// step input of note recording: (puck, next step)
    pub rec_mark: Option<(PuckId, usize)>,
    /// text for screen readers (table and pucks as AccessKit nodes)
    pub a11y: Option<&'a crate::access::A11y>,
}

fn name_of(scene: &Scene, id: PuckId) -> String { scene.puck(id).map(se::label_of).unwrap_or_default() }

/// set a control value and report it to the engine
pub fn set_knob(doc: &mut Doc, id: PuckId, which: Param, v: f32) {
    let ty = doc.scene.puck(id).map(|p| p.ty.clone()).unwrap_or_default();
    doc.scene.set_param(id, which, v);
    let key = which.key();
    let structural = ty == "master" || catalog::pattern_param(&ty) == Some(key) || ty == "bus";
    let key_s: &'static str = match which { Param::A => "a", Param::B => "b", Param::C => "c", Param::Level => "level", Param::Xy => "xy" };
    if structural { doc.live_structure(); } else {
        let nv = se::get_param(&doc.scene, id, key).unwrap_or(v);
        doc.live_param(id, key_s, nv);
    }
}

fn knob_param(which: char) -> Param { match which { 'a' => Param::A, 'b' => Param::B, 'c' => Param::C, _ => Param::Level } }

fn mk_ctx<'a>(z: f32, play: Option<i64>, sel: Option<PuckId>, chips: Option<PuckId>, vb: &'a HashMap<PuckId, usize>, coarse: bool) -> HitCtx<'a> {
    HitCtx { z, coarse, selected: sel, playing_step: play, view_bar: vb, chips_for: chips, front: None }
}

pub fn show(ui: &mut Ui, st: &mut TableState, env: &mut TableEnv) -> Vec<TableEvent> {
    let mut ev: Vec<TableEvent> = vec![];
    let avail = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(avail, Sense::click_and_drag());
    let rect = avail;
    st.rect = rect;
    st.refresh_links(env.doc);
    st.prune(&env.doc.scene);

    let mut cam = Camera::from(&env.doc.scene.cam);
    let mut view = View::new(cam, rect);
    if st.fit_pending && rect.width() > 50.0 {
        view.fit(&env.doc.scene);
        st.fit_pending = false;
    }
    if let Some(tw) = st.tween {
        let mut c = view.cam;
        let more = tw.step(&mut c, env.dt.max(0.001));
        view.cam = c;
        if !more { st.tween = None; }
        ui.ctx().request_repaint();
    }

    // screen reader: the table as a node with a summary, every puck as a child node (only useful if AccessKit is running)
    if let Some(a) = env.a11y {
        if ui.ctx().accesskit_node_builder(resp.id, |n| { n.set_role(egui::accesskit::Role::Application); n.set_label(tr("Tisch").into_owned()); n.set_description(a.summary.clone()); }).is_some() {
            for (id, label) in &a.lines {
                if let Some(p) = env.doc.scene.puck(*id) {
                    let c = view.to_screen(p.x, p.y);
                    let r = se::radius(p) * view.z();
                    let rect = Rect::from_center_size(c, vec2(r * 2.0, r * 2.0));
                    ui.interact(rect, resp.id.with(("puck", *id)), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label.clone()));
                }
            }
        }
    }
    let pointer = ui.input(|i| i.pointer.latest_pos());
    let (primary_pressed, primary_down, _primary_released, sec_pressed, sec_down, sec_released, mid_pressed, mid_down) = ui.input(|i| (
        i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.primary_released(),
        i.pointer.button_pressed(egui::PointerButton::Secondary), i.pointer.button_down(egui::PointerButton::Secondary), i.pointer.button_released(egui::PointerButton::Secondary),
        i.pointer.button_pressed(egui::PointerButton::Middle), i.pointer.button_down(egui::PointerButton::Middle)));
    let mods = ui.input(|i| i.modifiers);
    let space = ui.input(|i| i.key_down(Key::Space));
    let inside = resp.hovered() || resp.is_pointer_button_down_on();
    let now_t = ui.input(|i| i.time);
    let (touch_start, touches_now) = ui.input(|i| (i.events.iter().any(|e| matches!(e, egui::Event::Touch { phase: egui::TouchPhase::Start, .. })), i.any_touches()));
    st.touching = touch_start || touches_now;
    if st.touching { st.touch_seen = true; } else if primary_pressed { st.touch_seen = false; }
    let coarse = env.coarse || st.touch_seen || cfg!(target_os = "android");
    let shift_like = mods.shift || mods.command || mods.ctrl || st.multi_select;

    let single = st.single();
    let view_bar = st.view_bar.clone();
    let chips_for = st.hover.map(|h| h.puck).or(single);
    let order = hit::draw_order(&env.doc.scene, None);

    // hit under the pointer
    let mut hovered: Option<Hit> = None;
    if let Some(pp) = pointer {
        if (inside || st.dragging()) && rect.contains(pp) || matches!(st.drag, Drag::Cable { .. }) {
            let (wx, wy) = view.to_world(pp);
            let c = mk_ctx(view.z(), env.play_step, single, chips_for, &view_bar, coarse);
            hovered = hit::hit_test(&env.doc.scene, &order, wx, wy, &c);
        }
    }
    if !st.dragging() { st.hover = if inside { hovered } else { None }; }

    // ------------------------------------------------------------ Two-finger gestures (tablet)
    let mut gesture_active = false;
    if let Some(m) = ui.ctx().multi_touch().filter(|m| rect.contains(m.center_pos)) {
        gesture_active = true;
        cancel_drag(st, env.doc);
        st.gesture_lock = true;
        let (cx, cy) = view.to_world(m.center_pos);
        let over = hit::hit_test(&env.doc.scene, &order, cx, cy, &mk_ctx(view.z(), env.play_step, single, chips_for, &view_bar, coarse))
            .filter(|h| matches!(h.zone, Zone::Body | Zone::Rim | Zone::Ring) && env.can_edit);
        match over {
            Some(h) => {
                if !st.selected.contains(&h.puck) { st.select_one(h.puck); ev.push(TableEvent::Selected(st.sorted())); }
                let (da, db) = touch::pinch_to_knobs(m.rotation_delta, m.zoom_delta);
                if da != 0.0 || db != 0.0 {
                    if let Some(p) = env.doc.scene.puck(h.puck) { let (a, b) = (p.a, p.b); set_knob(env.doc, h.puck, Param::A, a + da); set_knob(env.doc, h.puck, Param::B, b + db); }
                    st.gesture_edit = Some(h.puck);
                    ev.push(TableEvent::Knob(h.puck, 'a'));
                }
            }
            None => {
                if m.translation_delta != vec2(0.0, 0.0) { view.pan_by_screen(m.translation_delta); ev.push(TableEvent::Panned); }
                if (m.zoom_delta - 1.0).abs() > 1e-4 { view.zoom_at(m.center_pos, m.zoom_delta); ev.push(TableEvent::Zoomed); }
            }
        }
    }
    if !st.touching {
        if let Some(id) = st.gesture_edit.take() { let label = format!("{}: {}", name_of(&env.doc.scene, id), tr("Zwei-Finger-Geste")); env.doc.commit(&label); }
        st.gesture_lock = false;
    }
    let blocked = st.gesture_lock;

    // ------------------------------------------------------------ press
    if let (Some(pp), true, false) = (pointer, inside, blocked) {
        let (wx, wy) = view.to_world(pp);
        if primary_pressed && matches!(st.drag, Drag::None) {
            if space {
                st.drag = Drag::Pan;
            } else {
                match hovered {
                    Some(Hit { puck, zone }) => match zone {
                        Zone::Chip(chip) => {
                            if env.can_edit { chip_action(st, env.doc, puck, chip, &mut ev); }
                        }
                        Zone::Body => {
                            if shift_like { if !st.selected.remove(&puck) { st.selected.insert(puck); } }
                            else if !st.selected.contains(&puck) { st.select_one(puck); }
                            ev.push(TableEvent::Selected(st.sorted()));
                            if env.can_edit && st.selected.contains(&puck) {
                                let orig: Vec<_> = st.selected.iter().filter_map(|i| env.doc.scene.puck(*i)).map(|p| (p.id, p.x, p.y)).collect();
                                st.drag = Drag::Move { orig, start: (wx, wy), moved: false };
                            }
                        }
                        Zone::Rim | Zone::Ring => {
                            if !st.selected.contains(&puck) { st.select_one(puck); ev.push(TableEvent::Selected(st.sorted())); }
                            if env.can_edit { st.drag = Drag::Knob { id: puck, ring: zone == Zone::Ring, changed: false }; }
                        }
                        Zone::Step(i) => {
                            if !st.selected.contains(&puck) && st.selected.len() <= 1 { st.select_one(puck); ev.push(TableEvent::Selected(st.sorted())); }
                            if env.can_edit {
                                if let Some(v) = env.doc.scene.toggle_step(puck, i, None) {
                                    env.doc.live_structure();
                                    st.drag = Drag::Steps { id: puck, value: v, last: i, changed: true };
                                }
                            }
                        }
                        Zone::Bar(k) => {
                            let cur = st.view_bar.get(&puck).copied();
                            if cur == Some(k) { st.view_bar.remove(&puck); } else { st.view_bar.insert(puck, k); }
                        }
                        Zone::Socket => { if env.can_edit { st.drag = Drag::Cable { from: puck, extra: shift_like, lp: st.touching.then(|| LongPress::new(now_t, pp)) }; } }
                    },
                    None => {
                        let base = if shift_like { st.selected.clone() } else { HashSet::new() };
                        if !shift_like && !st.selected.is_empty() { st.selected.clear(); ev.push(TableEvent::Selected(vec![])); }
                        st.drag = if st.touching { Drag::Touch { lp: LongPress::new(now_t, pp), panning: false } } else { Drag::Box { start: pp, additive: shift_like, base } };
                    }
                }
            }
        }
        if (sec_pressed || mid_pressed) && matches!(st.drag, Drag::None) {
            if mid_pressed { st.drag = Drag::Pan; } else {
                let target = hovered.filter(|h| matches!(h.zone, Zone::Body | Zone::Rim | Zone::Ring | Zone::Socket)).map(|h| (h.puck, h.zone == Zone::Socket));
                st.drag = Drag::Secondary { start: pp, target, panned: false };
            }
        }
    }

    // ------------------------------------------------------------ Ziehen
    if let (Some(pp), false) = (pointer, blocked) {
        let (wx, wy) = view.to_world(pp);
        let delta = ui.input(|i| i.pointer.delta());
        let drag = std::mem::replace(&mut st.drag, Drag::None);
        st.drag = match drag {
            Drag::None => Drag::None,
            Drag::Pan => {
                if primary_down || mid_down { view.pan_by_screen(delta); if delta != vec2(0.0, 0.0) { ev.push(TableEvent::Panned); } ui.output_mut(|o| o.cursor_icon = CursorIcon::Grabbing); Drag::Pan } else { Drag::None }
            }
            Drag::Secondary { start, target, mut panned } => {
                if sec_down {
                    if panned || pp.distance(start) > 5.0 { panned = true; view.pan_by_screen(delta); ev.push(TableEvent::Panned); }
                    Drag::Secondary { start, target, panned }
                } else {
                    if sec_released && !panned && env.can_edit {
                        if let Some((id, socket)) = target {
                            if socket { env.doc.scene.unplug(id); env.doc.commit(&format!("{} {}", name_of(&env.doc.scene, id), tr("ohne eigene Kabel"))); ev.push(TableEvent::Cable); }
                            else if env.doc.scene.puck(id).map(|p| p.ty != "master").unwrap_or(false) {
                                let label = format!("{} {}", name_of(&env.doc.scene, id), tr("gelöscht"));
                                env.doc.scene.remove_puck(id);
                                st.selected.remove(&id);
                                env.doc.commit(&label);
                                ev.push(TableEvent::Deleted(1));
                            }
                        }
                    }
                    Drag::None
                }
            }
            Drag::Move { orig, start, mut moved } => {
                if primary_down {
                    let (dx, dy) = (wx - start.0, wy - start.1);
                    if moved || (dx * dx + dy * dy).sqrt() * view.z() > 3.0 {
                        moved = true;
                        for (id, ox, oy) in &orig { if let Some(p) = env.doc.scene.puck_mut(*id) { p.x = ox + dx; p.y = oy + dy; } }
                        env.doc.live_structure();
                    }
                    Drag::Move { orig, start, moved }
                } else {
                    if moved {
                        // dragged off the table (e.g. onto the bar): delete; otherwise move
                        let outside = !rect.contains(pp);
                        if outside {
                            for (id, _, _) in &orig { if let Some(p) = env.doc.scene.puck(*id) { if p.ty != "master" { st.selected.remove(id); } } }
                            let ids: Vec<PuckId> = orig.iter().map(|o| o.0).collect();
                            ev.push(TableEvent::ToBank(ids.clone()));
                            // handed back to the bar: reset the position, the bar decides (delete)
                            for (id, ox, oy) in &orig { if let Some(p) = env.doc.scene.puck_mut(*id) { p.x = *ox; p.y = *oy; } }
                            env.doc.live_structure();
                        } else {
                            let label = if orig.len() == 1 { format!("{} {}", name_of(&env.doc.scene, orig[0].0), tr("verschoben")) } else { tr("Auswahl verschoben").into_owned() };
                            env.doc.commit(&label);
                            ev.push(TableEvent::Moved);
                        }
                    }
                    Drag::None
                }
            }
            Drag::Knob { id, ring, mut changed } => {
                if primary_down {
                    if let Some(p) = env.doc.scene.puck(id) {
                        let v = world::param_from_pointer(p, wx, wy);
                        let which = if ring { 'b' } else { 'a' };
                        set_knob(env.doc, id, knob_param(which), v);
                        changed = true;
                        ev.push(TableEvent::Knob(id, which));
                    }
                    Drag::Knob { id, ring, changed }
                } else {
                    if changed {
                        let which = if ring { 'b' } else { 'a' };
                        let (n, _) = crate::table::fmt::names(&env.doc.scene.puck(id).map(|p| p.ty.clone()).unwrap_or_default()).clone().into_pair();
                        let _ = n;
                        let label = format!("{}: {}", name_of(&env.doc.scene, id), knob_label(&env.doc.scene, id, which));
                        env.doc.commit(&label);
                    }
                    Drag::None
                }
            }
            Drag::Steps { id, value, mut last, changed } => {
                if primary_down {
                    let c = mk_ctx(view.z(), env.play_step, single, chips_for, &view_bar, coarse);
                    if let Some(p) = env.doc.scene.puck(id) {
                        // only the step ring of the dragged puck counts
                        let zn = hit::zones(p, &c);
                        let r = se::radius(p);
                        let dd = ((wx - p.x).powi(2) + (wy - p.y).powi(2)).sqrt() / r;
                        if (dd - se::STEP_RING).abs() < zn.step_w * 1.4 {
                            if let Some(Hit { puck, zone: Zone::Step(i) }) = hit::hit_zone(&env.doc.scene, &[id], wx, wy, &c) {
                                if puck == id && i != last {
                                    env.doc.scene.toggle_step(id, i, Some(value));
                                    env.doc.live_structure();
                                    last = i;
                                    ev.push(TableEvent::Step(id));
                                }
                            }
                        }
                    }
                    Drag::Steps { id, value, last, changed }
                } else {
                    if changed { env.doc.commit_key(&format!("{}: {}", name_of(&env.doc.scene, id), tr("Schritte")), Some(&format!("steps:{id}"))); ev.push(TableEvent::Step(id)); }
                    Drag::None
                }
            }
            Drag::Box { start, additive, base } => {
                if primary_down {
                    let r = Rect::from_two_pos(start, pp);
                    let (x0, y0) = view.to_world(r.min);
                    let (x1, y1) = view.to_world(r.max);
                    let mut sel = base.clone();
                    if r.width() > 3.0 || r.height() > 3.0 { for id in hit::pucks_in_rect(&env.doc.scene, x0, y0, x1, y1) { sel.insert(id); } }
                    if sel != st.selected { st.selected = sel; ev.push(TableEvent::Selected(st.sorted())); }
                    st.cable_pos = None;
                    Drag::Box { start, additive, base }
                } else { Drag::None }
            }
            Drag::Touch { mut lp, panning } => {
                if !primary_down { Drag::None }
                else if lp.update(now_t, pp) {
                    // long press: selection frame from the press point
                    Drag::Box { start: lp.p0, additive: shift_like, base: if shift_like { st.selected.clone() } else { HashSet::new() } }
                } else if lp.slipped {
                    view.pan_by_screen(delta);
                    if delta != vec2(0.0, 0.0) { ev.push(TableEvent::Panned); }
                    Drag::Touch { lp, panning: true }
                } else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)); Drag::Touch { lp, panning } }
            }
            Drag::Cable { from, extra, mut lp } => {
                let fired = primary_down && lp.as_mut().is_some_and(|l| l.update(now_t, pp));
                if fired {
                    // long press on the jack: remove own cables
                    st.cable_pos = None;
                    if env.can_edit { env.doc.scene.unplug(from); env.doc.commit(&format!("{} {}", name_of(&env.doc.scene, from), tr("ohne eigene Kabel"))); ev.push(TableEvent::Cable); }
                    Drag::None
                } else {
                st.cable_pos = Some((wx, wy));
                if primary_down && lp.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)); }
                if primary_down { Drag::Cable { from, extra, lp } } else {
                    st.cable_pos = None;
                    let c = mk_ctx(view.z(), env.play_step, single, None, &view_bar, coarse);
                    let dest = hit::hit_zone(&env.doc.scene, &order, wx, wy, &c).and_then(|h| env.doc.scene.puck(h.puck).map(|p| if p.ty == "master" { Dest::Master } else { Dest::Puck(p.id) }));
                    if let Some(d) = dest {
                        if env.doc.scene.can_cable(from, d) {
                            let label = format!("{} → {}", name_of(&env.doc.scene, from), match d { Dest::Master => "MASTER".to_string(), Dest::Puck(i) => name_of(&env.doc.scene, i) });
                            if extra { env.doc.scene.toggle_cable(from, d); } else { env.doc.scene.set_cable(from, d.to_target()); }
                            env.doc.commit(&label);
                            ev.push(TableEvent::Cable);
                        }
                    }
                    Drag::None
                }
                }
            }
        };
    }
    if !primary_down && !sec_down && !mid_down && st.dragging() && !matches!(st.drag, Drag::None) && pointer.is_none() { st.drag = Drag::None; }

    // ------------------------------------------------------------ Mausrad, Zoom
    if inside {
        let (scroll, zoom_delta, ctrl) = ui.input(|i| {
            let mut dy = 0.0;
            for e in &i.raw.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = e {
                    dy += delta.y * match unit { egui::MouseWheelUnit::Point => 1.0, egui::MouseWheelUnit::Line => 50.0, egui::MouseWheelUnit::Page => 400.0 };
                }
            }
            (dy, i.zoom_delta(), i.modifiers.command || i.modifiers.ctrl)
        });
        if let Some(pp) = pointer {
            if zoom_delta != 1.0 && !ctrl && !gesture_active && !blocked { view.zoom_at(pp, zoom_delta); ev.push(TableEvent::Zoomed); }
            if scroll != 0.0 {
                let (wx, wy) = view.to_world(pp);
                let over = hovered.filter(|h| matches!(h.zone, Zone::Body | Zone::Rim | Zone::Ring));
                if ctrl || over.is_none() || !env.can_edit {
                    let f = (scroll * 0.0016).exp();
                    view.zoom_at(pp, f);
                    ev.push(TableEvent::Zoomed);
                } else if let Some(h) = over {
                    let which = if h.zone == Zone::Ring { 'b' } else { 'a' };
                    let notches = (scroll / 50.0).clamp(-3.0, 3.0);
                    let step = if mods.shift { 0.004 } else { 0.02 };
                    if let Some(p) = env.doc.scene.puck(h.puck) {
                        let cur = if which == 'a' { p.a } else { p.b };
                        set_knob(env.doc, h.puck, knob_param(which), cur + notches * step);
                        let label = format!("{}: {}", name_of(&env.doc.scene, h.puck), knob_label(&env.doc.scene, h.puck, which));
                        env.doc.commit_key(&label, Some(&format!("wheel:{}:{}", h.puck, which)));
                        ev.push(TableEvent::Knob(h.puck, which));
                    }
                    let _ = (wx, wy);
                }
            }
        }
    }

    cam = view.cam;
    env.doc.scene.cam = cam.into();

    // ------------------------------------------------------------ preview when dragging from the bar
    // (not in the release frame: the real puck is created right away)
    st.ghost = None;
    if let Some(pl) = resp.dnd_hover_payload::<PaletteDrag>() {
        if ui.input(|i| i.pointer.any_down()) {
            st.ghost = ghost::ghost_at(&env.doc.scene, &st.links, &view, ui.input(|i| i.pointer.interact_pos()), &pl.0, env.can_edit);
        }
    }

    // ------------------------------------------------------------ dropping from the bar / bank
    if let Some(payload) = resp.dnd_release_payload::<PaletteDrag>() {
        if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) {
            if env.can_edit {
                let (wx, wy) = view.to_world(pp);
                let (fx, fy) = ghost::placement(&env.doc.scene, wx, wy);
                match se::add_puck(&mut env.doc.scene, &payload.0, fx, fy) {
                    Some(id) => {
                        let label = format!("{} {}", name_of(&env.doc.scene, id), tr("hinzugefügt"));
                        env.doc.commit(&label);
                        st.select_one(id);
                        ev.push(TableEvent::Added(id, payload.0.clone()));
                        ev.push(TableEvent::Selected(vec![id]));
                    }
                    None => ev.push(TableEvent::Limit(tr("Dieser Puck lässt sich nicht mehr hinzufügen (Höchstzahl erreicht oder keine Slave-Taste frei).").into_owned())),
                }
            }
        }
    }
    if let Some(payload) = resp.dnd_release_payload::<BankDrag>() {
        if let Some(pp) = ui.input(|i| i.pointer.interact_pos()) { let (wx, wy) = view.to_world(pp); ev.push(TableEvent::DropBank(payload.0, wx, wy)); }
    }

    // ------------------------------------------------------------ Zeichnen
    let painter = ui.painter_at(rect);
    draw::draw_backdrop(&painter, rect, &view, env.light);
    // Chip-Einblendung
    let target_chips: Option<PuckId> = st.hover.map(|h| h.puck).or(single);
    for id in env.doc.scene.pucks.iter().map(|p| p.id).collect::<Vec<_>>() {
        let want = if Some(id) == target_chips { 1.0 } else { 0.0 };
        let a = st.chip_alpha.get(&id).copied().unwrap_or(0.0);
        let k = (env.dt * if want > 0.0 { 18.0 } else { 10.0 }).min(1.0);
        let mut na = a + (want - a) * k;
        if want > 0.0 && na > 0.97 { na = 1.0 }
        if want == 0.0 && na < 0.03 { na = 0.0 }
        if na > 0.0 { st.chip_alpha.insert(id, na); } else { st.chip_alpha.remove(&id); }
        if (na - want).abs() > 0.01 { ui.ctx().request_repaint(); }
    }
    for v in st.flash.values_mut() { *v *= (-env.dt * 6.0).exp(); }
    st.flash.retain(|_, v| *v > 0.01);
    let ctx = mk_ctx(view.z(), env.play_step, single, target_chips, &view_bar, coarse);
    let marquee = match &st.drag { Drag::Box { start, .. } => pointer.map(|pp| Rect::from_two_pos(*start, pp)), _ => None };
    let cable_drag = match &st.drag { Drag::Cable { from, .. } => st.cable_pos.map(|p| (*from, p)), _ => st.cable_kb };
    let dstate = DrawState {
        scene: &env.doc.scene, links: &st.links, view: &view, ctx: &ctx, selected: &st.selected, hover: st.hover, playing: env.playing, time: env.time,
        solo: st.solo, flash: &st.flash, cable_drag, marquee, bpm_progress_dots: Some(env.prog_bar), chip_alpha: &st.chip_alpha, light: env.light, rec_mark: env.rec_mark,
    };
    draw::draw_scene(&painter, &dstate);
    if let Some(g) = &st.ghost { draw::draw_ghost(&painter, &dstate, g, st.touching); }

    if let (Drag::Touch { lp, .. }, Some(pp)) = (&st.drag, pointer) {
        let k = lp.progress(now_t, pp);
        if k > 0.02 { painter.circle_stroke(lp.p0, 10.0 + 28.0 * k, egui::Stroke::new(3.0, Color32::from_rgba_unmultiplied(124, 166, 255, (60.0 + 160.0 * k) as u8))); }
    }
    if let Some(h) = st.hover {
        let icon = match h.zone { Zone::Body => CursorIcon::Grab, Zone::Rim | Zone::Ring => CursorIcon::ResizeVertical, Zone::Step(_) | Zone::Chip(_) | Zone::Bar(_) | Zone::Socket => CursorIcon::PointingHand };
        if st.dragging() { ui.output_mut(|o| o.cursor_icon = if matches!(st.drag, Drag::Move { .. }) { CursorIcon::Grabbing } else { icon }); } else { ui.output_mut(|o| o.cursor_icon = icon); }
    }
    if st.dragging() { ui.ctx().request_repaint(); }
    // tablet: toggle "Multi-selection" (replacement for the shift key), large hit area
    if coarse && env.can_edit {
        let r = Rect::from_min_size(rect.left_bottom() + vec2(12.0, -60.0), vec2(168.0, 48.0));
        let b = ui.put(r, egui::Button::new(tr("Mehrfachauswahl")).selected(st.multi_select));
        if b.on_hover_text(tr("Antippen wählt mehrere Pucks (ersetzt die Umschalttaste)")).clicked() { st.multi_select = !st.multi_select; }
    }
    ev
}

/// cancel the running one-finger gesture (a two-finger gesture begins): moves are taken back
fn cancel_drag(st: &mut TableState, doc: &mut Doc) {
    if let Drag::Move { orig, moved, .. } = &st.drag {
        if *moved { for (id, ox, oy) in orig { if let Some(p) = doc.scene.puck_mut(*id) { p.x = *ox; p.y = *oy; } } doc.live_structure(); }
    }
    st.drag = Drag::None;
    st.cable_pos = None;
}

fn knob_label(scene: &Scene, id: PuckId, which: char) -> String {
    let Some(p) = scene.puck(id) else { return String::new() };
    let (na, nb, nc) = crate::table::fmt::names(&p.ty);
    let n = match which { 'a' => na, 'b' => nb, _ => nc.unwrap_or_default() };
    format!("{} {}", n, crate::table::fmt::fmt(p, which))
}

trait IntoPair { fn into_pair(self) -> (String, String); }
impl IntoPair for (String, String, Option<String>) { fn into_pair(self) -> (String, String) { (self.0, self.1) } }

fn chip_action(st: &mut TableState, doc: &mut Doc, id: PuckId, chip: Chip, ev: &mut Vec<TableEvent>) {
    let name = name_of(&doc.scene, id);
    match chip {
        Chip::Solo => { st.solo = if st.solo == Some(id) { None } else { Some(id) }; doc.sync.full = true; doc.rev += 1; }
        Chip::Mute => { let on = doc.scene.toggle_mute(id); doc.commit(&format!("{} {}", name, if on { tr("stumm") } else { tr("laut") })); }
        Chip::Bypass => { let on = doc.scene.toggle_bypass(id); doc.commit(&format!("{} {}", name, if on { tr("Bypass an") } else { tr("Bypass aus") })); }
        Chip::Delete => {
            if doc.scene.puck(id).map(|p| p.ty != "master").unwrap_or(false) {
                doc.scene.remove_puck(id);
                st.selected.remove(&id);
                doc.commit(&format!("{} {}", name, tr("gelöscht")));
                ev.push(TableEvent::Deleted(1));
            }
        }
    }
    ev.push(TableEvent::Chip(id, chip));
}

/// set the camera so that all pucks are visible (animated)
pub fn fit_all(st: &mut TableState, doc: &Doc) {
    let mut v = View::new(Camera::from(&doc.scene.cam), st.rect.max(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))));
    v.fit(&doc.scene);
    st.fly_to(v.cam);
}
trait RectMax { fn max(self, o: Rect) -> Rect; }
impl RectMax for Rect { fn max(self, o: Rect) -> Rect { if self.width() > 50.0 && self.height() > 50.0 { self } else { o } } }

pub fn focus_on(st: &mut TableState, doc: &Doc, ids: &[PuckId]) {
    let Some((x, y)) = se::selection_center(&doc.scene, ids) else { return };
    let mut cam = Camera::from(&doc.scene.cam);
    cam.x = x; cam.y = y; cam.z = cam.z.clamp(1.6, 2.2);
    st.fly_to(cam);
}

pub fn zoom_by(doc: &mut Doc, st: &TableState, f: f32) {
    let mut v = View::new(Camera::from(&doc.scene.cam), if st.rect.width() > 10.0 { st.rect } else { Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)) });
    v.zoom_center(f);
    doc.scene.cam = v.cam.into();
}
pub fn pan_by(doc: &mut Doc, dx: f32, dy: f32) {
    let mut c = Camera::from(&doc.scene.cam);
    c.x -= dx / c.z; c.y -= dy / c.z;
    doc.scene.cam = c.into();
}

/// zoom limits for tests/display
pub fn zoom_range() -> (f32, f32) { (ZOOM_MIN, ZOOM_MAX) }

/// files that were dragged onto the table: target puck under the pointer if it takes samples
pub fn drop_target(scene: &Scene, view: &View, pos: Pos2, coarse: bool) -> Option<PuckId> {
    let (wx, wy) = view.to_world(pos);
    let order = hit::draw_order(scene, None);
    let vb = HashMap::new();
    let c = HitCtx { z: view.z(), coarse, selected: None, playing_step: None, view_bar: &vb, chips_for: None, front: None };
    let h = hit::hit_zone(scene, &order, wx, wy, &c)?;
    scene.puck(h.puck).filter(|p| se::uses_sample(&p.ty)).map(|p| p.id)
}

pub type DroppedFiles = Vec<PathBuf>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Doc;

    #[test] fn set_knob_clamps_and_syncs() {
        let mut d = Doc::new(Scene::default());
        let id = se::add_puck(&mut d.scene, "kick", 100.0, 100.0).unwrap();
        d.take_sync();
        set_knob(&mut d, id, Param::B, 1.7);
        assert_eq!(d.scene.puck(id).unwrap().b, 1.0);
        assert!(d.sync.params.iter().any(|(i, k, _)| *i == id && *k == "b") || d.sync.full);
    }
    #[test] fn pattern_knob_forces_full_sync() {
        let mut d = Doc::new(Scene::default());
        let id = se::add_puck(&mut d.scene, "kick", 100.0, 100.0).unwrap();
        d.take_sync();
        set_knob(&mut d, id, Param::A, 0.9);
        assert!(d.sync.full);
    }
    #[test] fn drop_target_finds_sample_puck() {
        let mut s = Scene::default();
        let id = se::add_puck(&mut s, "sample", 0.0, 0.0).unwrap();
        let k = se::add_puck(&mut s, "kick", 500.0, 0.0).unwrap();
        let v = View::new(Camera { x: 0.0, y: 0.0, z: 1.0 }, Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0)));
        assert_eq!(drop_target(&s, &v, pos2(400.0, 300.0), false), Some(id));
        assert_eq!(drop_target(&s, &v, v.to_screen(500.0, 0.0), false), None);
        let _ = k;
    }
    // ---------------------------------------------------------------- Touch (simulierte egui-Ereignisse)
    use egui::{Event, RawInput, TouchDeviceId, TouchId, TouchPhase};
    fn touch(id: u64, phase: TouchPhase, p: Pos2) -> Event { Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos: p, force: None } }
    fn pointer_for(p: Pos2, phase: TouchPhase) -> Vec<Event> {
        match phase {
            TouchPhase::Start => vec![Event::PointerMoved(p), Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
            TouchPhase::Move => vec![Event::PointerMoved(p)],
            _ => vec![Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }, Event::PointerGone],
        }
    }
    struct Rig { ctx: egui::Context, st: TableState, doc: Doc, t: f64 }
    impl Rig {
        fn new() -> Rig {
            let mut st = TableState::default(); st.fit_pending = false;
            let mut doc = Doc::new(Scene::default());
            doc.scene.cam = Camera { x: 0.0, y: 0.0, z: 1.0 }.into();
            let r = Rig { ctx: egui::Context::default(), st, doc, t: 1.0 };
            r
        }
        fn frame(&mut self, events: Vec<Event>, dt: f64) -> Vec<TableEvent> {
            self.t += dt;
            let raw = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))), time: Some(self.t), events, ..Default::default() };
            let (st, doc) = (&mut self.st, &mut self.doc);
            let mut out = vec![];
            let fo = self.ctx.run_ui(raw, |ui| {
                let mut env = TableEnv { doc, playing: false, play_step: None, time: 0.0, dt: 0.016, coarse: false, light: false, can_edit: true, prog_bar: 0, rec_mark: None, a11y: None };
                out = show(ui, st, &mut env);
            });
            fo.drop_without_applying_deltas();
            out
        }
    }

    /// dragging from the bar: preview on the table at the pointer position, on release the puck is created exactly there
    #[test] fn dragging_from_the_bar_shows_a_ghost_and_drop_places_it_there() {
        for touch_mode in [false, true] {
            let mut r = Rig::new();
            r.frame(vec![], 0.016);
            let view = View::new(Camera::from(&r.doc.scene.cam), r.st.rect);
            let target = view.to_screen(300.0, 200.0);
            let before = r.doc.scene.pucks.len();
            egui::DragAndDrop::set_payload(&r.ctx, PaletteDrag("kick".into()));
            let down = |p: Pos2, t: bool| -> Vec<Event> { if t { [touch(1, TouchPhase::Start, p)].into_iter().chain(pointer_for(p, TouchPhase::Start)).collect() } else { pointer_for(p, TouchPhase::Start) } };
            let mv = |p: Pos2, t: bool| -> Vec<Event> { if t { [touch(1, TouchPhase::Move, p)].into_iter().chain(pointer_for(p, TouchPhase::Move)).collect() } else { pointer_for(p, TouchPhase::Move) } };
            r.frame(down(pos2(target.x, 700.0), touch_mode), 0.016); // press begins in the bar below the table
            r.frame(mv(target, touch_mode), 0.016);
            let g = r.st.ghost.clone().unwrap_or_else(|| panic!("keine Vorschau (touch={touch_mode})"));
            assert_eq!(g.ty, "kick");
            assert_eq!(g.radius, pt_core::world::radius_of("kick"));
            assert!(((g.x - 300.0).powi(2) + (g.y - 200.0).powi(2)).sqrt() < 0.5, "Vorschau am Zeiger: {} {} (touch={touch_mode})", g.x, g.y);
            assert_eq!(r.doc.scene.pucks.len(), before, "Vorschau legt noch nichts an");
            // release: the puck is created at the position of the preview, afterwards no preview any more
            let up: Vec<Event> = if touch_mode { [touch(1, TouchPhase::End, target)].into_iter().chain(pointer_for(target, TouchPhase::End)).collect() } else { pointer_for(target, TouchPhase::End) };
            let mut evs = r.frame(up, 0.016);
            evs.extend(r.frame(vec![], 0.016));
            let added = evs.iter().find_map(|e| if let TableEvent::Added(id, _) = e { Some(*id) } else { None }).unwrap_or_else(|| panic!("kein Puck entstanden (touch={touch_mode})"));
            let p = r.doc.scene.puck(added).unwrap();
            assert_eq!((p.x, p.y), (g.x, g.y), "Platzierung == Vorschau (touch={touch_mode})");
            assert!(r.st.ghost.is_none(), "nach dem Loslassen keine Vorschau");
        }
    }
    /// without dragging from the bar no preview; a pointer outside the table neither
    #[test] fn no_ghost_without_a_palette_drag() {
        let mut r = Rig::new();
        r.frame(vec![], 0.016);
        r.frame(pointer_for(pos2(400.0, 300.0), TouchPhase::Start), 0.016);
        r.frame(pointer_for(pos2(420.0, 310.0), TouchPhase::Move), 0.016);
        assert!(r.st.ghost.is_none());
    }
    #[test] fn two_finger_pinch_zooms_and_pans_empty_table() {
        let mut r = Rig::new();
        r.doc.scene.cam = Camera { x: 600.0, y: 0.0, z: 1.0 }.into(); // the master then lies outside the centre of the image
        let (a, b) = (pos2(300.0, 300.0), pos2(500.0, 300.0));
        r.frame(vec![], 0.016);
        let z0 = r.doc.scene.cam.z;
        r.frame([touch(1, TouchPhase::Start, a), touch(2, TouchPhase::Start, b)].into_iter().chain(pointer_for(a, TouchPhase::Start)).collect(), 0.016);
        // spread fingers
        for k in 1..=6 { let d = 12.0 * k as f32; r.frame(vec![touch(1, TouchPhase::Move, pos2(300.0 - d, 300.0)), touch(2, TouchPhase::Move, pos2(500.0 + d, 300.0))], 0.016); }
        assert!(r.doc.scene.cam.z > z0 * 1.2, "Pinch hat nicht gezoomt: {} → {}", z0, r.doc.scene.cam.z);
        assert!(r.st.gesture_lock, "Geste sperrt Ein-Finger-Aktionen");
        assert!(r.st.selected.is_empty());
        // move both fingers together
        let (cx0, _) = (r.doc.scene.cam.x, 0);
        for k in 1..=5 { let d = 20.0 * k as f32; r.frame(vec![touch(1, TouchPhase::Move, pos2(228.0 + d, 300.0)), touch(2, TouchPhase::Move, pos2(572.0 + d, 300.0))], 0.016); }
        assert!(r.doc.scene.cam.x < cx0 - 10.0, "Verschieben: {} → {}", cx0, r.doc.scene.cam.x);
        r.frame(vec![touch(1, TouchPhase::End, pos2(400.0, 300.0)), touch(2, TouchPhase::End, pos2(700.0, 300.0))], 0.016);
        r.frame(vec![], 0.016);
        assert!(!r.st.gesture_lock);
    }
    #[test] fn one_finger_on_empty_table_pans_and_long_press_starts_box() {
        let mut r = Rig::new();
        let id = se::add_puck(&mut r.doc.scene, "kick", 0.0, 0.0).unwrap();
        r.frame(vec![], 0.016);
        // drag = move the table
        let p0 = pos2(600.0, 500.0);
        r.frame([touch(1, TouchPhase::Start, p0)].into_iter().chain(pointer_for(p0, TouchPhase::Start)).collect(), 0.016);
        let x0 = r.doc.scene.cam.x;
        for k in 1..=5 { let p = pos2(600.0 - 15.0 * k as f32, 500.0); r.frame([touch(1, TouchPhase::Move, p)].into_iter().chain(pointer_for(p, TouchPhase::Move)).collect(), 0.016); }
        assert!(r.doc.scene.cam.x > x0 + 20.0, "Tisch wurde nicht verschoben");
        r.frame([touch(1, TouchPhase::End, pos2(525.0, 500.0))].into_iter().chain(pointer_for(pos2(525.0, 500.0), TouchPhase::End)).collect(), 0.016);
        r.frame(vec![], 0.016);
        // long press = selection frame: then drag it open and capture the puck
        let w = View::new(Camera::from(&r.doc.scene.cam), r.st.rect);
        let pc = w.to_screen(0.0, 0.0);
        let start = pos2(pc.x - 120.0, pc.y - 120.0);
        r.frame([touch(1, TouchPhase::Start, start)].into_iter().chain(pointer_for(start, TouchPhase::Start)).collect(), 0.016);
        r.frame(vec![], touch::LONG_PRESS_SECS + 0.1);
        r.frame(vec![], 0.05);
        assert!(matches!(r.st.drag, Drag::Box { .. }), "kein Auswahlrahmen nach langem Druck: {:?}", r.st.drag);
        let end = pos2(pc.x + 120.0, pc.y + 120.0);
        r.frame([touch(1, TouchPhase::Move, end)].into_iter().chain(pointer_for(end, TouchPhase::Move)).collect(), 0.016);
        assert!(r.st.selected.contains(&id), "Auswahlrahmen hat den Puck nicht erfasst");
    }
    #[test] fn two_fingers_over_puck_turn_knobs() {
        let mut r = Rig::new();
        let id = se::add_puck(&mut r.doc.scene, "bass", 400.0, 0.0).unwrap();
        r.doc.scene.cam = Camera { x: 400.0, y: 0.0, z: 1.0 }.into();
        r.frame(vec![], 0.016);
        let w = View::new(Camera::from(&r.doc.scene.cam), r.st.rect);
        let c = w.to_screen(400.0, 0.0);
        let (a0, b0) = { let p = r.doc.scene.puck(id).unwrap(); (p.a, p.b) };
        let (f1, f2) = (pos2(c.x - 20.0, c.y), pos2(c.x + 20.0, c.y));
        r.frame(vec![touch(1, TouchPhase::Start, f1), touch(2, TouchPhase::Start, f2), Event::PointerMoved(f1)], 0.016);
        // rotate the fingers around the centre (circular arc) and spread slightly
        for k in 1..=8 {
            let ang = k as f32 * 0.12; let rad = 20.0 + k as f32 * 2.0;
            let (dx, dy) = (ang.cos() * rad, ang.sin() * rad);
            r.frame(vec![touch(1, TouchPhase::Move, pos2(c.x - dx, c.y - dy)), touch(2, TouchPhase::Move, pos2(c.x + dx, c.y + dy))], 0.016);
        }
        let (a1, b1) = { let p = r.doc.scene.puck(id).unwrap(); (p.a, p.b) };
        assert!((a1 - a0).abs() > 0.02, "Drehen hat a nicht geändert ({a0} → {a1})");
        assert!(b1 > b0, "Spreizen hat b nicht erhöht ({b0} → {b1})");
        let z = r.doc.scene.cam.z;
        assert!((z - 1.0).abs() < 1e-3, "über einem Puck wird nicht gezoomt");
        let rev = r.doc.history.len();
        r.frame(vec![touch(1, TouchPhase::End, f1), touch(2, TouchPhase::End, f2)], 0.016);
        r.frame(vec![], 0.016);
        r.frame(vec![], 0.016);
        assert_eq!(r.doc.history.len(), rev + 1, "die Geste ist ein Verlaufsschritt");
    }
    #[test] fn selection_state_helpers() {
        let mut st = TableState::default();
        st.select_one(3);
        assert_eq!(st.single(), Some(3));
        st.selected.insert(4);
        assert_eq!(st.single(), None);
        assert_eq!(st.sorted(), vec![3, 4]);
    }
}
