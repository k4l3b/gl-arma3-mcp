//! In-flight executions waiting for their result from the game.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::oneshot;

use crate::chunks::ChunkAssembler;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Ok(String),
    /// The game reported an error.
    Err(String),
    /// The bridge gave up on the Exec (e.g. "context changed").
    Aborted(String),
}

struct Entry {
    tx: oneshot::Sender<Outcome>,
    /// Created on the first result chunk: (total, assembler).
    assembly: Option<(u32, ChunkAssembler)>,
}

/// Executions keyed by an internal id (`"e<n>"`), independent of client-chosen ids.
#[derive(Default)]
pub struct Pending {
    map: Mutex<HashMap<String, Entry>>,
    next_id: AtomicU64,
}

impl Pending {
    pub fn register(&self) -> (String, oneshot::Receiver<Outcome>) {
        let id = format!("e{}", self.next_id.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        self.map.lock().unwrap().insert(id.clone(), Entry { tx, assembly: None });
        (id, rx)
    }

    /// Stores one result chunk; completes the execution when all chunks arrived.
    pub fn push_chunk(
        &self,
        id: &str,
        ok: bool,
        index: u32,
        total: u32,
        data: String,
    ) -> Result<(), String> {
        let mut map = self.map.lock().unwrap();
        let entry = map.get_mut(id).ok_or_else(|| format!("unknown execution id {id}"))?;
        let (expected, assembler) =
            entry.assembly.get_or_insert_with(|| (total, ChunkAssembler::new(total)));
        if *expected != total {
            return Err(format!("chunk total changed from {expected} to {total}"));
        }
        let Some(full) = assembler.push(index, data).map_err(|e| e.to_string())? else {
            return Ok(());
        };
        let entry = map.remove(id).expect("entry exists");
        let outcome = if ok { Outcome::Ok(full) } else { Outcome::Err(full) };
        // The receiver may have timed out already; that is fine.
        let _ = entry.tx.send(outcome);
        Ok(())
    }

    pub fn remove(&self, id: &str) -> bool {
        self.map.lock().unwrap().remove(id).is_some()
    }

    pub fn cancel_all(&self, reason: &str) {
        let drained: Vec<Entry> = self.map.lock().unwrap().drain().map(|(_, e)| e).collect();
        for entry in drained {
            let _ = entry.tx.send(Outcome::Aborted(reason.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_strings() {
        let p = Pending::default();
        let (a, _ra) = p.register();
        let (b, _rb) = p.register();
        assert_ne!(a, b);
        assert!(a.starts_with('e'));
    }

    #[test]
    fn chunks_complete_the_outcome() {
        let p = Pending::default();
        let (id, mut rx) = p.register();
        p.push_chunk(&id, true, 1, 2, "b".into()).unwrap();
        assert!(rx.try_recv().is_err());
        p.push_chunk(&id, true, 0, 2, "a".into()).unwrap();
        assert_eq!(rx.try_recv().unwrap(), Outcome::Ok("ab".into()));
        assert!(!p.remove(&id), "completed entries are removed");
    }

    #[test]
    fn not_ok_result_is_err_outcome() {
        let p = Pending::default();
        let (id, mut rx) = p.register();
        p.push_chunk(&id, false, 0, 1, "boom".into()).unwrap();
        assert_eq!(rx.try_recv().unwrap(), Outcome::Err("boom".into()));
    }

    #[test]
    fn unknown_id_and_total_mismatch_are_errors() {
        let p = Pending::default();
        assert!(p.push_chunk("nope", true, 0, 1, String::new()).is_err());
        let (id, _rx) = p.register();
        p.push_chunk(&id, true, 0, 3, "a".into()).unwrap();
        assert!(p.push_chunk(&id, true, 1, 2, "b".into()).is_err());
    }

    #[test]
    fn cancel_all_fails_everything() {
        let p = Pending::default();
        let (_a, mut ra) = p.register();
        let (_b, mut rb) = p.register();
        p.cancel_all("context changed");
        assert_eq!(ra.try_recv().unwrap(), Outcome::Aborted("context changed".into()));
        assert_eq!(rb.try_recv().unwrap(), Outcome::Aborted("context changed".into()));
    }
}
