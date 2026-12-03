//! COM objects of the host that VST3 plugins expect from us: `IHostApplication`, `IComponentHandler`, `IEventList`,
//! `IParameterChanges`/`IParamValueQueue`, `IBStream` (memory) and `IPlugFrame`.
//! All objects are created once; the audio thread only fills them (no memory allocation).
use crate::util::copy_wstr;
use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use std::cell::{Cell, RefCell, UnsafeCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;
use vst3::{Class, ComWrapper};

/// data shared between plugin UI, control side and audio side
pub struct Shared {
    /// parameter changes (id, normalised) to the audio thread
    pub tx: Sender<(u32, f64)>,
    pub rx: Receiver<(u32, f64)>,
    /// size request of the editor
    pub resize: Mutex<Option<(u32, u32)>>,
    /// the plugin's `restartComponent` flags (e.g. latency change); for later evaluation
    pub restart_flags: AtomicI32,
}
impl Shared {
    pub fn new() -> Arc<Shared> {
        let (tx, rx) = crossbeam_channel::bounded(2048);
        Arc::new(Shared { tx, rx, resize: Mutex::new(None), restart_flags: AtomicI32::new(0) })
    }
}

// ------------------------------------------------------------------------------------------------ IHostApplication
pub struct HostApp;
impl Class for HostApp { type Interfaces = (IHostApplication,); }
impl IHostApplicationTrait for HostApp {
    unsafe fn getName(&self, name: *mut String128) -> tresult {
        if name.is_null() { return kInvalidArgument; }
        copy_wstr("Patchtable", &mut *name);
        kResultOk
    }
    // we do not offer IMessage/IAttributeList; plugins then fall back to the state path
    unsafe fn createInstance(&self, _cid: *mut TUID, _iid: *mut TUID, obj: *mut *mut c_void) -> tresult {
        if !obj.is_null() { *obj = std::ptr::null_mut(); }
        kNotImplemented
    }
}

// ------------------------------------------------------------------------------------------------ IComponentHandler
pub struct Handler { pub shared: Arc<Shared> }
impl Class for Handler { type Interfaces = (IComponentHandler,); }
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, _id: ParamID) -> tresult { kResultOk }
    unsafe fn performEdit(&self, id: ParamID, value: ParamValue) -> tresult {
        // edit in the plugin UI → forwarded to the processor as a parameter change
        let _ = self.shared.tx.try_send((id, value));
        kResultOk
    }
    unsafe fn endEdit(&self, _id: ParamID) -> tresult { kResultOk }
    unsafe fn restartComponent(&self, flags: int32) -> tresult {
        self.shared.restart_flags.fetch_or(flags, Ordering::Relaxed);
        kResultOk
    }
}

// ------------------------------------------------------------------------------------------------ IBStream
/// maximum length of a host stream (E-15): a plugin must never request terabytes via `seek` + `write`
pub const MAX_STREAM: usize = 64 << 20;
/// target of a `seek`; `None` on overflow, negative, above `MAX_STREAM` or unknown mode
pub fn seek_target(len: usize, cur: usize, pos: i64, mode: i32) -> Option<usize> {
    let base: i64 = match mode { 0 => 0, 1 => i64::try_from(cur).ok()?, 2 => i64::try_from(len).ok()?, _ => return None };
    usize::try_from(base.checked_add(pos)?).ok().filter(|&t| t <= MAX_STREAM)
}
/// end of a write; `None` on overflow or above `MAX_STREAM`
pub fn write_end(pos: usize, n: usize) -> Option<usize> { pos.checked_add(n).filter(|&e| e <= MAX_STREAM) }

pub struct MemStream { data: RefCell<Vec<u8>>, pos: Cell<usize> }
impl Class for MemStream { type Interfaces = (IBStream,); }
impl MemStream {
    pub fn empty() -> MemStream { MemStream { data: RefCell::new(Vec::new()), pos: Cell::new(0) } }
    pub fn from_bytes(b: &[u8]) -> MemStream { MemStream { data: RefCell::new(b.to_vec()), pos: Cell::new(0) } }
    pub fn bytes(&self) -> Vec<u8> { self.data.borrow().clone() }
}
impl IBStreamTrait for MemStream {
    unsafe fn read(&self, buffer: *mut c_void, num_bytes: int32, num_read: *mut int32) -> tresult {
        if buffer.is_null() || num_bytes < 0 { return kInvalidArgument; }
        let d = self.data.borrow();
        let pos = self.pos.get().min(d.len());
        let n = (num_bytes as usize).min(d.len() - pos);
        std::ptr::copy_nonoverlapping(d.as_ptr().add(pos), buffer as *mut u8, n);
        self.pos.set(pos + n);
        if !num_read.is_null() { *num_read = n as int32; }
        kResultOk
    }
    unsafe fn write(&self, buffer: *mut c_void, num_bytes: int32, num_written: *mut int32) -> tresult {
        if buffer.is_null() || num_bytes < 0 { return kInvalidArgument; }
        let mut d = self.data.borrow_mut();
        let pos = self.pos.get();
        let n = num_bytes as usize;
        let Some(end) = write_end(pos, n) else { return kInvalidArgument };
        if d.len() < end { d.resize(end, 0); }
        std::ptr::copy_nonoverlapping(buffer as *const u8, d.as_mut_ptr().add(pos), n);
        self.pos.set(pos + n);
        if !num_written.is_null() { *num_written = n as int32; }
        kResultOk
    }
    unsafe fn seek(&self, pos: int64, mode: int32, result: *mut int64) -> tresult {
        let len = self.data.borrow().len();
        // kIBSeekSet (0) / kIBSeekCur (1) / kIBSeekEnd (2) – with checked arithmetic, plugin values are untrusted
        let Some(target) = seek_target(len, self.pos.get(), pos, mode) else { return kInvalidArgument };
        self.pos.set(target);
        if !result.is_null() { *result = target as i64; }
        kResultOk
    }
    unsafe fn tell(&self, pos: *mut int64) -> tresult {
        if pos.is_null() { return kInvalidArgument; }
        *pos = self.pos.get() as i64;
        kResultOk
    }
}

