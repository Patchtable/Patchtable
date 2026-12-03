//! Editor window of a VST3 plugin. `pt-vst` does not create a window, but embeds the plugin UI in a native window created by the app
//! (`VstControl::attach_editor(parent)`).
//!
//! - With the `editor` feature on Linux/X11 this module creates its own X11 window (`x11rb`, already part of winit),
//!   passes its ID to the plugin, tracks size requests and cleans up on close. Only plugins without an `IRunLoop` requirement.
//! - On Windows it creates its own Win32 window (`windows-sys`), whose `HWND` the plugin receives as parent window. The
//!   messages of this window are handled by the app's event loop (same thread).
//! - macOS (needs an `NSView`) is not implemented; there `supported() == false` is reported, and the UI shows the notice
//!   "The editor opens in its own window – not available in this version".
use pt_audio::voices::vst::VstControl;
use pt_core::PuckId;
use std::sync::Arc;

#[cfg(all(feature = "editor", any(target_os = "linux", windows)))]
use native::Win as NativeWin;
#[cfg(all(feature = "editor", target_os = "linux"))]
use self::x11 as native;
#[cfg(all(feature = "editor", windows))]
use self::winwin as native;

/// Can this build open editor windows?
pub fn supported() -> bool { cfg!(all(feature = "editor", any(target_os = "linux", windows))) }

/// The app's open editor windows
#[derive(Default)]
pub struct Editors { open: Vec<Open> }

struct Open {
    puck: PuckId,
    ctl: Arc<dyn VstControl>,
    #[cfg(all(feature = "editor", any(target_os = "linux", windows)))]
    win: NativeWin,
}

impl Editors {
    pub fn is_open(&self, id: PuckId) -> bool { self.open.iter().any(|o| o.puck == id) }
    pub fn ids(&self) -> Vec<PuckId> { self.open.iter().map(|o| o.puck).collect() }
    pub fn is_empty(&self) -> bool { self.open.is_empty() }

    /// Open an editor window (called on the UI thread)
    #[allow(unused_variables)]
    pub fn open(&mut self, id: PuckId, title: &str, ctl: Arc<dyn VstControl>) -> Result<(), String> {
        if self.is_open(id) { return Ok(()); }
        #[cfg(all(feature = "editor", any(target_os = "linux", windows)))]
        {
            if !ctl.has_editor() { return Err("Dieses Plugin hat keine eigene Oberfläche.".into()); }
            let win = NativeWin::create(title, 640, 480)?;
            match ctl.attach_editor(win.id()) {
                Ok((w, h)) => { win.resize(w, h); self.open.push(Open { puck: id, ctl, win }); Ok(()) }
                Err(e) => { win.destroy(); Err(e) }
            }
        }
        #[cfg(not(all(feature = "editor", any(target_os = "linux", windows))))]
        { Err("Editor öffnet in einem eigenen Fenster – nicht verfügbar in dieser Version".into()) }
    }

    pub fn close(&mut self, id: PuckId) {
        if let Some(i) = self.open.iter().position(|o| o.puck == id) { let o = self.open.remove(i); o.shutdown(); }
    }
    pub fn close_all(&mut self) { for o in self.open.drain(..) { o.shutdown(); } }

    /// Per frame: window events, size requests from the plugin; terminated or replaced plugins close their window.
    /// `alive(id)` returns the puck's currently loaded plugin (or None).
    pub fn tick(&mut self, alive: impl Fn(PuckId) -> Option<Arc<dyn VstControl>>) -> Vec<PuckId> {
        let mut closed = vec![];
        let mut i = 0;
        while i < self.open.len() {
            let same = alive(self.open[i].puck).is_some_and(|c| Arc::ptr_eq(&c, &self.open[i].ctl));
            #[allow(unused_mut)]
            let mut gone = !same;
            #[cfg(all(feature = "editor", any(target_os = "linux", windows)))]
            {
                if let Some((w, h)) = self.open[i].ctl.take_editor_resize() { self.open[i].win.resize(w, h); self.open[i].ctl.editor_size_applied(w, h); }
                if self.open[i].win.poll_close() { gone = true; }
            }
            if gone { let o = self.open.remove(i); closed.push(o.puck); o.shutdown(); } else { i += 1; }
        }
        closed
    }
}

impl Open {
    fn shutdown(self) {
        self.ctl.detach_editor();
        #[cfg(all(feature = "editor", any(target_os = "linux", windows)))]
        self.win.destroy();
    }
}

#[cfg(all(feature = "editor", target_os = "linux"))]
mod x11 {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::*;
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    /// A simple top-level window as parent window for the plugin editor
    pub struct Win { conn: RustConnection, win: u32, delete_atom: u32 }

