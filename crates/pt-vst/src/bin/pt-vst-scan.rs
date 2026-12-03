//! Scanner helper program (for tests and development only): `pt-vst-scan --vst-scan <path.vst3>`.
//! The application itself no longer needs it, it understands `--vst-scan` on its own (`pt_vst::scan::run_scanner_if_requested`).
fn main() {
    pt_vst::scan::run_scanner_if_requested();
    eprintln!("Aufruf: pt-vst-scan --vst-scan <Pfad.vst3>");
    std::process::exit(2);
}