// ------------------------------------------------------------------------------------------------ IEventList
/// event list (input: filled by the host; output: `discard`, plugin events are dropped)
pub struct EventList { ev: UnsafeCell<Vec<Event>>, discard: bool }
impl Class for EventList { type Interfaces = (IEventList,); }
impl EventList {
    pub fn new(capacity: usize, discard: bool) -> EventList { EventList { ev: UnsafeCell::new(Vec::with_capacity(capacity)), discard } }
    /// use only from the host thread between two `process` calls
    pub fn clear(&self) { unsafe { (*self.ev.get()).clear(); } }
    /// false if the list is full (no memory allocation)
    pub fn push(&self, e: Event) -> bool {
        let v = unsafe { &mut *self.ev.get() };
        if v.len() >= v.capacity() { return false; }
        v.push(e);
        true
    }
    pub fn len(&self) -> usize { unsafe { (*self.ev.get()).len() } }
}
impl IEventListTrait for EventList {
    unsafe fn getEventCount(&self) -> int32 { (*self.ev.get()).len() as int32 }
    unsafe fn getEvent(&self, index: int32, e: *mut Event) -> tresult {
        let v = &*self.ev.get();
        match v.get(index as usize) {
            Some(x) if !e.is_null() => { *e = *x; kResultOk }
            _ => kInvalidArgument,
        }
    }
    unsafe fn addEvent(&self, _e: *mut Event) -> tresult { if self.discard { kResultOk } else { kResultFalse } }
}

// ------------------------------------------------------------------------------------------------ IParameterChanges
const POINTS: usize = 8;
pub struct ParamQueue { id: Cell<u32>, n: Cell<usize>, pts: UnsafeCell<[(i32, f64); POINTS]> }
impl Class for ParamQueue { type Interfaces = (IParamValueQueue,); }
impl ParamQueue {
    fn new() -> ParamQueue { ParamQueue { id: Cell::new(0), n: Cell::new(0), pts: UnsafeCell::new([(0, 0.0); POINTS]) } }
    fn add(&self, offset: i32, v: f64) -> bool {
        let n = self.n.get();
        let pts = unsafe { &mut *self.pts.get() };
        if n >= POINTS { pts[POINTS - 1] = (offset, v); return true; } // full: the last point wins
        pts[n] = (offset, v);
        self.n.set(n + 1);
        true
    }
}
impl IParamValueQueueTrait for ParamQueue {
    unsafe fn getParameterId(&self) -> ParamID { self.id.get() }
    unsafe fn getPointCount(&self) -> int32 { self.n.get() as int32 }
    unsafe fn getPoint(&self, index: int32, sample_offset: *mut int32, value: *mut ParamValue) -> tresult {
        if index < 0 || index as usize >= self.n.get() { return kResultFalse; }
        let (o, v) = (&*self.pts.get())[index as usize];
        if !sample_offset.is_null() { *sample_offset = o; }
        if !value.is_null() { *value = v; }
        kResultTrue
    }
    unsafe fn addPoint(&self, sample_offset: int32, value: ParamValue, index: *mut int32) -> tresult {
        let n = self.n.get();
        self.add(sample_offset, value);
        if !index.is_null() { *index = n as int32; }
        kResultTrue
    }
}

