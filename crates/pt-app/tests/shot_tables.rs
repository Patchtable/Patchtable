//! Helper test for screenshots: writes all gallery templates as `.ptbl` into the folder `PT_SHOT_DIR`.
//! Call: `PT_SHOT_DIR=/tmp/ptshots/tables cargo test -p pt-app --test shot_tables -- --ignored`
use pt_core::{format, templates};

#[test]
#[ignore]
fn write_template_tables() {
    let dir = std::env::var("PT_SHOT_DIR").unwrap_or_else(|_| "/tmp/ptshots/tables".into());
    std::fs::create_dir_all(&dir).unwrap();
    for id in templates::ids() {
        let Some(scene) = templates::build(id) else { continue };
        let p = std::path::Path::new(&dir).join(format!("{id}.ptbl"));
        format::save_file(&p, &scene, &format::SaveOptions::now_for(&scene)).unwrap();
    }
}
