//! VST3 puck in the inspector: plugin selection from `pt_vst::scan` (search in the subprocess `pt-vst-scan` with progress display and
//! cache), load status, assignment of controls a/b/c, parameter list with controls (only visible rows are computed),
//! take state into the document / save to and load from file, button for the plugin editor window (feature `editor`).
use super::*;
#[cfg(target_os = "android")]
use crate::android::rfd; // Android: replacement for the file dialogs (see android.rs)
use pt_audio::voices::vst::{self as avst, VstParamInfo, VstStatus};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// progress of the running search (written by the search thread, read by the UI)
#[derive(Default)]
pub struct ScanProgress { pub done: AtomicUsize, pub total: AtomicUsize, pub current: Mutex<String>, pub cancel: AtomicBool }

pub struct ScanJob { pub rx: std::sync::mpsc::Receiver<Vec<pt_vst::PluginInfo>>, pub progress: Arc<ScanProgress> }

/// Cached parameter list of a running plugin
#[derive(Default)]
pub struct ParamCache { pub puck: PuckId, pub key: String, pub list: Vec<VstParamInfo> }

pub fn cache_file() -> std::path::PathBuf { crate::settings::Settings::data_dir().join("vst-plugins.json") }
pub fn load_cache() -> Vec<pt_vst::PluginInfo> { load_cache_from(&cache_file()) }
pub fn save_cache(list: &[pt_vst::PluginInfo]) { save_cache_to(&cache_file(), list) }
pub fn load_cache_from(p: &std::path::Path) -> Vec<pt_vst::PluginInfo> {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub fn save_cache_to(p: &std::path::Path, list: &[pt_vst::PluginInfo]) {
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    if let Ok(b) = serde_json::to_vec(list) { let _ = std::fs::write(p, b); }
}

/// Is the scanner program next to the app (search in the subprocess)?
pub fn scanner_present() -> bool { pt_vst::scan::scanner_exe().is_some() }

/// display text for the load status: (text, error?)
pub fn status_text(s: &VstStatus) -> (String, bool) {
    match s {
        VstStatus::Empty => (tr("Noch kein Plugin gewählt.").into_owned(), false),
        VstStatus::NoHost => (tr("VST3-Unterstützung ist in dieser Fassung nicht eingebaut.").into_owned(), true),
        VstStatus::Loading => (tr("Plugin wird geladen …").into_owned(), false),
        VstStatus::Ready => (tr("Plugin geladen").into_owned(), false),
        VstStatus::Failed(e) => (format!("{}: {}", tr("Laden fehlgeschlagen"), e), true),
    }
}

/// parameters whose title contains the filter (case-insensitive; empty filter = all)
pub fn filter_params<'a>(list: &'a [VstParamInfo], f: &str) -> Vec<&'a VstParamInfo> {
    let f = f.to_lowercase();
    list.iter().filter(|p| !p.read_only && (f.is_empty() || p.title.to_lowercase().contains(&f))).collect()
}

/// Is an editor window possible in this build?
pub fn editor_supported() -> bool { crate::editor_window::supported() }

