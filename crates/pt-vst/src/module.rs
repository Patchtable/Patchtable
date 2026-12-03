//! Load a VST3 module: open the library, call the entry point, fetch `GetPluginFactory`, list classes.
//!
//! Platforms (everything platform-specific lives in this section, deliberately kept simple):
//! - Windows: `Name.vst3` is a DLL or a folder with `Contents\x86_64-win\Name.vst3`; entry `InitDll` / `ExitDll` (optional).
//! - Linux:   folder `Name.vst3/Contents/x86_64-linux/Name.so`; entry `ModuleEntry(Handle)` / `ModuleExit`.
//! - macOS:   folder `Name.vst3/Contents/MacOS/Name`; entry `bundleEntry(CFBundleRef)` / `bundleExit`.
use crate::util::*;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use vst3::Steinberg::*;
use vst3::{ComPtr, Interface};

/// Kind of plugin according to the class's subcategories
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginKind { Instrument, Effect, Other }

/// An audio class ("Audio Module Class") of a module
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClassInfo {
    pub name: String,
    pub vendor: String,
    /// Subcategories such as "Instrument|Synth" or "Fx|Reverb"
    pub subcategories: String,
    pub kind: PluginKind,
    /// 32 hex characters (class ID)
    pub class_id: String,
    pub version: String,
}

pub(crate) fn kind_of(sub: &str) -> PluginKind {
    let s = sub.to_ascii_lowercase();
    if s.split('|').any(|x| x.trim() == "instrument") { PluginKind::Instrument }
    else if s.split('|').any(|x| x.trim() == "fx") { PluginKind::Effect }
    else { PluginKind::Other }
}

/// Maximum number of classes evaluated per plugin file
pub const MAX_CLASSES: i32 = 4096;

type GetFactoryFn = unsafe extern "system" fn() -> *mut IPluginFactory;

/// Loaded module (library + factory). On drop: release the factory, call the exit function, close the library.
pub struct Module {
    factory: Option<ComPtr<IPluginFactory>>,
    native: Option<Native>,
    path: PathBuf,
}

impl Module {
    pub fn path(&self) -> &Path { &self.path }
    pub fn factory(&self) -> &ComPtr<IPluginFactory> { self.factory.as_ref().expect("Factory") }

    /// Without a library (tests, built-in plugins): take over the factory directly
    pub fn from_factory(f: ComPtr<IPluginFactory>) -> Module { Module { factory: Some(f), native: None, path: PathBuf::new() } }