pub struct ParamChanges { queues: Vec<ComWrapper<ParamQueue>>, used: Cell<usize> }
impl Class for ParamChanges { type Interfaces = (IParameterChanges,); }
impl ParamChanges {
    pub fn new(max_params: usize) -> ParamChanges {
        ParamChanges { queues: (0..max_params).map(|_| ComWrapper::new(ParamQueue::new())).collect(), used: Cell::new(0) }
    }
    pub fn clear(&self) { self.used.set(0); for q in &self.queues { q.n.set(0); } }
    pub fn used(&self) -> usize { self.used.get() }
    /// set the value for parameter `id` at the start of the block (another value for the same ID in the same block replaces the earlier one)
    pub fn set(&self, id: u32, value: f64) -> bool {
        for i in 0..self.used.get() {
            if self.queues[i].id.get() == id { self.queues[i].n.set(0); self.queues[i].add(0, value); return true; }
        }
        let u = self.used.get();
        if u >= self.queues.len() { return false; }
        self.queues[u].id.set(id);
        self.queues[u].n.set(0);
        self.queues[u].add(0, value);
        self.used.set(u + 1);
        true
    }
    /// last value of a parameter (output list: the plugin reports changes)
    pub fn last(&self, i: usize) -> Option<(u32, f64)> {
        if i >= self.used.get() { return None; }
        let q = &self.queues[i];
        let n = q.n.get();
        (n > 0).then(|| (q.id.get(), unsafe { (*q.pts.get())[n - 1].1 }))
    }
}
impl IParameterChangesTrait for ParamChanges {
    unsafe fn getParameterCount(&self) -> int32 { self.used.get() as int32 }
    unsafe fn getParameterData(&self, index: int32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= self.used.get() { return std::ptr::null_mut(); }
        self.queues[index as usize].as_com_ref::<IParamValueQueue>().map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }
    unsafe fn addParameterData(&self, id: *const ParamID, index: *mut int32) -> *mut IParamValueQueue {
        if id.is_null() { return std::ptr::null_mut(); }
        let id = *id;
        for i in 0..self.used.get() {
            if self.queues[i].id.get() == id {
                if !index.is_null() { *index = i as int32; }
                return self.queues[i].as_com_ref::<IParamValueQueue>().map_or(std::ptr::null_mut(), |r| r.as_ptr());
            }
        }
        let u = self.used.get();
        if u >= self.queues.len() { return std::ptr::null_mut(); }
        self.queues[u].id.set(id);
        self.queues[u].n.set(0);
        self.used.set(u + 1);
        if !index.is_null() { *index = u as int32; }
        self.queues[u].as_com_ref::<IParamValueQueue>().map_or(std::ptr::null_mut(), |r| r.as_ptr())
    }
}

// ------------------------------------------------------------------------------------------------ IPlugFrame
pub struct PlugFrame { pub shared: Arc<Shared> }
impl Class for PlugFrame { type Interfaces = (IPlugFrame,); }
impl IPlugFrameTrait for PlugFrame {
    unsafe fn resizeView(&self, view: *mut IPlugView, new_size: *mut ViewRect) -> tresult {
        if new_size.is_null() { return kInvalidArgument; }
        let r = *new_size;
        // saturating: a plugin can supply any i32, `right - left` would overflow (E-15)
        let (w, h) = (r.right.saturating_sub(r.left).clamp(1, 16384) as u32, r.bottom.saturating_sub(r.top).clamp(1, 16384) as u32);
        let _ = view;
        // Do not call `onSize` nested (plugins often request the size already in `attached`; that led to endless loops):
        // the app fetches the request through `take_editor_resize`, changes the window size and reports it with `editor_size_applied`.
        *self.shared.resize.lock() = Some((w, h));
        kResultOk
    }
}

#[cfg(test)]
mod security_tests {
    use super::*;
    #[test]
    fn seek_rechnet_geprueft() {
        assert_eq!(seek_target(100, 10, 5, 0), Some(5));
        assert_eq!(seek_target(100, 10, 5, 1), Some(15));
        assert_eq!(seek_target(100, 10, -10, 2), Some(90));
        assert_eq!(seek_target(100, 10, -11, 1), None, "negativ");
        assert_eq!(seek_target(100, 10, 1 << 40, 0), None, "über MAX_STREAM");
        assert_eq!(seek_target(100, usize::MAX, i64::MAX, 1), None, "Überlauf");
        assert_eq!(seek_target(100, 0, i64::MAX, 2), None, "Überlauf len + pos");
        assert_eq!(seek_target(100, 0, 0, 9), None, "unbekannter Modus");
    }
    #[test]
    fn write_ende_ist_begrenzt() {
        assert_eq!(write_end(10, 5), Some(15));
        assert_eq!(write_end(usize::MAX, 1), None);
        assert_eq!(write_end(MAX_STREAM, 1), None);
        assert_eq!(write_end(MAX_STREAM - 1, 1), Some(MAX_STREAM));
    }
    #[test]
    fn mem_stream_lehnt_riesiges_schreiben_ab() {
        use vst3::ComWrapper;
        let s = ComWrapper::new(MemStream::empty());
        let p = s.to_com_ptr::<IBStream>().unwrap();
        let mut res: i64 = 0;
        let buf = [1u8; 16];
        unsafe {
            assert_eq!(p.seek(1 << 40, 0, &mut res), kInvalidArgument);
            assert_eq!(p.write(buf.as_ptr() as *mut _, 16, std::ptr::null_mut()), kResultOk);
            assert_eq!(p.seek(-1, 0, &mut res), kInvalidArgument);
        }
        assert_eq!(s.bytes().len(), 16);
    }
}