impl InspCtx<'_> {
    #[cfg_attr(target_os = "android", allow(unused_variables, unreachable_code))]
    pub(super) fn vst_ui(&mut self, ui: &mut Ui, id: PuckId) {
        // Android: there is no VST3 there (no plugin modules, no process scanner); the puck stays in the table but is silent.
        #[cfg(target_os = "android")]
        {
            ui.label(if crate::i18n::is_german() { "VST3-Plugins sind auf Android nicht verfügbar. Der Puck bleibt im Tisch erhalten, bleibt aber stumm." } else { "VST3 plugins are not available on Android. The puck stays in the table but is silent." });
            return;
        }
        #[allow(unreachable_code)]
        let Some(p) = self.doc.scene.puck(id).cloned() else { return };
        // load the cache the first time, pick up the running search
        if !self.st.vst_scanned && self.st.vst_job.is_none() { let l = load_cache(); if !l.is_empty() { self.st.vst_list = l; self.st.vst_scanned = true; } }
        if let Some(job) = &self.st.vst_job {
            match job.rx.try_recv() {
                Ok(list) => { pt_vst::trust::trust_scanned(list.iter().map(|i| i.path.as_path())); save_cache(&list); self.st.vst_list = list; self.st.vst_scanned = true; self.st.vst_job = None; }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(120)),
                Err(_) => self.st.vst_job = None,
            }
        }

        // ---- status and selected plugin
        let status = avst::status(id);
        match &p.vst {
            Some(v) if !v.path.is_empty() => {
                ui.label(RichText::new(&v.name).strong());
                dim(ui, &std::path::Path::new(&v.path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
                if crate::missing::is_marked(id) {
                    ui.label(RichText::new(format!("⚠ {}", tr("Die Plugin-Datei wurde auf diesem Rechner nicht gefunden. Wähle sie mit „Datei wählen …“."))).color(Color32::from_rgb(0xff, 0xc0, 0x70)));
                }
                let (t, bad) = status_text(&status);
                ui.horizontal(|ui| {
                    if matches!(status, VstStatus::Loading) { ui.spinner(); }
                    ui.label(RichText::new(t).color(if bad { Color32::from_rgb(0xff, 0x8a, 0x80) } else if matches!(status, VstStatus::Ready) { Color32::from_rgb(0x6c, 0xd0, 0x8c) } else { Color32::from_gray(170) }));
                });
                if matches!(status, VstStatus::Loading) { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
            }
            _ => { hint(ui, "Noch kein Plugin gewählt."); }
        }

        // ---- Suche
        ui.horizontal_wrapped(|ui| {
            if let Some(job) = &self.st.vst_job {
                ui.spinner();
                let (d, t) = (job.progress.done.load(Ordering::Relaxed), job.progress.total.load(Ordering::Relaxed));
                ui.label(if t > 0 { format!("{} {}/{}", tr("Suche"), d.min(t), t) } else { format!("{} …", tr("Suche")) });
                if ui.small_button(tr("Abbrechen")).clicked() { job.progress.cancel.store(true, Ordering::Relaxed); }
            } else if ui.button(if self.st.vst_scanned { tr("Neu suchen") } else { tr("Plugins suchen") }).on_hover_text(tr("Durchsucht die VST3-Ordner (Einstellungen → Pfade) in einem eigenen Prozess")).clicked() {
                let extra = self.paths.vst_search_paths();
                pt_vst::trust::set_search_roots(&extra);
                let (tx, rx) = std::sync::mpsc::channel();
                let progress = Arc::new(ScanProgress::default());
                let (pg, ctx) = (progress.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let files = pt_vst::scan::find_plugin_files(&pt_vst::scan::search_paths(&extra));
                    pg.total.store(files.len(), Ordering::Relaxed);
                    let exe = pt_vst::scan::scanner_exe();
                    let mut out = Vec::with_capacity(files.len());
                    for (i, f) in files.iter().enumerate() {
                        if pg.cancel.load(Ordering::Relaxed) { break; }
                        pg.done.store(i, Ordering::Relaxed);
                        if let Ok(mut c) = pg.current.lock() { *c = f.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(); }
                        ctx.request_repaint();
                        out.push(match &exe { Some(e) => pt_vst::scan::scan_file_subprocess(e, f, std::time::Duration::from_secs(20)), None => pt_vst::scan_file(f) });
                    }
                    pg.done.store(files.len(), Ordering::Relaxed);
                    let _ = tx.send(out);
                    ctx.request_repaint();
                });
                self.st.vst_job = Some(ScanJob { rx, progress });
            }
            if ui.button(tr("Datei wählen …")).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("VST3", &["vst3"]).pick_file() {
                    let info = match pt_vst::scan::scanner_exe() { Some(e) => pt_vst::scan::scan_file_subprocess(&e, &path, std::time::Duration::from_secs(20)), None => pt_vst::scan_file(&path) };
                    if info.classes.is_empty() { self.toast.push((info.error.unwrap_or_else(|| tr("Keine Klassen im Plugin gefunden.").into_owned()), true)); }
                    else { pt_vst::trust::trust_path(&info.path); self.st.vst_list.retain(|i| i.path != info.path); self.st.vst_list.push(info); self.st.vst_scanned = true; save_cache(&self.st.vst_list); }
                }
            }
        });
        if let Some(job) = &self.st.vst_job {
            let (d, t) = (job.progress.done.load(Ordering::Relaxed) as f32, job.progress.total.load(Ordering::Relaxed).max(1) as f32);
            ui.add(egui::ProgressBar::new((d / t).clamp(0.0, 1.0)).desired_height(8.0));
            if let Ok(c) = job.progress.current.lock() { dim(ui, &c); }
        }
        if !scanner_present() { dim(ui, &tr("Das Programm pt-vst-scan fehlt neben der App: es wird im eigenen Prozess gesucht (ein abstürzendes Plugin könnte die App mitnehmen).")); }

        // ---- selection from the list
        if self.st.vst_scanned {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.st.vst_filter).hint_text(tr("Filter")).desired_width(120.0));
                ui.checkbox(&mut self.st.vst_all, tr("Auch Effekte")).on_hover_text(tr("Nur Instrumente erzeugen Klang; Effekt-Plugins bekommen Stille am Eingang."));
            });
            let f = self.st.vst_filter.to_lowercase();
            let mut choose: Option<pt_core::VstState> = None;
            let rows: Vec<(&pt_vst::PluginInfo, &pt_vst::ClassInfo)> = self.st.vst_list.iter().flat_map(|i| i.classes.iter().map(move |c| (i, c)))
                .filter(|(_, c)| self.st.vst_all || c.kind == pt_vst::PluginKind::Instrument)
                .filter(|(_, c)| f.is_empty() || c.name.to_lowercase().contains(&f) || c.vendor.to_lowercase().contains(&f)).collect();
            egui::ScrollArea::vertical().id_salt("vstlist").max_height(150.0).auto_shrink([false, true]).show_rows(ui, 20.0, rows.len(), |ui, range| {
                for (info, c) in &rows[range] {
                    let sel = p.vst.as_ref().map(|v| v.class_id == c.class_id && v.path == info.path.to_string_lossy()).unwrap_or(false);
                    let txt = if c.vendor.is_empty() { c.name.clone() } else { format!("{} – {}", c.name, c.vendor) };
                    if ui.selectable_label(sel, txt).clicked() { choose = Some(pt_vst::state_for(info, c)); }
                }
            });
            let errs: Vec<String> = self.st.vst_list.iter().filter_map(|i| i.error.as_ref().map(|e| format!("{}: {}", i.path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), e))).collect();
            if rows.is_empty() { dim(ui, &tr("Keine Instrument-Plugins gefunden. Suchpfade stehen in Einstellungen → Pfade.")); }
            if !errs.is_empty() { ui.label(RichText::new(format!("⚠ {} {}", errs.len(), tr("Plugins nicht lesbar"))).small().color(Color32::from_rgb(0xff, 0xc0, 0x70))).on_hover_text(errs.join("\n")); }
            if let Some(st) = choose {
                let nm = st.name.clone();
                if let Some(q) = self.doc.scene.puck_mut(id) { q.vst = Some(st); for k in ["vst_a", "vst_b", "vst_c"] { q.ex.remove(k); } }
                self.st.vst_params = ParamCache::default();
                self.doc.live_structure();
                self.commit(format!("{}: {}", name_of(self.doc, id), nm));
                self.queue.push(crate::actions::Action::CheckMissing);
            }
        }

        // ---- controls, parameters, state, editor (only while the plugin is running)
        let Some(ctl) = avst::control(id) else { hint(ui, "VST3-Pucks bleiben auf diesem Gerät: Plugin und Zustand gehören nicht in exportierte Tische."); return };
        ui.separator();
        let key = p.vst.as_ref().map(|v| format!("{}#{}", v.path, v.class_id)).unwrap_or_default();
        if self.st.vst_params.puck != id || self.st.vst_params.key != key || self.st.vst_params.list.is_empty() {
            self.st.vst_params = ParamCache { puck: id, key, list: ctl.params().into_iter().filter(|x| !x.read_only).collect() };
        }
        self.vst_knob_map(ui, id, &p);
        self.vst_settings(ui, id, &p);
        self.vst_params_ui(ui, id, &ctl);
        self.vst_state_ui(ui, id, &p, &ctl);
        hint(ui, "VST3-Pucks bleiben auf diesem Gerät: Plugin und Zustand gehören nicht in exportierte Tische.");
    }

    /// "Controls a/b/c drive parameter …"
    fn vst_knob_map(&mut self, ui: &mut Ui, id: PuckId, p: &pt_core::Puck) {
        egui::CollapsingHeader::new(RichText::new(tr("Regler zuordnen")).small().strong()).id_salt(("vstmap", id)).default_open(false).show(ui, |ui| {
            let (na, nb, nc) = crate::table::fmt::names(&p.ty);
            for (k, label) in [("vst_a", na), ("vst_b", nb), ("vst_c", nc.unwrap_or_else(|| "c".into()))] {
                let cur = p.ex.get(k).and_then(|v| v.as_u64()).map(|v| v as u32);
                let cur_t = cur.and_then(|c| self.st.vst_params.list.iter().find(|x| x.id == c)).map(|x| x.title.clone()).unwrap_or_else(|| tr("– (kein Parameter)").into_owned());
                let mut pick: Option<Option<u32>> = None;
                ui.horizontal(|ui| {
                    ui.add_sized([112.0, 18.0], egui::Label::new(tr(&label)).truncate());
                    egui::ComboBox::from_id_salt((k, id)).selected_text(cur_t).width(180.0).show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_none(), tr("– (kein Parameter)")).clicked() { pick = Some(None); }
                        let list = &self.st.vst_params.list;
                        egui::ScrollArea::vertical().max_height(220.0).show_rows(ui, 20.0, list.len(), |ui, range| {
                            for pi in &list[range] { if ui.selectable_label(cur == Some(pi.id), &pi.title).clicked() { pick = Some(Some(pi.id)); } }
                        });
                    });
                });
                if let Some(v) = pick {
                    if let Some(q) = self.doc.scene.puck_mut(id) { match v { Some(pid) => { q.ex.insert(k.into(), serde_json::Value::from(pid as u64)); } None => { q.ex.remove(k); } } }
                    self.doc.live_structure();
                    self.commit(format!("{}: {}", name_of(self.doc, id), tr(&label)));
                }
            }
        });
    }

    /// output level, velocity, note length
    fn vst_settings(&mut self, ui: &mut Ui, id: PuckId, p: &pt_core::Puck) {
        use super::sample_editor::{format_unit, Unit};
        egui::CollapsingHeader::new(RichText::new(tr("Einstellungen")).small().strong()).id_salt(("vstset", id)).default_open(false).show(ui, |ui| {
            let rows: [(&str, &str, f32, f32, f32, Unit); 3] = [("vst_gain", "Verstärkung", -24.0, 12.0, 0.0, Unit::Db), ("vst_vel", "Anschlagstärke", 0.0, 1.0, 1.0, Unit::Percent), ("vst_hold", "Notenlänge", 0.05, 4.0, 0.9, Unit::Percent)];
            for (k, label, lo, hi, def, unit) in rows {
                let mut v = smp_f(p, k, def);
                let before = v;
                let txt = if k == "vst_hold" { format!("{} % {}", (v * 100.0).round(), tr("des Schritts")) } else { format_unit(v, unit) };
                if range_knob(ui, label, &mut v, lo, hi, &txt) && (v - before).abs() > 1e-6 {
                    if let Some(q) = self.doc.scene.puck_mut(id) { if (v - def).abs() < 1e-4 { q.ex.remove(k); } else { q.ex.insert(k.into(), serde_json::Value::from(v as f64)); } q.ex = catalog::clean_ex(&q.ex); }
                    self.commit_k(format!("{}: {}", name_of(self.doc, id), tr(label)), format!("vstx:{id}:{k}"));
                }
            }
        });
    }

    fn vst_params_ui(&mut self, ui: &mut Ui, id: PuckId, ctl: &Arc<dyn avst::VstControl>) {
        ui.label(RichText::new(format!("{} ({})", tr("Parameter"), self.st.vst_params.list.len())).strong());
        ui.add(egui::TextEdit::singleline(&mut self.st.vst_param_filter).hint_text(tr("Parameter suchen")).desired_width(180.0));
        let rows: Vec<VstParamInfo> = filter_params(&self.st.vst_params.list, &self.st.vst_param_filter).into_iter().cloned().collect();
        if rows.is_empty() { dim(ui, &tr("Keine Parameter.")); return; }
        let mut changed = false;
        egui::ScrollArea::vertical().id_salt(("vstparams", id)).max_height(230.0).auto_shrink([false, true]).show_rows(ui, 22.0, rows.len(), |ui, range| {
            for pi in &rows[range] {
                let mut v = ctl.param_value(pi.id) as f32;
                let txt = ctl.param_text(pi.id, v as f64);
                let txt = if pi.units.is_empty() || txt.contains(&pi.units) { txt } else { format!("{} {}", txt, pi.units) };
                ui.horizontal(|ui| {
                    ui.add_sized([112.0, 18.0], egui::Label::new(&pi.title).truncate()).on_hover_text(&pi.title);
                    let r = ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(true).custom_formatter(move |_, _| txt.clone()).custom_parser(|_| None));
                    if r.changed() { ctl.set_param(pi.id, v as f64); changed = true; }
                    r.context_menu(|ui| {
                        for (k, l) in [("vst_a", "Regler a"), ("vst_b", "Regler b"), ("vst_c", "Regler c")] {
                            if ui.button(format!("{} {}", tr(l), tr("steuert diesen Parameter"))).clicked() {
                                if let Some(q) = self.doc.scene.puck_mut(id) { q.ex.insert(k.into(), serde_json::Value::from(pi.id as u64)); }
                                self.doc.live_structure();
                                self.commit(format!("{}: {}", name_of(self.doc, id), tr(l)));
                                ui.close();
                            }
                        }
                        if ui.button(tr("Auf Standardwert")).clicked() { ctl.set_param(pi.id, pi.default_normalized); changed = true; ui.close(); }
                    });
                });
            }
        });
        // parameter changes belong to the state: mark the document as modified (without a history step)
        if changed { self.doc.dirty = true; }
    }

    fn vst_state_ui(&mut self, ui: &mut Ui, id: PuckId, p: &pt_core::Puck, ctl: &Arc<dyn avst::VstControl>) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Zustand übernehmen")).on_hover_text(tr("Schreibt den jetzigen Zustand des Plugins in den Tisch (beim Speichern geschieht das ohnehin)")).clicked() {
                if let Some(base) = p.vst.clone() {
                    match pt_vst::snapshot_state(id, &base) {
                        Ok(st) => { if let Some(q) = self.doc.scene.puck_mut(id) { q.vst = Some(st); } self.commit(format!("{}: {}", name_of(self.doc, id), tr("Plugin-Zustand"))); self.doc.live_structure(); self.toast.push((tr("Plugin-Zustand übernommen").into_owned(), false)); }
                        Err(e) => self.toast.push((e, true)),
                    }
                }
            }
            if ui.button(tr("Zustand sichern …")).on_hover_text(tr("Zustand in eine Datei schreiben")).clicked() {
                let name = format!("{}.ptvstate", crate::app::sanitize_name(&ctl.name()));
                if let Some(path) = rfd::FileDialog::new().add_filter(tr("Plugin-Zustand").into_owned(), &["ptvstate"]).set_file_name(name).save_file() {
                    match ctl.save_state().and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
                        Ok(()) => self.toast.push((format!("{}: {}", tr("Zustand gesichert"), path.display()), false)),
                        Err(e) => self.toast.push((e, true)),
                    }
                }
            }
            if ui.button(tr("Zustand laden …")).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter(tr("Plugin-Zustand").into_owned(), &["ptvstate"]).pick_file() {
                    match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| ctl.load_state(&b)) {
                        Ok(()) => {
                            if let Some(base) = p.vst.clone() { if let Ok(st) = pt_vst::snapshot_state(id, &base) { if let Some(q) = self.doc.scene.puck_mut(id) { q.vst = Some(st); } } }
                            self.st.vst_params = ParamCache::default();
                            self.commit(format!("{}: {}", name_of(self.doc, id), tr("Plugin-Zustand")));
                            self.doc.live_structure();
                            self.toast.push((tr("Zustand geladen").into_owned(), false));
                        }
                        Err(e) => self.toast.push((e, true)),
                    }
                }
            }
        });
        // Editorfenster
        ui.horizontal_wrapped(|ui| {
            let supported = editor_supported();
            let open = self.st.vst_editor_open.contains(&id);
            let can = supported && ctl.has_editor();
            let label = if open { tr("Editor schließen") } else { tr("Editor öffnen") };
            let r = ui.add_enabled(can, egui::Button::new(label));
            if r.clicked() { self.queue.push(Action::VstEditor(id, !open)); }
            if !supported { dim(ui, &tr("Editor öffnet in einem eigenen Fenster – nicht verfügbar in dieser Version")); }
            else if !ctl.has_editor() { dim(ui, &tr("Dieses Plugin hat keine eigene Oberfläche.")); }
        });
    }
}

