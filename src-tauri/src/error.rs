use serde::{Serialize, Serializer};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A plain-language message that is safe to show as it is.
    #[error("{0}")]
    User(String),
    /// The saved sign-in no longer works and the person has to sign in again.
    #[error("Sign in to this account again to keep it in sync.")]
    Reauth,
    #[error("The mail service answered with an error ({status}): {message}")]
    Api { status: u16, message: String },
    /// The saved sync position is too old for the provider.
    #[error("The sync position has expired.")]
    CursorExpired,
    #[error("Couldn't reach the mail service. Check your internet connection.")]
    Network(#[from] reqwest::Error),
    /// The connection failed before anything was changed or sent.
    #[error("Couldn't reach Gmail. Check your internet connection.")]
    Offline,
    #[error("The local mail database had a problem: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Unexpected data: {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Tauri(#[from] tauri::Error),
}

impl Error {
    pub fn user(msg: impl Into<String>) -> Self {
        Self::User(msg.into())
    }

    /// True when trying the same request later could work.
    pub fn is_temporary(&self) -> bool {
        match self {
            Self::Network(_) | Self::Offline | Self::Reauth | Self::Db(_) => true,
            Self::Api { status, .. } => matches!(status, 408 | 429 | 500..=599),
            _ => false,
        }
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
