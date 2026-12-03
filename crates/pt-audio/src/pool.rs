//! Compute pool for the audio engine (multi-core operation).
//!
//! The audio thread splits a block into independent work packets (the sound sources/effects of one level of the graph) and
//! has **all** threads work through them: the audio thread itself and the worker threads of this pool. The pool is
//! built for real time:
//! - no memory is allocated on the audio thread, no lock is held (atomics only),
//! - packets are distributed via a counter (whoever finishes takes the next one); the audio thread computes too and waits
//!   briefly at the end until the last packet is done,
//! - after a job, workers spin briefly while idle (so they stay awake for the next block of the same callback round)
//!   and then sleep; the audio thread wakes them only when needed,
//! - if there are no workers, the pool is busy (second caller), or there is only one packet, the caller does everything alone.
//!
//! The result does **not** depend on which thread computes which packet (each packet has its own state), so the
//! offline output stays bit-identical.
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{JoinHandle, Thread};

/// Upper limit of workers (in addition to the audio thread)
pub const MAX_WORKERS: usize = 15;
/// Idle spins before a worker sleeps (roughly 20–60 µs)
const SPIN: u32 = 6000;
const MASK: u64 = 0xFFFF_FFFF;

type Job<'a> = &'a (dyn Fn(usize) + Sync + 'a);

struct Inner {
    /// (job number << 32) | next free packet index
    state: AtomicU64,
    count: AtomicUsize,
    /// Pointer to the `Job` reference on the caller's stack (valid while `remaining > 0`)
    job: AtomicPtr<()>,
    remaining: AtomicUsize,
    /// This many workers (index < active) take part
    active: AtomicUsize,
    sleeping: Vec<AtomicBool>,
    handles: Mutex<Vec<Thread>>,
    stop: AtomicBool,
    /// Only one caller at a time; a second one computes alone
    busy: AtomicBool,
}

pub struct Pool {
    inner: Arc<Inner>,
    threads: Vec<JoinHandle<()>>,
}

impl Inner {
    #[inline]
    fn claim(&self, gen: u64) -> Option<usize> {
        loop {
            let cur = self.state.load(Acquire);
            if cur >> 32 != gen { return None; }
            let idx = (cur & MASK) as usize;
            if idx >= self.count.load(Acquire) { return None; }
            if self.state.compare_exchange_weak(cur, cur + 1, AcqRel, Relaxed).is_ok() { return Some(idx); }
        }
    }
    /// Work through the packets of a job number until none is free
    #[inline]
    fn work(&self, gen: u64) {
        while let Some(i) = self.claim(gen) {
            // SAFETY: `job` points to a `Job` reference on the stack of the caller of `run`; the caller only returns
            // once `remaining == 0` (all successfully claimed packets are done).
            let f: Job = unsafe { *(self.job.load(Acquire) as *const Job) };
            f(i);
            self.remaining.fetch_sub(1, AcqRel);
        }
    }
}

impl Pool {
    /// Pool with `workers` worker threads (in addition to the caller)
    pub fn new(workers: usize) -> Pool {
        let workers = workers.min(MAX_WORKERS);
        let inner = Arc::new(Inner {
            state: AtomicU64::new(0), count: AtomicUsize::new(0), job: AtomicPtr::new(std::ptr::null_mut()), remaining: AtomicUsize::new(0),
            active: AtomicUsize::new(workers), sleeping: (0..workers).map(|_| AtomicBool::new(false)).collect(), handles: Mutex::new(Vec::new()),
            stop: AtomicBool::new(false), busy: AtomicBool::new(false),
        });
        let mut threads = Vec::new();
        for idx in 0..workers {
            let inn = inner.clone();
            let h = std::thread::Builder::new().name(format!("pt-audio-{idx}")).spawn(move || worker(inn, idx));
            if let Ok(h) = h { inner.handles.lock().unwrap().push(h.thread().clone()); threads.push(h); }
        }
        // If a thread failed to start: count only the running ones
        inner.active.store(threads.len(), Relaxed);
        Pool { inner, threads }
    }

    /// Number of worker threads
    pub fn workers(&self) -> usize { self.threads.len() }
    /// How many workers may take part (0 = everything in the caller)
    pub fn set_active(&self, n: usize) {
        self.inner.active.store(n.min(self.threads.len()), Relaxed);
        // Immediately wake workers that sleep long as "not participating" so they notice the new number
        if let Ok(h) = self.inner.handles.lock() { for t in h.iter() { t.unpark(); } }
    }
    pub fn active(&self) -> usize { self.inner.active.load(Relaxed) }

    /// Run `f(0..count)` on the caller and workers. Returns when all calls are done.
    /// No allocation, no lock. If the pool is busy or there are no workers, everything runs in the caller.
    pub fn run(&self, count: usize, f: &(dyn Fn(usize) + Sync)) {
        let inn = &*self.inner;
        let active = inn.active.load(Relaxed);
        if count < 2 || active == 0 || inn.busy.compare_exchange(false, true, Acquire, Relaxed).is_err() {
            for i in 0..count { f(i); }
            return;
        }
        RUNS.fetch_add(1, Relaxed);
        let job: Job = f;
        let gen = (inn.state.load(Relaxed) >> 32) + 1;
        // 1. "close" the new job number (index at the stop): lagging workers of the old job fail the comparison
        inn.state.store((gen << 32) | MASK, SeqCst);
        // 2. register the job
        inn.job.store(&job as *const Job as *mut (), Release);
        inn.count.store(count, Release);
        inn.remaining.store(count, Release);
        // 3. open: from now on packets may be claimed
        inn.state.store(gen << 32, SeqCst);
        // Wake sleeping workers
        if let Ok(h) = inn.handles.try_lock() {
            for i in 0..active.min(h.len()) { if inn.sleeping[i].load(SeqCst) { h[i].unpark(); } }
        }
        inn.work(gen);
        while inn.remaining.load(Acquire) != 0 { std::hint::spin_loop(); }
        inn.busy.store(false, Release);
    }
}

fn worker(inn: Arc<Inner>, idx: usize) {
    crate::dsp::enable_ftz();
    raise_priority();
    let mut idle = 0u32;
    loop {
        if inn.stop.load(Relaxed) { break; }
        // Not participating (too few threads configured, e.g. Android): sleep long, without spinning and without waking every 2 ms;
        // `set_active` and `Drop` wake them up
        if idx >= inn.active.load(Relaxed) {
            inn.sleeping[idx].store(true, SeqCst);
            if idx >= inn.active.load(SeqCst) && !inn.stop.load(Relaxed) { std::thread::park_timeout(std::time::Duration::from_millis(250)); }
            inn.sleeping[idx].store(false, SeqCst);
            idle = 0;
            continue;
        }
        if idx < inn.active.load(Relaxed) {
            let gen = inn.state.load(Acquire) >> 32;
            if gen != 0 {
                let mut did = false;
                while let Some(i) = inn.claim(gen) {
                    // SAFETY: as in `Inner::work`
                    let f: Job = unsafe { *(inn.job.load(Acquire) as *const Job) };
                    f(i);
                    inn.remaining.fetch_sub(1, AcqRel);
                    did = true;
                }
                if did { idle = 0; continue; }
            }
        }
        idle += 1;
        if idle < SPIN { std::hint::spin_loop(); continue; }
        // sleep; first report "sleeping", then look once more (no lost wake-up)
        inn.sleeping[idx].store(true, SeqCst);
        let cur = inn.state.load(SeqCst);
        let open = (cur & MASK) < inn.count.load(SeqCst) as u64;
        if !open && !inn.stop.load(Relaxed) { std::thread::park_timeout(std::time::Duration::from_millis(2)); }
        inn.sleeping[idx].store(false, SeqCst);
        idle = SPIN / 2;
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.inner.stop.store(true, Relaxed);
        if let Ok(h) = self.inner.handles.lock() { for t in h.iter() { t.unpark(); } }
        for t in self.threads.drain(..) { let _ = t.join(); }
    }
}

/// Worker threads with high priority (Windows: also registered with the MMCSS "Pro Audio" service); errors are ignored
fn raise_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{AvSetMmThreadCharacteristicsW, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
        let task: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
        let mut index = 0u32;
        let h = AvSetMmThreadCharacteristicsW(task.as_ptr(), &mut index);
        if h.is_null() { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST); }
    }
}

