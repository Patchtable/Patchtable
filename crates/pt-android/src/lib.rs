//! Android entry point of Patchtable (cdylib `libpt_android.so`). All app logic lives in `pt_app::android`.
//!
//! On the desktop this crate is empty.
#![cfg(target_os = "android")]

use pt_app::android::AndroidApp;

/// Called by `android-activity` (GameActivity) in its own thread; returns when the activity ends.
#[no_mangle]
fn android_main(app: AndroidApp) {
    pt_app::android::run(app);
}