    /// Load a module from disk
    pub fn load(path: &Path) -> Result<Module, String> {
        // Second safeguard (E-01): never touch network paths, only `*.vst3`. Which plugins are accepted is decided by `trust`.
        let ps = path.to_string_lossy();
        if crate::trust::is_network_path(&ps) { return Err("Plugins von Netzwerkpfaden werden aus Sicherheitsgründen nicht geladen".into()); }
        if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("vst3")) { return Err("Das ist kein VST3-Plugin (Endung .vst3 fehlt)".into()); }
        if !path.exists() { return Err(format!("Plugin nicht gefunden: {}", path.display())); }
        let bin = binary_path(path)?;
        let (native, get) = Native::open(&bin, path)?;
        // SAFETY: function pointer comes from the loaded module; the return value is a new reference to the factory
        let raw = unsafe { get() };
        let Some(factory) = (unsafe { ComPtr::from_raw(raw) }) else {
            native.close(); // call ModuleExit/ExitDll anyway (E-18)
            return Err("Das Modul liefert keine Plugin-Factory".to_string());
        };
        Ok(Module { factory: Some(factory), native: Some(native), path: path.to_path_buf() })
    }

    /// Vendor from `getFactoryInfo`
    pub fn vendor(&self) -> String {
        let mut info: PFactoryInfo = unsafe { std::mem::zeroed() };
        if unsafe { self.factory().getFactoryInfo(&mut info) } == kResultOk { cstr(&info.vendor) } else { String::new() }
    }

    /// List audio classes (uses `IPluginFactory2` for subcategories/vendor, if present)
    pub fn classes(&self) -> Vec<ClassInfo> {
        let f = self.factory();
        let f2 = f.cast::<IPluginFactory2>();
        let fvendor = self.vendor();
        let n = unsafe { f.countClasses() };
        let mut out = Vec::new();
        // Upper bound: a malicious plugin could report ~2^31 classes
        for i in 0..n.clamp(0, MAX_CLASSES) {
            if let Some(f2) = &f2 {
                let mut ci: PClassInfo2 = unsafe { std::mem::zeroed() };
                if unsafe { f2.getClassInfo2(i, &mut ci) } == kResultOk {
                    if cstr(&ci.category) != "Audio Module Class" { continue; }
                    let sub = cstr(&ci.subCategories);
                    let v = cstr(&ci.vendor);
                    out.push(ClassInfo {
                        name: cstr(&ci.name),
                        vendor: if v.is_empty() { fvendor.clone() } else { v },
                        kind: kind_of(&sub),
                        subcategories: sub,
                        class_id: tuid_to_hex(&ci.cid),
                        version: cstr(&ci.version),
                    });
                    continue;
                }
            }
            let mut ci: PClassInfo = unsafe { std::mem::zeroed() };
            if unsafe { f.getClassInfo(i, &mut ci) } == kResultOk && cstr(&ci.category) == "Audio Module Class" {
                out.push(ClassInfo { name: cstr(&ci.name), vendor: fvendor.clone(), subcategories: String::new(), kind: PluginKind::Other,
                    class_id: tuid_to_hex(&ci.cid), version: String::new() });
            }
        }
        out
    }

    /// Create an instance of a class (`iid` = desired interface)
    pub fn create<I: Interface>(&self, cid: &TUID) -> Option<ComPtr<I>> {
        let mut obj: *mut c_void = std::ptr::null_mut();
        let r = unsafe { self.factory().createInstance(cid.as_ptr(), I::IID.as_ptr() as *const _, &mut obj) };
        if r == kResultOk && !obj.is_null() { unsafe { ComPtr::from_raw(obj as *mut I) } } else { None }
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        self.factory = None; // release the reference before the library goes away
        if let Some(n) = self.native.take() { n.close(); }
    }
}

// SAFETY: The module is only serviced by the thread that owns it; handing it between threads
// (loader thread -> source -> trash) never happens concurrently. Deliberately only `Send`, not `Sync` (E-08): a `&Module`
// must not be used by several threads at the same time. `Plugin` (which owns a module) has its own, justified Sync rule.
unsafe impl Send for Module {}

/// Path of the actual binary inside `Name.vst3`
pub fn binary_path(p: &Path) -> Result<PathBuf, String> {
    if p.is_file() { return Ok(p.to_path_buf()); }
    let stem = p.file_stem().and_then(|s| s.to_str()).ok_or("Ungültiger Plugin-Pfad")?;
    #[cfg(target_os = "windows")]
    {
        let arch = if cfg!(target_arch = "aarch64") { "arm64-win" } else { "x86_64-win" };
        let c = p.join("Contents").join(arch).join(format!("{stem}.vst3"));
        if c.is_file() { return Ok(c); }
        return Err(format!("Keine Plugin-DLL in {}", p.display()));
    }
    #[cfg(target_os = "macos")]
    {
        let d = p.join("Contents").join("MacOS");
        let c = d.join(stem);
        if c.is_file() { return Ok(c); }
        // binary name differs from the folder name: take the first file
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() { if e.path().is_file() { return Ok(e.path()); } }
        }
        return Err(format!("Keine Plugin-Binärdatei in {}", p.display()));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let arch = if cfg!(target_arch = "aarch64") { "aarch64-linux" } else if cfg!(target_arch = "x86") { "i386-linux" } else { "x86_64-linux" };
        let c = p.join("Contents").join(arch).join(format!("{stem}.so"));
        if c.is_file() { return Ok(c); }
        Err(format!("Keine Plugin-Bibliothek in {}", p.display()))
    }
}

