//! Opt-in log file (`log_dir` in `glmcp.toml`).
//!
//! Lines are handed to a background thread that appends them to the file, so the game thread
//! never waits on the disk. A disabled `Log` does no work: event text is built by a closure
//! that is only called when logging is on.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use chrono::{DateTime, Local};

#[derive(Clone, Default)]
pub struct Log(Option<mpsc::Sender<String>>);

impl Log {
    /// A log that writes nothing.
    pub fn disabled() -> Self {
        Self(None)
    }

    /// Creates `dir` if needed and opens `glmcp_<kind>_<started>.log` in it for appending.
    pub fn open(dir: &Path, kind: &str, started: DateTime<Local>) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = file_path(dir, kind, started);
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::Builder::new().name("glmcp-log".into()).spawn(move || {
            for line in rx {
                // Best-effort: a failed write is dropped, never surfaced to the game.
                let _ = file.write_all(line.as_bytes());
            }
        })?;
        Ok(Self(Some(tx)))
    }

    /// Records one event, stamped now. `line` is only called when logging is on.
    pub fn event(&self, line: impl FnOnce() -> String) {
        if let Some(tx) = &self.0 {
            let stamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
            let _ = tx.send(format!("{stamp} {}\n", line()));
        }
    }
}

fn file_path(dir: &Path, kind: &str, started: DateTime<Local>) -> PathBuf {
    dir.join(format!("glmcp_{kind}_{}.log", started.format("%Y-%m-%d_%H-%M-%S")))
}
