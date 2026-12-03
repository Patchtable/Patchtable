//! pt-core: data model, catalog, music theory, file format (.ptbl) and scene import of Patchtable.
//! No dependency on audio or the user interface.
pub mod automation;
pub mod catalog;
pub mod edit;
pub mod format;
pub mod history;
pub mod legacy;
pub mod missing; // missing sample and plugin files of a loaded table
pub mod midimap;
pub mod model;
pub mod music;
pub mod samplefmt;
pub mod scenes;
pub mod share;
pub mod templates;
pub mod world;
pub use model::*;
