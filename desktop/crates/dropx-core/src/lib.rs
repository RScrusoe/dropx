//! Core logic behind dropx: configuration, the copyparty server lifecycle,
//! transfer history, clipboard helpers, QR codes and file operations.

pub mod clipboard;
pub mod config;
pub mod fsops;
pub mod history;
pub mod net;
pub mod qr;
pub mod runtime;
pub mod server;

pub use config::{Config, Paths};
pub use fsops::Entry;
pub use history::{Direction, HistoryEntry};
pub use server::{ServerOptions, ServerState, ServerStatus};

/// Result type used across the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything the crate can fail with.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Msg(String),
}

/// Removes ANSI escape sequences from a log line.
pub(crate) fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::Paths;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// A unique temporary directory, removed when it goes out of scope.
    pub struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        pub fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let unique = format!(
                "dropx-{label}-{}-{}-{nanos}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).expect("create the temporary directory");
            Self { path }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// An isolated `~/.dropx` inside the temporary directory.
        pub fn paths(&self) -> Paths {
            Paths {
                home: self.path.join(".dropx"),
            }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::strip_ansi;

    #[test]
    fn ansi_sequences_are_removed() {
        assert_eq!(strip_ansi("\u{1b}[36m16:44:36\u{1b}[0m ok"), "16:44:36 ok");
        assert_eq!(strip_ansi("plain"), "plain");
    }
}
