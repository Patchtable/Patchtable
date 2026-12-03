//! pt-net: the little networking Patchtable has. The app works fully offline; outgoing connections are made only for:
//!
//! - [`update`] / [`release_source`] / [`manifest`] / [`update_keys`]: version check against the latest GitHub release and verified download
//!   (Ed25519 signature), can be switched off.
//!
//! Other modules: [`config`] (default paths per platform, timeouts), [`http`] (identification/timeouts), [`error`].
pub mod config;
pub mod error;
pub mod http;
pub mod manifest;
pub mod release_source;
pub mod update;
pub mod update_keys;

pub use error::{ErrorKind, NetError, Result};
