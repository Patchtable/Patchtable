//! Editor window of the plugin (feature `editor`). pt-vst creates **no** window: the interface (pt-app) creates a native
//! window or child window and passes its handle to `PluginControl::attach_editor` (via `pt_audio::voices::vst::control`):
//! - Windows: `HWND`, - macOS: `NSView*`, - Linux: X11 window id (only plugins that manage without `IRunLoop`; others report an error).
//! Call only in the UI thread. Size requests of the plugin come through `take_editor_resize`.
use crate::plugin::Plugin;
use std::ffi::{c_char, c_void};
use vst3::ComPtr;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;

#[cfg(target_os = "windows")]
fn platform_type() -> *const c_char { kPlatformTypeHWND }
#[cfg(target_os = "macos")]
fn platform_type() -> *const c_char { kPlatformTypeNSView }
#[cfg(all(unix, not(target_os = "macos")))]
fn platform_type() -> *const c_char { kPlatformTypeX11EmbedWindowID }

pub(crate) fn attach(p: &Plugin, parent: usize) -> Result<(u32, u32), String> {
    detach(p);
    let ctrl = p.controller.as_ref().ok_or("Das Plugin hat keinen Controller")?;
    let raw = unsafe { ctrl.createView(b"editor\0".as_ptr() as *const c_char) };
    let view: ComPtr<IPlugView> = unsafe { ComPtr::from_raw(raw) }.ok_or("Das Plugin hat keinen Editor")?;
    let pt = platform_type();
    if unsafe { view.isPlatformTypeSupported(pt) } != kResultTrue { return Err("Der Editor unterstützt diese Fensterart nicht".into()); }
    let frame = p.frame.to_com_ptr::<IPlugFrame>().ok_or("Frame")?;
    unsafe { view.setFrame(frame.as_ptr()); }
    let r = unsafe { view.attached(parent as *mut c_void, pt) };
    if r != kResultOk && r != kResultTrue { unsafe { view.setFrame(std::ptr::null_mut()); } return Err(format!("Editor konnte nicht eingebettet werden (Code {r})")); }
    let mut rect = ViewRect { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { view.getSize(&mut rect); }
    *p.view.lock() = Some(view);
    Ok(((rect.right - rect.left).max(1) as u32, (rect.bottom - rect.top).max(1) as u32))
}

pub(crate) fn detach(p: &Plugin) {
    if let Some(v) = p.view.lock().take() {
        unsafe { v.removed(); v.setFrame(std::ptr::null_mut()); }
    }
}
