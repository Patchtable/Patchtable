//! Error kinds of the network part. All messages for humans are in German (`user_message`), so that the UI can show them unchanged.
use std::time::Duration;

/// rough classification for the UI: what should it do?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// no connection or timeout – try again later, keep working locally.
    Offline,
    /// too many requests – try again after `retry_after`.
    RateLimited,
    /// file or response rejected (checksum, signature, format).
    Rejected,
    /// server error (5xx) or unexpected response.
    Server,
    /// local problem (file, setting).
    Local,
}

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("Keine Verbindung zum Server ({0}). Bitte die Internetverbindung prüfen.")]
    Offline(String),
    #[error("Zeitüberschreitung: Der Server antwortet nicht.")]
    Timeout,
    #[error("Zu viele Anfragen. Bitte in {retry_after} Sekunden noch einmal versuchen.")]
    RateLimited { retry_after: u64 },
    /// error response of a server (GitHub): `status` is the HTTP status.
    #[error("{message}")]
    Api { status: u16, code: String, message: String, field: Option<String> },
    #[error("Unerwartete Antwort des Servers: {0}")]
    BadResponse(String),
    #[error("Die Datei ist ungültig: {0}")]
    InvalidFile(String),
    #[error("Prüfsumme stimmt nicht: Die Datei ist beschädigt oder wurde verändert.")]
    ChecksumMismatch,
    /// signature of the update file is missing or does not match (audit report 2026-12-01, M-1)
    #[error("Update-Signatur fehlt oder ist ungültig – Datei wird nicht benutzt (update signature missing or invalid): {0}")]
    Signature(String),
    #[error("Ungültige Einstellung: {0}")]
    Config(String),
    #[error("Dateifehler: {0}")]
    Io(#[from] std::io::Error),
    #[error("Abgebrochen.")]
    Cancelled,
}

pub type Result<T> = std::result::Result<T, NetError>;

impl NetError {
    pub fn kind(&self) -> ErrorKind {
        match self {
            NetError::Offline(_) | NetError::Timeout => ErrorKind::Offline,
            NetError::RateLimited { .. } => ErrorKind::RateLimited,
            NetError::Api { status, .. } if *status == 429 => ErrorKind::RateLimited,
            NetError::Api { status, .. } if *status >= 500 => ErrorKind::Server,
            NetError::Api { .. } => ErrorKind::Rejected,
            NetError::BadResponse(_) => ErrorKind::Server,
            NetError::InvalidFile(_) | NetError::ChecksumMismatch | NetError::Signature(_) => ErrorKind::Rejected,
            NetError::Config(_) | NetError::Io(_) | NetError::Cancelled => ErrorKind::Local,
        }
    }

    /// Is a new attempt of the same request worthwhile without any action by the human?
    pub fn is_retryable(&self) -> bool {
        match self {
            NetError::Offline(_) | NetError::Timeout => true,
            NetError::RateLimited { .. } => true,
            NetError::Api { status, .. } => matches!(*status, 502..=504),
            _ => false,
        }
    }

    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            NetError::RateLimited { retry_after } => Some(Duration::from_secs(*retry_after)),
            _ => None,
        }
    }

    /// text for humans (German).
    pub fn user_message(&self) -> String {
        if let NetError::Api { message, status, .. } = self {
            if message.trim().is_empty() {
                return format!("Der Server meldet einen Fehler ({status}).");
            }
        }
        self.to_string()
    }
}

impl From<serde_json::Error> for NetError {
    fn from(e: serde_json::Error) -> Self {
        NetError::BadResponse(e.to_string())
    }
}

impl From<ureq::Error> for NetError {
    fn from(e: ureq::Error) -> Self {
        match e {
            ureq::Error::Status(status, _) => NetError::Api { status, code: "http".into(), message: String::new(), field: None },
            ureq::Error::Transport(t) => {
                let text = t.to_string();
                let low = text.to_lowercase();
                if low.contains("timed out") || low.contains("timeout") || low.contains("would block") {
                    NetError::Timeout
                } else {
                    NetError::Offline(short(&text))
                }
            }
        }
    }
}

fn short(s: &str) -> String {
    s.chars().take(160).collect()
}
