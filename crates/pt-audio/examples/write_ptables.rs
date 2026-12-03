//! QA: writes the 8 templates as `.ptbl` (for GUI testing) and a density scene with 60 pucks.
//!   cargo run --release -p pt-audio --example write_ptables -- demos/ptbl
use pt_core::{format, templates};
fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "demos/ptbl".into());
    std::fs::create_dir_all(&dir).unwrap();
    for id in templates::ids() {
        let s = templates::build(id).unwrap();
        format::save_file(&std::path::Path::new(&dir).join(format!("{id}.ptbl")), &s, &format::SaveOptions::now_for(&s)).unwrap();
    }
    println!("{} Vorlagen nach {dir}", templates::ids().len());
}