fn smp_f(p: &pt_core::Puck, key: &str, def: f32) -> f32 { pt_audio::sampler::ex_f(p, key, def) }

#[cfg(test)]
mod tests {
    use super::*;
    fn pi(id: u32, t: &str, ro: bool) -> VstParamInfo { VstParamInfo { id, title: t.into(), units: String::new(), default_normalized: 0.5, step_count: 0, read_only: ro } }
    #[test] fn param_filter_hides_readonly_and_matches_case_insensitive() {
        let l = vec![pi(1, "Cutoff", false), pi(2, "Resonance", false), pi(3, "Meter", true)];
        assert_eq!(filter_params(&l, "").len(), 2);
        assert_eq!(filter_params(&l, "CUT").iter().map(|p| p.id).collect::<Vec<_>>(), vec![1]);
        assert!(filter_params(&l, "meter").is_empty());
    }
    #[test] fn status_texts() {
        assert!(!status_text(&VstStatus::Ready).1);
        assert!(status_text(&VstStatus::Failed("x".into())).1);
        assert!(status_text(&VstStatus::Failed("kaputt".into())).0.contains("kaputt"));
        assert!(status_text(&VstStatus::NoHost).1);
    }
    #[test] fn plugin_cache_roundtrip() {
        let dir = std::env::temp_dir().join(format!("pt-vstcache-{}", std::process::id()));
        let file = dir.join("vst-plugins.json");
        assert!(load_cache_from(&file).is_empty());
        let info = pt_vst::PluginInfo { path: "/x/a.vst3".into(), classes: vec![pt_vst::ClassInfo { name: "A".into(), vendor: "V".into(), subcategories: "Instrument".into(), kind: pt_vst::PluginKind::Instrument, class_id: "00".repeat(16), version: "1".into() }], error: None };
        save_cache_to(&file, &[info.clone()]);
        assert_eq!(load_cache_from(&file), vec![info]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