// ------------------------------------------------------------------------------------------------ global pool

static GLOBAL: OnceLock<Pool> = OnceLock::new();
/// Counter: how often a job was actually distributed across several threads (diagnostics, tests)
static RUNS: AtomicU64 = AtomicU64::new(0);
pub fn parallel_runs() -> u64 { RUNS.load(Relaxed) }
/// Desired total number of compute threads (including the audio thread); 0 = automatic
static WANT: AtomicUsize = AtomicUsize::new(0);

fn cores() -> usize { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) }

/// Automatic thread count: all cores, at most 8 (more bring hardly anything at block sizes like these).
/// Android: 1 – the tablets have big and little cores (big.LITTLE); if the audio thread waits for a packet sitting on a
/// little core and workers spin while idle, that costs more than it gains (measurement: even on desktop, 2–4
/// threads bring hardly anything with typical tables). Anyone with a very large table sets the number by hand in the settings.
pub fn auto_threads() -> usize { if cfg!(target_os = "android") { 1 } else { cores().clamp(1, 8) } }

/// Set the total number of compute threads (1 = one core, 0 = automatic). Takes effect immediately in the next block.
pub fn set_threads(total: usize) {
    WANT.store(total, Relaxed);
    if let Some(p) = GLOBAL.get() { p.set_active(effective(total).saturating_sub(1)); }
}
/// Configured number (0 = automatic)
pub fn threads_setting() -> usize { WANT.load(Relaxed) }
/// Effective total number of compute threads
pub fn effective_threads() -> usize { effective(WANT.load(Relaxed)) }
fn effective(total: usize) -> usize { if total == 0 { auto_threads() } else { total.clamp(1, MAX_WORKERS + 1).min(cores().max(1) + 4) } }