// ------------------------------------------------------------------------------------------------ Linux
#[cfg(all(unix, not(target_os = "macos")))]
struct Native { lib: libloading::os::unix::Library }
#[cfg(all(unix, not(target_os = "macos")))]
impl Native {
    fn open(bin: &Path, _bundle: &Path) -> Result<(Native, GetFactoryFn), String> {
        use libloading::os::unix::{Library, RTLD_LAZY, RTLD_LOCAL};
        let lib = unsafe { Library::open(Some(bin), RTLD_LAZY | RTLD_LOCAL) }.map_err(|e| format!("Bibliothek nicht ladbar: {e}"))?;
        // ModuleEntry(Handle) – the handle is the dlopen pointer; `into_raw`/`from_raw` hands it out without closing it
        let raw = lib.into_raw();
        let lib = unsafe { Library::from_raw(raw) };
        if let Ok(entry) = unsafe { lib.get::<unsafe extern "system" fn(*mut c_void) -> bool>(b"ModuleEntry\0") } {
            if !unsafe { entry(raw) } { return Err("ModuleEntry meldet einen Fehler".into()); }
        }
        let got = unsafe { lib.get::<GetFactoryFn>(b"GetPluginFactory\0") }.map(|s| *s);
        match got {
            Ok(get) => Ok((Native { lib }, get)),
            Err(_) => { Native { lib }.close(); Err("GetPluginFactory fehlt (kein VST3-Modul)".to_string()) }
        }
    }
    fn close(self) {
        if let Ok(exit) = unsafe { self.lib.get::<unsafe extern "system" fn() -> bool>(b"ModuleExit\0") } { unsafe { exit(); } }
        let _ = self.lib.close();
    }
}

// ------------------------------------------------------------------------------------------------ Windows
#[cfg(target_os = "windows")]
struct Native { lib: libloading::Library }
#[cfg(target_os = "windows")]
impl Native {
    fn open(bin: &Path, _bundle: &Path) -> Result<(Native, GetFactoryFn), String> {
        let lib = unsafe { libloading::Library::new(bin) }.map_err(|e| format!("DLL nicht ladbar: {e}"))?;
        if let Ok(init) = unsafe { lib.get::<unsafe extern "system" fn() -> bool>(b"InitDll\0") } {
            if !unsafe { init() } { return Err("InitDll meldet einen Fehler".into()); }
        }
        let got = unsafe { lib.get::<GetFactoryFn>(b"GetPluginFactory\0") }.map(|s| *s);
        match got {
            Ok(get) => Ok((Native { lib }, get)),
            Err(_) => { Native { lib }.close(); Err("GetPluginFactory fehlt (kein VST3-Modul)".to_string()) }
        }
    }
    fn close(self) {
        if let Ok(exit) = unsafe { self.lib.get::<unsafe extern "system" fn() -> bool>(b"ExitDll\0") } { unsafe { exit(); } }
        let _ = self.lib.close();
    }
}

// ------------------------------------------------------------------------------------------------ macOS
#[cfg(target_os = "macos")]
struct Native { lib: libloading::os::unix::Library, bundle: core_foundation::bundle::CFBundle }
#[cfg(target_os = "macos")]
impl Native {
    fn open(bin: &Path, bundle: &Path) -> Result<(Native, GetFactoryFn), String> {
        use core_foundation::base::TCFType;
        use core_foundation::bundle::CFBundle;
        use core_foundation::url::CFURL;
        use libloading::os::unix::{Library, RTLD_LAZY, RTLD_LOCAL};
        // bundleEntry needs a CFBundleRef of the .vst3 folder
        let url = CFURL::from_path(bundle, true).ok_or("Ungültiger Bundle-Pfad")?;
        let cf = CFBundle::new(url).ok_or("Bundle nicht lesbar")?;
        let lib = unsafe { Library::open(Some(bin), RTLD_LAZY | RTLD_LOCAL) }.map_err(|e| format!("Bibliothek nicht ladbar: {e}"))?;
        if let Ok(entry) = unsafe { lib.get::<unsafe extern "C" fn(*mut c_void) -> bool>(b"bundleEntry\0") } {
            if !unsafe { entry(cf.as_concrete_TypeRef() as *mut c_void) } { return Err("bundleEntry meldet einen Fehler".into()); }
        }
        let got = unsafe { lib.get::<GetFactoryFn>(b"GetPluginFactory\0") }.map(|s| *s);
        match got {
            Ok(get) => Ok((Native { lib, bundle: cf }, get)),
            Err(_) => { Native { lib, bundle: cf }.close(); Err("GetPluginFactory fehlt (kein VST3-Modul)".to_string()) }
        }
    }
    fn close(self) {
        if let Ok(exit) = unsafe { self.lib.get::<unsafe extern "C" fn() -> bool>(b"bundleExit\0") } { unsafe { exit(); } }
        let _ = self.lib.close();
        drop(self.bundle);
    }
}
