//! Settings: audio, MIDI, paths, appearance, network (program version), saving.
use super::{dim_label, lang_name, window};
#[cfg(target_os = "android")]
use crate::android::rfd; // Android: replacement for the file dialogs (see android.rs)
use crate::app::App;
use crate::i18n::tr;
use crate::level::Level;
use crate::settings::{FollowMode, StartMode, Theme};
use egui::{Color32, Ui};

const TABS: [&str; 6] = ["Audio", "MIDI", "Pfade", "Aussehen", "Netzwerk", "Speichern"];

fn path_row(ui: &mut Ui, label: &str, value: &mut Option<String>, default: &std::path::Path) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(tr(label));
        let mut s = value.clone().unwrap_or_default();
        if ui.add(egui::TextEdit::singleline(&mut s).hint_text(default.display().to_string()).desired_width(260.0)).changed() { *value = if s.trim().is_empty() { None } else { Some(s) }; changed = true; }
        if ui.button("…").clicked() { if let Some(p) = rfd::FileDialog::new().set_directory(default).pick_folder() { *value = Some(p.to_string_lossy().to_string()); changed = true; } }
        if value.is_some() && ui.small_button("↺").on_hover_text(tr("Standard")).clicked() { *value = None; changed = true; }
    });
    changed
}

impl App {
    pub fn win_settings(&mut self, ctx: &egui::Context) {
        if !self.win.settings { return; }
        let mut open = true;
        let mut changed = false;
        let mut restart_audio = false;
        let mut appearance = false;
        window("Einstellungen").open(&mut open).default_size([560.0, (ctx.content_rect().height() - 120.0).clamp(300.0, 600.0)]).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| { for (i, t) in TABS.iter().enumerate() { if ui.selectable_label(self.dlg.settings_tab == i, tr(t)).clicked() { self.dlg.settings_tab = i; } } });
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| match self.dlg.settings_tab {
                0 => {
                    if self.dlg.devices.is_none() { self.dlg.devices = Some(pt_audio::device::list_output_devices()); }
                    let devices = self.dlg.devices.clone().unwrap_or_default();
                    let hosts = pt_audio::device::list_hosts();
                    let a = &mut self.settings.audio;
                    ui.horizontal(|ui| {
                        ui.label(tr("Audio-System"));
                        let cur = a.host.clone().unwrap_or_else(|| tr("Standard").into_owned());
                        egui::ComboBox::from_id_salt("ahost").selected_text(cur).show_ui(ui, |ui| {
                            if ui.selectable_label(a.host.is_none(), tr("Standard")).clicked() { a.host = None; a.device = None; changed = true; }
                            for h in &hosts { if ui.selectable_label(a.host.as_deref() == Some(h.as_str()), h).clicked() { a.host = Some(h.clone()); a.device = None; changed = true; } }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Ausgabegerät"));
                        let cur = a.device.clone().unwrap_or_else(|| tr("Standard").into_owned());
                        egui::ComboBox::from_id_salt("adev").width(260.0).selected_text(cur).show_ui(ui, |ui| {
                            if ui.selectable_label(a.device.is_none(), tr("Standard")).clicked() { a.device = None; changed = true; }
                            for d in devices.iter().filter(|d| a.host.as_ref().is_none_or(|h| h.eq_ignore_ascii_case(&d.host))) {
                                if ui.selectable_label(a.device.as_deref() == Some(d.name.as_str()), format!("{} ({})", d.name, d.host)).clicked() { a.device = Some(d.name.clone()); changed = true; }
                            }
                        });
                        if ui.small_button("↻").on_hover_text(tr("Geräte neu suchen")).clicked() { self.dlg.devices = None; }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Abtastrate"));
                        let rates: Vec<u32> = devices.iter().find(|d| Some(&d.name) == a.device.as_ref()).map(|d| d.sample_rates.clone()).filter(|r| !r.is_empty()).unwrap_or_else(|| vec![44100, 48000, 96000]);
                        egui::ComboBox::from_id_salt("asr").selected_text(a.sample_rate.map(|r| format!("{r} Hz")).unwrap_or_else(|| tr("Standard").into_owned())).show_ui(ui, |ui| {
                            if ui.selectable_label(a.sample_rate.is_none(), tr("Standard")).clicked() { a.sample_rate = None; changed = true; }
                            for r in rates { if ui.selectable_label(a.sample_rate == Some(r), format!("{r} Hz")).clicked() { a.sample_rate = Some(r); changed = true; } }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Puffergröße"));
                        egui::ComboBox::from_id_salt("abuf").selected_text(a.buffer.map(|b| format!("{b}")).unwrap_or_else(|| tr("Standard").into_owned())).show_ui(ui, |ui| {
                            if ui.selectable_label(a.buffer.is_none(), tr("Standard")).clicked() { a.buffer = None; changed = true; }
                            for b in [64u32, 128, 256, 512, 1024, 2048] { if ui.selectable_label(a.buffer == Some(b), format!("{b}")).clicked() { a.buffer = Some(b); changed = true; } }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Audio-Threads"));
                        let cur = self.settings.audio_threads;
                        let txt = if cur == 0 { format!("{} ({})", tr("Automatisch"), pt_audio::pool::effective_threads()) } else { format!("{cur}") };
                        egui::ComboBox::from_id_salt("athreads").selected_text(txt).show_ui(ui, |ui| {
                            if ui.selectable_label(cur == 0, tr("Automatisch")).clicked() { self.settings.audio_threads = 0; changed = true; pt_audio::pool::set_threads(0); }
                            for n in 1u32..=8 { if ui.selectable_label(cur == n, format!("{n}")).clicked() { self.settings.audio_threads = n; changed = true; pt_audio::pool::set_threads(n as usize); } }
                        }).response.on_hover_text(tr("Wie viele Prozessorkerne die Klangberechnung nutzen darf. Das Ergebnis klingt immer gleich – mehr Threads helfen nur bei großen Tischen."));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Klangqualität"));
                        let cur = self.settings.audio_quality.min(2);
                        let names = [tr("Sparsam"), tr("Ausgewogen"), tr("Hoch")];
                        egui::ComboBox::from_id_salt("aquality").selected_text(names[cur as usize].to_string()).show_ui(ui, |ui| {
                            for q in [2u8, 1, 0] {
                                if ui.selectable_label(cur == q, names[q as usize].to_string()).clicked() { self.settings.audio_quality = q; changed = true; pt_audio::dsp::set_quality(q); }
                            }
                        }).response.on_hover_text(tr("Wie aufwendig der Hall (und was auf ihm aufbaut) gerechnet wird. Hoch: volle Qualität. Ausgewogen: kaum hörbar einfacher, spürbar weniger Last – Vorgabe auf Android. Sparsam: für schwache Tablets und große Tische."));
                    });
                    ui.horizontal(|ui| {
                        if ui.button(tr("Übernehmen und Audio neu starten")).clicked() { restart_audio = true; }
                        if self.engine.running() { ui.colored_label(Color32::from_rgb(120, 220, 150), tr("läuft")); }
                    });
                    if let Some(e) = &self.engine.error { ui.colored_label(Color32::from_rgb(255, 150, 90), e); }
                    ui.separator();
                    if ui.checkbox(&mut self.settings.limiter, tr("Begrenzer am Ausgang")).changed() { changed = true; if let Some(h) = self.engine.handle() { h.set_limiter(self.settings.limiter); } }
                    ui.horizontal(|ui| {
                        ui.label(tr("Gesamtlautstärke"));
                        if ui.add(egui::Slider::new(&mut self.settings.volume, 0.0..=1.0)).changed() { changed = true; self.apply_volume(); }
                    });
                    ui.label(format!("{} {} · {} {} · {} {:.0}", tr("Aussetzer:"), self.meters.xruns, tr("Auslastung"), format!("{:.0} %", self.meters.cpu * 100.0), tr("Bilder/s:"), self.fps));
                }
                1 => {
                    let m = &mut self.settings.midi;
                    ui.horizontal(|ui| {
                        ui.label(tr("MIDI-Eingänge"));
                        if ui.small_button(tr("Neu suchen")).clicked() { ui.data_mut(|d| d.remove::<Vec<String>>(egui::Id::new("midi_ports"))); }
                    });
                    let pid = egui::Id::new("midi_ports");
                    let ports: Vec<String> = match ui.data(|d| d.get_temp::<Vec<String>>(pid)) { Some(p) => p, None => { let p = pt_audio::midi::list_inputs(); ui.data_mut(|d| d.insert_temp(pid, p.clone())); p } };
                    if ports.is_empty() { dim_label(ui, &tr("Kein MIDI-Eingang gefunden. Gerät anstecken und „Neu suchen“ wählen.")); }
                    for p in &ports {
                        let mut on = m.inputs.contains(p);
                        if ui.checkbox(&mut on, p).changed() { if on { m.inputs.push(p.clone()); } else { m.inputs.retain(|x| x != p); } changed = true; }
                    }
                    // registered devices that are currently not plugged in
                    let mut rm = None;
                    for (i, n) in m.inputs.iter().enumerate().filter(|(_, n)| !ports.contains(n)) { ui.horizontal(|ui| { ui.label(format!("{n} ({})", tr("nicht gefunden"))); if ui.small_button("✕").clicked() { rm = Some(i); } }); }
                    if let Some(i) = rm { m.inputs.remove(i); changed = true; }
                    let id = ui.make_persistent_id("midi_new");
                    let mut buf: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut buf).hint_text(tr("Gerätename")).desired_width(200.0));
                        if ui.button(tr("Hinzufügen")).clicked() && !buf.trim().is_empty() { m.inputs.push(buf.trim().to_string()); buf.clear(); changed = true; }
                    });
                    ui.data_mut(|d| d.insert_temp(id, buf));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(tr("Regler-Folge"));
                        for (v, n) in [(FollowMode::Own, "Eigene Zuweisungen"), (FollowMode::Follow, "Folgt der Auswahl"), (FollowMode::Both, "Beides")] { if ui.selectable_value(&mut m.follow_mode, v, tr(n)).changed() { changed = true; } }
                    });
                    changed |= ui.checkbox(&mut m.clock_follow, tr("MIDI-Takt folgen")).changed();
                    changed |= ui.checkbox(&mut m.clock_send, tr("MIDI-Takt senden")).changed();
                    changed |= ui.checkbox(&mut m.notes_send, tr("Noten ausgeben")).changed();
                    {
                        let oid = egui::Id::new("midi_outs");
                        let outs: Vec<String> = match ui.data(|d| d.get_temp::<Vec<String>>(oid)) { Some(p) => p, None => { let p = pt_audio::midi::list_outputs(); ui.data_mut(|d| d.insert_temp(oid, p.clone())); p } };
                        ui.horizontal(|ui| {
                            ui.label(tr("MIDI-Ausgang"));
                            let cur = m.output.clone().unwrap_or_else(|| tr("erster vorhandener").into_owned());
                            egui::ComboBox::from_id_salt("midi_out").width(220.0).selected_text(cur).show_ui(ui, |ui| {
                                if ui.selectable_label(m.output.is_none(), tr("erster vorhandener")).clicked() { m.output = None; changed = true; }
                                for o in &outs { if ui.selectable_label(m.output.as_deref() == Some(o.as_str()), o).clicked() { m.output = Some(o.clone()); changed = true; } }
                            });
                            if ui.small_button("↻").on_hover_text(tr("Neu suchen")).clicked() { ui.data_mut(|d| d.remove::<Vec<String>>(oid)); }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Tonart per Taste"));
                        let cur = match (m.key_split, m.key_channel) {
                            (Some(n), _) => format!("{} {}", tr("Tasten unter"), crate::i18n::note_label(n)),
                            (None, Some(c)) => format!("{} {}", tr("Kanal"), c + 1),
                            _ => tr("Aus").into_owned(),
                        };
                        egui::ComboBox::from_id_salt("keyzone").width(170.0).selected_text(cur).show_ui(ui, |ui| {
                            if ui.selectable_label(m.key_split.is_none() && m.key_channel.is_none(), tr("Aus")).clicked() { m.key_split = None; m.key_channel = None; changed = true; }
                            for n in [36u8, 48, 60, 72] { if ui.selectable_label(m.key_split == Some(n), format!("{} {}", tr("Tasten unter"), crate::i18n::note_label(n))).clicked() { m.key_split = Some(n); m.key_channel = None; changed = true; } }
                            for c in 0..16u8 { if ui.selectable_label(m.key_split.is_none() && m.key_channel == Some(c), format!("{} {}", tr("Kanal"), c + 1)).clicked() { m.key_channel = Some(c); m.key_split = None; changed = true; } }
                        });
                    });
                    if m.key_split.is_some() || m.key_channel.is_some() { changed |= ui.checkbox(&mut m.key_at_bar, tr("Tonart erst am nächsten Taktanfang wechseln")).changed(); }
                    changed |= ui.checkbox(&mut m.program_change_scenes, tr("Programmwechsel ruft Szenen ab")).changed();
                    if crate::i18n::key_hints() { changed |= ui.checkbox(&mut m.computer_piano, tr("Computer-Klavier")).changed(); }
                    ui.horizontal(|ui| { ui.label(tr("Tonhöhenrad-Bereich")); changed |= ui.add(egui::DragValue::new(&mut m.bend_range).range(1..=48).suffix(tr(" Halbtöne"))).changed(); });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("MPE"));
                        for (v, n) in [(crate::settings::MpeSetting::Auto, "Automatisch"), (crate::settings::MpeSetting::On, "An"), (crate::settings::MpeSetting::Off, "Aus")] { changed |= ui.selectable_value(&mut m.mpe, v, tr(n)).changed(); }
                    }).response.on_hover_text(tr("Automatisch: MPE gilt, sobald der Controller es einschaltet. An: immer (Master-Kanal 1, Mitglieder 2–15). Aus: Bend, Druck und Slide gelten je Kanal."));
                    dim_label(ui, &tr("Das Tonhöhenrad biegt die Töne der melodischen Quellen, Samples und Granular um diesen Bereich (Drums nicht). MPE-Controller werden erkannt: Bend, Druck und Slide gelten je Note (Bereich ±48 Halbtöne bzw. wie vom Controller gemeldet), der Master-Kanal nutzt diesen Bereich."));
                    dim_label(ui, &tr("Zuweisungen für Regler und Tasten findest du in der Seitenleiste unter „MIDI“."));
                }
                2 => {
                    let p = &mut self.settings.paths;
                    let (t, s, e) = (p.tables_dir(), p.samples_dir(), p.exports_dir());
                    changed |= path_row(ui, "Tische", &mut p.tables, &t);
                    changed |= path_row(ui, "Samples", &mut p.samples, &s);
                    changed |= path_row(ui, "Exporte", &mut p.exports, &e);
                    ui.separator();
                    ui.label(tr("VST3-Suchordner (zusätzlich zu den üblichen)"));
                    let mut rm = None;
                    for (i, d) in p.vst.iter().enumerate() { ui.horizontal(|ui| { ui.label(d); if ui.small_button("✕").clicked() { rm = Some(i); } }); }
                    if let Some(i) = rm { p.vst.remove(i); changed = true; self.insp.vst_scanned = false; }
                    if ui.button(tr("Ordner hinzufügen …")).clicked() { if let Some(d) = rfd::FileDialog::new().pick_folder() { p.vst.push(d.to_string_lossy().to_string()); changed = true; self.insp.vst_scanned = false; } }
                    dim_label(ui, &tr("Die Plugin-Liste wird im Inspector eines VST-Pucks neu gesucht."));
                }
                3 => {
                    ui.horizontal(|ui| {
                        ui.label(tr("Sprache"));
                        let cur = self.settings.language.clone();
                        egui::ComboBox::from_id_salt("slang").selected_text(lang_name(&cur)).show_ui(ui, |ui| {
                            if ui.selectable_label(cur == "auto", tr("Automatisch")).clicked() { self.settings.language = "auto".into(); changed = true; appearance = true; }
                            for l in crate::i18n::LANGS { if ui.selectable_label(cur == l.code, l.name).clicked() { self.settings.language = l.code.into(); changed = true; appearance = true; } }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Farbschema"));
                        for (t, n) in [(Theme::Dark, "Dunkel"), (Theme::Light, "Hell")] { if ui.selectable_value(&mut self.settings.theme, t, tr(n)).changed() { changed = true; appearance = true; } }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Oberflächen-Größe"));
                        let r = ui.add(egui::Slider::new(&mut self.settings.ui_scale, 0.6..=2.5).fixed_decimals(2));
                        if r.drag_stopped() || (r.changed() && !r.dragged()) { changed = true; appearance = true; }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Ansicht"));
                        for l in Level::ALL { if ui.selectable_label(self.settings.level == l, l.name()).on_hover_text(l.desc()).clicked() { self.queue.push(crate::actions::Action::SetLevel(l)); } }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Beim Start"));
                        for (m, n) in [(StartMode::Window, "Fenster"), (StartMode::Maximized, "Maximiert"), (StartMode::Fullscreen, "Vollbild")] { changed |= ui.selectable_value(&mut self.settings.start_mode, m, tr(n)).changed(); }
                    });
                    changed |= ui.checkbox(&mut self.settings.help_texts, tr("Hilfetexte beim Überfahren zeigen")).changed();
                    changed |= ui.checkbox(&mut self.settings.show_overlay, tr("Hinweise auf dem Tisch zeigen")).changed();
                    changed |= ui.checkbox(&mut self.settings.single_instance, tr("Nur ein Fenster (Dateien öffnen im laufenden Patchtable)")).on_hover_text(tr("Gilt ab dem nächsten Start.")).changed();
                    #[cfg(not(target_os = "android"))]
                    { if crate::assoc::supported() {
                        use crate::assoc::{AssocError, Status};
                        ui.separator();
                        ui.label(tr("Verknüpfung mit dem System (freiwillig)"));
                        dim_label(ui, &tr("Patchtable bleibt eine einzelne Datei ohne Installation. Mit der Verknüpfung öffnet ein Doppelklick auf .ptbl-Dateien dieses Programm. Sie gilt nur für dein Benutzerprofil und lässt sich jederzeit wieder entfernen."));
                        let st = crate::assoc::cached_status();
                        match &st {
                            Status::Linked => { ui.label(tr("Eingerichtet für diese Datei.")); }
                            Status::OtherLocation(p) => { ui.label(format!("{} {p}", tr("Eingerichtet, zeigt aber auf eine andere Datei:"))); }
                            _ => { ui.label(tr("Nicht eingerichtet.")); }
                        }
                        let fail = |e: AssocError| -> String {
                            let why = match e {
                                AssocError::UnsafePath => tr("Der Pfad der Programmdatei enthält Zeichen, die dafür nicht erlaubt sind. Verschiebe die Datei in einen einfacheren Ordner.").into_owned(),
                                AssocError::NoExe => tr("Der Pfad der Programmdatei ist nicht bekannt.").into_owned(),
                                AssocError::Unsupported => tr("Auf diesem System nicht möglich.").into_owned(),
                                AssocError::System(s) => s,
                            };
                            format!("{}: {why}", tr("Verknüpfung nicht möglich"))
                        };
                        ui.horizontal(|ui| {
                            let label = match &st { Status::Linked => tr("Neu einrichten"), Status::OtherLocation(_) => tr("Auf diese Datei umstellen"), _ => tr("Mit dem System verknüpfen") };
                            if ui.button(label).clicked() {
                                match crate::assoc::link() { Ok(()) => self.info(tr("Verknüpfung eingerichtet.").into_owned()), Err(e) => self.error(fail(e)) }
                            }
                            if !matches!(st, Status::NotLinked) && ui.button(tr("Verknüpfung entfernen")).clicked() {
                                match crate::assoc::unlink() { Ok(()) => self.info(tr("Verknüpfung entfernt.").into_owned()), Err(e) => self.error(fail(e)) }
                            }
                        });
                    } }
                    #[cfg(not(target_os = "android"))]
                    { changed |= ui.checkbox(&mut self.settings.system_frame, tr("Rahmen des Betriebssystems verwenden (statt eigener Titelleiste)")).on_hover_text(tr("Gilt ab dem nächsten Start.")).changed(); }
                    changed |= ui.checkbox(&mut self.settings.reduced_motion, tr("Weniger Bewegung (keine Flüge und Blitze)")).changed();
                    ui.separator();
                    ui.label(tr("Barrierefreiheit: Alle Bedienelemente sind per Tastatur erreichbar und für Bildschirmleser beschriftet. Die Größe ändert auch Schrift und Symbole."));
                }
                4 => self.ui_network_tab(ui, &mut changed),
                _ => {
                    let s = &mut self.settings.saving;
                    changed |= ui.checkbox(&mut s.recovery, tr("Wiederherstellung nach Absturz")).changed();
                    changed |= ui.checkbox(&mut s.autosave, tr("Automatisch Wiederherstellungspunkte anlegen")).changed();
                    ui.horizontal(|ui| { ui.label(tr("Abstand (Sekunden)")); changed |= ui.add(egui::DragValue::new(&mut s.autosave_secs).range(10..=3600)).changed(); });
                    ui.horizontal(|ui| { ui.label(tr("Punkte behalten")); changed |= ui.add(egui::DragValue::new(&mut s.max_recovery_points).range(1..=200)).changed(); });
                    changed |= ui.checkbox(&mut s.scene_in_recording, tr("Szene in Aufnahmen einbetten (WAV-Block „sona“)")).changed();
                    changed |= ui.checkbox(&mut s.autosave_to_file, tr("Autospeichern schreibt in die Datei selbst (wenn der Tisch eine hat)")).changed();
                    changed |= ui.checkbox(&mut s.backup_on_save, tr("Beim Speichern eine Sicherungskopie (.bak) anlegen")).changed();
                    ui.separator();
                    dim_label(ui, &format!("{}: {}", tr("Einstellungen"), crate::settings::Settings::file_path().display()));
                    dim_label(ui, &format!("{}: {}", tr("Daten"), crate::settings::Settings::data_dir().display()));
                }
            });
        });
        if !open { self.win.settings = false; }
        if changed { self.settings.sanitize(); self.settings_dirty = true; self.recovery.keep = self.settings.saving.max_recovery_points as usize; }
        if appearance { self.apply_pending_appearance = true; }
        if restart_audio { self.restart_audio(); }
    }
}
