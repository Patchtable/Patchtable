//! Shared settings for the few network accesses of the app: timeouts, language and identification (`User-Agent`).
//! Outgoing connections go only to GitHub (update check, can be switched off).
use crate::config::{NetConfig, Platform};

pub const USER_AGENT_PREFIX: &str = "Patchtable";

/// Network access with timeouts and identification.
#[derive(Debug, Clone)]
pub struct NetClient {
    cfg: NetConfig,
    user_agent: String,
}

impl NetClient {
    pub fn new(cfg: &NetConfig, app_version: &str) -> NetClient {
        NetClient { cfg: cfg.clone(), user_agent: format!("{USER_AGENT_PREFIX}/{app_version} ({}; {})", Platform::current().as_str(), Platform::arch()) }
    }
    pub fn config(&self) -> &NetConfig {
        &self.cfg
    }
    pub fn user_agent(&self) -> &str {
        &self.user_agent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kennung_nennt_version_und_system() {
        let c = NetClient::new(&NetConfig::default(), "1.2.3");
        assert!(c.user_agent().starts_with("Patchtable/1.2.3 ("));
    }
}
