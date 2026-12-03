//! Background jobs of the UI: calls run in their own thread (`Jobs::spawn`) so the UI never waits;
//! the results (`JobResult`) come back through a channel and are collected in `App::poll_jobs`.
//! There are only a few: update check/installation (GitHub) and export.
use std::sync::mpsc::{channel, Receiver, Sender};

pub type Res<T> = Result<T, String>;

/// New program version available for download
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UpdateNotice {
    pub version: String,
    pub notes: String,
    pub required: bool,
    /// The app can replace itself: single executable present, key registered, folder writable
    pub self_update: bool,
}

/// Result of a background job
pub enum JobResult {
    Export(Res<String>),
    Update(Res<Option<UpdateNotice>>),
    Installed(Res<crate::selfupdate::Installed>),
}

/// Starts jobs in the background and collects results
pub struct Jobs {
    tx: Sender<JobResult>,
    rx: Receiver<JobResult>,
    pub busy: u32,
    ctx: Option<egui::Context>,
}
impl Default for Jobs { fn default() -> Self { Self::new() } }
impl Jobs {
    pub fn new() -> Self { let (tx, rx) = channel(); Jobs { tx, rx, busy: 0, ctx: None } }
    pub fn set_ctx(&mut self, ctx: egui::Context) { self.ctx = Some(ctx); }
    pub fn spawn(&mut self, f: impl FnOnce() -> JobResult + Send + 'static) {
        self.busy += 1;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = f();
            let _ = tx.send(r);
            if let Some(c) = ctx { c.request_repaint(); }
        });
    }
    pub fn poll(&mut self) -> Vec<JobResult> {
        let mut v = vec![];
        while let Ok(r) = self.rx.try_recv() { self.busy = self.busy.saturating_sub(1); v.push(r); }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn jobs_deliver_results() {
        let mut j = Jobs::new();
        j.spawn(|| JobResult::Export(Ok("fertig".into())));
        let t = std::time::Instant::now();
        loop {
            let r = j.poll();
            if let Some(JobResult::Export(Ok(m))) = r.into_iter().next() { assert_eq!(m, "fertig"); break; }
            assert!(t.elapsed().as_secs() < 5);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(j.busy, 0);
    }
}