/// The shared pool (created on first use – don't call from the audio thread, call `prepare` beforehand instead)
pub fn global() -> &'static Pool {
    GLOBAL.get_or_init(|| {
        let want = effective(WANT.load(Relaxed));
        // Create workers for the largest possible setting (switching without new threads); sleeping costs nothing
        let p = Pool::new((cores().max(want)).clamp(1, MAX_WORKERS + 1) - 1);
        p.set_active(want.saturating_sub(1));
        p
    })
}
/// Create the pool (from the UI thread or when opening the device) so the audio thread never starts threads
pub fn prepare() { let _ = global(); }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn runs_every_item_exactly_once() {
        let p = Pool::new(3);
        for round in 0..300 {
            let n = 1 + round % 23;
            let hits: Vec<AtomicU32> = (0..n).map(|_| AtomicU32::new(0)).collect();
            p.run(n, &|i| { hits[i].fetch_add(1, Relaxed); });
            assert!(hits.iter().all(|h| h.load(Relaxed) == 1), "Runde {round}");
        }
    }
    #[test]
    fn busy_pool_falls_back_and_zero_active_works() {
        let p = Pool::new(2);
        p.set_active(0);
        let sum = AtomicUsize::new(0);
        p.run(10, &|i| { sum.fetch_add(i, Relaxed); });
        assert_eq!(sum.load(Relaxed), 45);
        p.set_active(2);
        let sum = AtomicUsize::new(0);
        // nested call (pool busy): runs in the caller
        p.run(4, &|_| { p.run(3, &|j| { sum.fetch_add(j, Relaxed); }); });
        assert_eq!(sum.load(Relaxed), 12);
    }
    #[test]
    fn workers_sleep_and_wake_again() {
        let p = Pool::new(2);
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(30)); // workers sleep
            let sum = AtomicUsize::new(0);
            p.run(8, &|i| { std::thread::sleep(std::time::Duration::from_micros(200)); sum.fetch_add(i, Relaxed); });
            assert_eq!(sum.load(Relaxed), 28);
        }
    }
    #[test]
    fn work_is_actually_shared() {
        if cores() < 2 { return; }
        let p = Pool::new(2);
        let ids = Mutex::new(std::collections::HashSet::new());
        for _ in 0..50 {
            p.run(8, &|_| { ids.lock().unwrap().insert(std::thread::current().id()); std::thread::sleep(std::time::Duration::from_micros(300)); });
        }
        assert!(ids.lock().unwrap().len() >= 2, "mehr als ein Thread muss mitrechnen");
    }
}