    impl Win {
        pub fn create(title: &str, w: u32, h: u32) -> Result<Win, String> {
            let (conn, screen_num) = RustConnection::connect(None).map_err(|e| format!("X11: {e}"))?;
            let screen = conn.setup().roots[screen_num].clone();
            let win = conn.generate_id().map_err(|e| e.to_string())?;
            conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, win, screen.root, 0, 0, w.clamp(1, 16000) as u16, h.clamp(1, 16000) as u16, 0, WindowClass::INPUT_OUTPUT, 0,
                &CreateWindowAux::new().background_pixel(screen.black_pixel).event_mask(EventMask::STRUCTURE_NOTIFY)).map_err(|e| e.to_string())?;
            conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes()).map_err(|e| e.to_string())?;
            let net_name = conn.intern_atom(false, b"_NET_WM_NAME").ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
            let utf8 = conn.intern_atom(false, b"UTF8_STRING").ok().and_then(|c| c.reply().ok()).map(|r| r.atom);
            if let (Some(n), Some(u)) = (net_name, utf8) { let _ = conn.change_property8(PropMode::REPLACE, win, n, u, title.as_bytes()); }
            let protocols = conn.intern_atom(false, b"WM_PROTOCOLS").map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?.atom;
            let delete_atom = conn.intern_atom(false, b"WM_DELETE_WINDOW").map_err(|e| e.to_string())?.reply().map_err(|e| e.to_string())?.atom;
            conn.change_property32(PropMode::REPLACE, win, protocols, AtomEnum::ATOM, &[delete_atom]).map_err(|e| e.to_string())?;
            conn.map_window(win).map_err(|e| e.to_string())?;
            conn.flush().map_err(|e| e.to_string())?;
            Ok(Win { conn, win, delete_atom })
        }
        pub fn id(&self) -> usize { self.win as usize }
        pub fn resize(&self, w: u32, h: u32) {
            let _ = self.conn.configure_window(self.win, &ConfigureWindowAux::new().width(w.clamp(1, 16000)).height(h.clamp(1, 16000)));
            let _ = self.conn.flush();
        }
        /// Collect events; `true` if the user wants to close the window
        pub fn poll_close(&self) -> bool {
            let mut close = false;
            while let Ok(Some(ev)) = self.conn.poll_for_event() {
                match ev { Event::ClientMessage(m) if m.format == 32 && m.data.as_data32()[0] == self.delete_atom => close = true, Event::DestroyNotify(_) => close = true, _ => {} }
            }
            close
        }
        pub fn destroy(self) { let _ = self.conn.destroy_window(self.win); let _ = self.conn.flush(); }
    }
}

#[cfg(all(feature = "editor", windows))]
mod winwin {
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Windows whose closing the user has requested (close button / Alt+F4); the app cleans them up in the next frame
    static CLOSE_REQ: Mutex<Vec<isize>> = Mutex::new(Vec::new());
    const CLASS: &str = "PatchtableVstEditor";
    const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            // do not destroy: first the plugin must detach its editor (`Editors::tick` → `shutdown`)
            WM_CLOSE => { if let Ok(mut v) = CLOSE_REQ.lock() { v.push(hwnd as isize); } 0 }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }

    fn register() -> Result<(), String> {
        static ONCE: std::sync::OnceLock<Result<(), String>> = std::sync::OnceLock::new();
        ONCE.get_or_init(|| unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class = wide(CLASS);
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: LoadIconW(hinst, 1usize as *const u16), // program icon from the .exe's resources (if present)
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: (COLOR_BTNFACE + 1) as usize as _,
                lpszMenuName: std::ptr::null(),
                lpszClassName: class.as_ptr(),
            };
            if RegisterClassW(&wc) == 0 { Err("Editorfenster: Fensterklasse konnte nicht angelegt werden".into()) } else { Ok(()) }
        }).clone()
    }

    /// Outer window size for a client area of `w` × `h`
    fn outer(w: u32, h: u32) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: w.clamp(1, 16000) as i32, bottom: h.clamp(1, 16000) as i32 };
        unsafe { AdjustWindowRectEx(&mut r, STYLE, 0, 0); }
        (r.right - r.left, r.bottom - r.top)
    }

    /// A simple top-level window as parent window (`HWND`) for the plugin editor
    pub struct Win { hwnd: HWND }
    impl Win {
        pub fn create(title: &str, w: u32, h: u32) -> Result<Win, String> {
            register()?;
            let (ow, oh) = outer(w, h);
            let hwnd = unsafe {
                let hinst = GetModuleHandleW(std::ptr::null());
                CreateWindowExW(0, wide(CLASS).as_ptr(), wide(title).as_ptr(), STYLE, CW_USEDEFAULT, CW_USEDEFAULT, ow, oh,
                    std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null())
            };
            if hwnd.is_null() { return Err("Editorfenster konnte nicht angelegt werden".into()); }
            unsafe { ShowWindow(hwnd, SW_SHOW); }
            Ok(Win { hwnd })
        }
        /// Window handle for `attach_editor`
        pub fn id(&self) -> usize { self.hwnd as usize }
        pub fn resize(&self, w: u32, h: u32) {
            let (ow, oh) = outer(w, h);
            unsafe { SetWindowPos(self.hwnd, std::ptr::null_mut(), 0, 0, ow, oh, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); }
        }
        /// `true` if the user wants to close the window (the event loop of the app processes the messages themselves)
        pub fn poll_close(&self) -> bool {
            CLOSE_REQ.lock().map(|v| v.contains(&(self.hwnd as isize))).unwrap_or(false)
        }
        pub fn destroy(self) {
            if let Ok(mut v) = CLOSE_REQ.lock() { v.retain(|h| *h != self.hwnd as isize); }
            unsafe { DestroyWindow(self.hwnd); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn without_feature_nothing_opens() {
        let mut e = Editors::default();
        assert!(e.is_empty() && e.ids().is_empty());
        if !supported() {
            struct Dummy;
            impl VstControl for Dummy {
                fn name(&self) -> String { "d".into() }
                fn save_state(&self) -> Result<Vec<u8>, String> { Ok(vec![]) }
                fn load_state(&self, _: &[u8]) -> Result<(), String> { Ok(()) }
                fn params(&self) -> Vec<pt_audio::voices::vst::VstParamInfo> { vec![] }
                fn param_value(&self, _: u32) -> f64 { 0.0 }
                fn set_param(&self, _: u32, _: f64) {}
            }
            let r = e.open(1, "x", Arc::new(Dummy));
            assert!(r.unwrap_err().contains("nicht verfügbar"));
            assert!(!e.is_open(1));
        }
        assert!(e.tick(|_| None).is_empty());
    }
}
