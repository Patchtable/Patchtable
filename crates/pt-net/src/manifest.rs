//! Data format of the signed release manifest `releases.json` (latest GitHub release): versions and files per platform.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct DownloadFile {
    pub platform: String,
    pub arch: String,
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    /// Ed25519 signature (Base64, 64 bytes) over version, platform, architecture, name, SHA-256 and size – see `update::signed_message`.
    pub sig: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ReleaseInfo {
    pub version: String,
    pub date: String,
    pub notes: String,
    pub files: Vec<DownloadFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Releases {
    pub latest: Option<ReleaseInfo>,
    pub releases: Vec<ReleaseInfo>,
    pub min_app_version: Option<String>,
}
