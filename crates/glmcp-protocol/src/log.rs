//! Opt-in log file shared by the Extension (`log_dir` in `glmcp.toml`) and the MCP server
//! (`--log-dir`).
//!
//! Lines are handed to a background thread that appends them to the file, so callers (the game
//! thread included) never wait on the disk. A disabled `Log` does no work: event text is built
//! by a closure that is only called when logging is on.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use chrono::{DateTime, Local};

enum Msg {
    Line(String),
    /// Acknowledged once every line queued before it is written.
    Flush(mpsc::Sender<()>),
}

#[derive(Clone, Default)]
pub struct Log(Option<mpsc::Sender<Msg>>);

impl Log {
    /// A log that writes nothing.
    pub fn disabled() -> Self {
        Self(None)
    }

    /// Creates `dir` if needed and opens `glmcp_<kind>_<started>[_<suffix>].log` in it for
    /// appending.
    pub fn open(
        dir: &Path,
        kind: &str,
        started: DateTime<Local>,
        suffix: Option<&str>,
    ) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = file_path(dir, kind, started, suffix);
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let (tx, rx) = mpsc::channel::<Msg>();
        std::thread::Builder::new().name("glmcp-log".into()).spawn(move || {
            for msg in rx {
                match msg {
                    // Best-effort: a failed write is dropped, never surfaced to the caller.
                    Msg::Line(line) => {
                        let _ = file.write_all(line.as_bytes());
                    }
                    Msg::Flush(ack) => {
                        let _ = file.flush();
                        let _ = ack.send(());
                    }
                }
            }
        })?;
        Ok(Self(Some(tx)))
    }

    /// Records one event, stamped now. `line` is only called when logging is on.
    pub fn event(&self, line: impl FnOnce() -> String) {
        if let Some(tx) = &self.0 {
            let stamp = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
            let _ = tx.send(Msg::Line(format!("{stamp} {}\n", line())));
        }
    }

    /// Waits (up to `max`) until every event recorded so far is written. Blocks: never call it
    /// on the game thread. Used before a process exits, which would drop queued lines.
    pub fn flush(&self, max: Duration) {
        if let Some(tx) = &self.0 {
            let (ack, done) = mpsc::channel();
            if tx.send(Msg::Flush(ack)).is_ok() {
                let _ = done.recv_timeout(max);
            }
        }
    }
}

fn file_path(dir: &Path, kind: &str, started: DateTime<Local>, suffix: Option<&str>) -> PathBuf {
    let suffix = suffix.map(|s| format!("_{s}")).unwrap_or_default();
    dir.join(format!("glmcp_{kind}_{}{suffix}.log", started.format("%Y-%m-%d_%H-%M-%S")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at() -> DateTime<Local> {
        Local.with_ymd_and_hms(2026, 11, 18, 14, 3, 22).unwrap()
    }

    #[test]
    fn file_name_without_suffix() {
        let p = file_path(Path::new("d"), "client", at(), None);
        assert_eq!(p, Path::new("d").join("glmcp_client_2026-11-18_14-03-22.log"));
    }

    #[test]
    fn file_name_with_suffix() {
        let p = file_path(Path::new("d"), "mcp", at(), Some("4242"));
        assert_eq!(p, Path::new("d").join("glmcp_mcp_2026-11-18_14-03-22_4242.log"));
    }

    #[test]
    fn flush_waits_for_queued_lines() {
        let dir = std::env::temp_dir().join(format!("glmcp-log-test-{}", std::process::id()));
        let log = Log::open(&dir, "test", at(), None).unwrap();
        for i in 0..100 {
            log.event(|| format!("line {i}"));
        }
        log.flush(Duration::from_secs(5));
        let text = std::fs::read_to_string(file_path(&dir, "test", at(), None)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text.lines().count(), 100, "{text}");
        assert!(text.lines().last().unwrap().ends_with(" line 99"), "{text}");
    }
}
