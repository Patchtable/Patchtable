//! Lessons: chapter list, running lesson with steps, goals and quiz.
use super::{dim, hint};
use crate::app::App;
use crate::i18n::tr;
use crate::lessons::{loc, GState};
use egui::{Color32, RichText, Ui};

impl App {
    pub fn ui_lessons(&mut self, ui: &mut Ui) {
        ui.heading(tr("Lektionen"));
        let lang = self.lang();
        if let Some(id) = self.runner.active.clone() {
            let Some(lesson) = self.lib.lessons.get(&id).cloned() else { self.runner.stop(); return };
            ui.horizontal(|ui| {
                ui.label(RichText::new(loc(&lesson.title, lang)).strong().size(16.0));
                if ui.small_button(tr("Beenden")).clicked() { self.runner.stop(); }
            });
            let intro = loc(&lesson.intro, lang);
            if !intro.is_empty() { ui.label(intro); }
            ui.separator();
            let n = lesson.steps.len();
            let step = self.runner.step.min(n.saturating_sub(1));
            if let Some(st) = lesson.steps.get(step) {
                ui.label(RichText::new(format!("{} {}/{}", tr("Schritt"), step + 1, n)).small().color(Color32::from_gray(150)));
                ui.label(loc(&st.text, lang));
                if let Some(h) = &st.hint { if self.runner.show_hint { dim(ui, loc(h, lang)); } else if ui.small_button(tr("Tipp")).clicked() { self.runner.show_hint = true; } }
            }
            ui.separator();
            for (i, g) in lesson.goals.iter().enumerate() {
                let r = self.runner.results.get(i);
                let (mark, col) = match r.map(|r| &r.state) { Some(GState::Done) => ("✔", Color32::from_rgb(110, 220, 140)), Some(GState::Unknown) => ("?", Color32::from_rgb(255, 190, 90)), _ => ("○", Color32::from_gray(160)) };
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(col, mark);
                    ui.label(loc(&g.text, lang));
                    if let Some(r) = r { if let (Some(h), Some(nd)) = (r.have, r.need) { if r.state == GState::Open && nd > 1.0 { dim(ui, &format!("{}/{}", h.round(), nd.round())); } } }
                });
            }
            ui.horizontal(|ui| {
                if step > 0 && ui.button(tr("Zurück")).clicked() { self.runner.step = step - 1; self.runner.show_hint = false; }
                let done = self.runner.step_done(&lesson);
                if step + 1 < n && ui.add_enabled(done, egui::Button::new(tr("Weiter"))).on_disabled_hover_text(tr("Erst die Ziele dieses Schritts erledigen")).clicked() { self.runner.step = step + 1; self.runner.show_hint = false; }
            });
            if !lesson.quiz.is_empty() {
                ui.separator();
                ui.label(RichText::new(tr("Quiz")).strong());
                if self.runner.quiz_answers.len() < lesson.quiz.len() { self.runner.quiz_answers.resize(lesson.quiz.len(), None); }
                for (qi, q) in lesson.quiz.iter().enumerate() {
                    ui.label(loc(&q.q, lang));
                    for (oi, o) in q.options.iter().enumerate() {
                        let sel = self.runner.quiz_answers[qi] == Some(oi);
                        if ui.selectable_label(sel, loc(o, lang)).clicked() { self.runner.quiz_answers[qi] = Some(oi); }
                    }
                    if let Some(a) = self.runner.quiz_answers[qi] { if a == q.correct { ui.colored_label(Color32::from_rgb(110, 220, 140), tr("Richtig")); } else { ui.colored_label(Color32::from_rgb(255, 130, 130), tr("Noch nicht ganz – versuch es nochmal")); } }
                }
            }
            if self.runner.finished { ui.separator(); ui.colored_label(Color32::from_rgb(110, 220, 140), tr("Lektion geschafft!")); if let Some(next) = self.lib.next_open(&self.progress).map(|l| l.id.clone()) { if ui.button(tr("Nächste Lektion")).clicked() { self.start_lesson(&next); } } }
            return;
        }
        let ((done_req, total_req), (done_opt, total_opt)) = self.lib.counts(&self.progress);
        ui.label(format!("{} / {} {}", done_req, total_req, tr("geschafft")));
        if total_opt > 0 { hint(ui, &format!("{}: {} / {}", tr("Optional (Sampler, VST, MIDI)"), done_opt, total_opt)); }
        if let Some(next) = self.lib.next_open(&self.progress).map(|l| (l.id.clone(), loc(&l.title, lang).to_string())) {
            if ui.button(format!("{}: {}", tr("Weiter mit"), next.1)).clicked() { self.start_lesson(&next.0); }
        }
        ui.separator();
        let cur = self.lib.curriculum.clone();
        if cur.levels.is_empty() { hint(ui, "Keine Lektionen gefunden."); }
        let mut start = None;
        for lv in &cur.levels {
            ui.collapsing(RichText::new(loc(&lv.title, lang)).strong(), |ui| {
                for ch in &lv.chapters {
                    let title = if ch.optional { format!("{} ({})", loc(&ch.title, lang), tr("optional")) } else { loc(&ch.title, lang).to_string() };
                    ui.label(RichText::new(title).color(Color32::from_gray(190)));
                    for id in &ch.lessons {
                        let Some(l) = self.lib.lessons.get(id) else { continue };
                        let done = self.progress.is_done(id);
                        ui.horizontal(|ui| {
                            ui.label(if done { "✔" } else { "○" });
                            if ui.link(loc(&l.title, lang)).clicked() { start = Some(id.clone()); }
                        });
                    }
                }
            });
        }
        if let Some(id) = start { self.start_lesson(&id); }
        ui.separator();
        if ui.button(tr("Abzeichen")).clicked() { self.win.achievements = true; }
    }
}
