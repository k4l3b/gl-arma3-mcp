//! In-flight executions waiting for their result from the game.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tokio::sync::oneshot;

use crate::chunks::ChunkAssembler;
use crate::guard;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The result, and the Script errors the Exec survived (one formatted entry each).
    Ok { result: String, script_errors: Vec<String> },
    /// The game reported an error.
    Err(String),
    /// The bridge gave up on the Exec (e.g. "context changed").
    Aborted(String),
}

struct Entry {
    tx: oneshot::Sender<Outcome>,
    /// Created on the first result chunk: (total, assembler).
    assembly: Option<(u32, ChunkAssembler)>,
    /// Survived Script errors, sent by the Addon before the result.
    script_errors: Vec<String>,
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
        guard::lock(&self.map)
            .insert(id.clone(), Entry { tx, assembly: None, script_errors: Vec::new() });
        (id, rx)
    }

    /// Stores one Script error the Exec survived; it is delivered with the result.
    pub fn push_script_error(&self, id: &str, text: String) -> Result<(), String> {
        let mut map = guard::lock(&self.map);
        let entry = map.get_mut(id).ok_or_else(|| format!("unknown execution id {id}"))?;
        entry.script_errors.push(text);
        Ok(())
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
        let mut map = guard::lock(&self.map);
        let entry = map.get_mut(id).ok_or_else(|| format!("unknown execution id {id}"))?;
        let (expected, assembler) = match &mut entry.assembly {
            Some(assembly) => assembly,
            empty => empty.insert((total, ChunkAssembler::new(total).map_err(|e| e.to_string())?)),
        };
        if *expected != total {
            return Err(format!("chunk total changed from {expected} to {total}"));
        }
        let Some(full) = assembler.push(index, data).map_err(|e| e.to_string())? else {
            return Ok(());
        };
        let entry = map.remove(id).expect("entry exists");
        // An aborted Exec carries its survived errors inside its error text.
        let outcome = if ok {
            Outcome::Ok { result: full, script_errors: entry.script_errors }
        } else {
            Outcome::Err(full)
        };
        // The receiver may have timed out already; that is fine.
        let _ = entry.tx.send(outcome);
        Ok(())
    }

    pub fn remove(&self, id: &str) -> bool {
        guard::lock(&self.map).remove(id).is_some()
    }

    pub fn cancel_all(&self, reason: &str) {
        let drained: Vec<Entry> = guard::lock(&self.map).drain().map(|(_, e)| e).collect();
        for entry in drained {
            let _ = entry.tx.send(Outcome::Aborted(reason.to_string()));
        }
    }

    /// Poisons the map, as a panic while holding it would.
    #[cfg(test)]
    pub fn poison(&self) {
        guard::poison_mutex(&self.map);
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
        assert_eq!(
            rx.try_recv().unwrap(),
            Outcome::Ok { result: "ab".into(), script_errors: vec![] }
        );
        assert!(!p.remove(&id), "completed entries are removed");
    }

    #[test]
    fn script_errors_arrive_with_the_result_in_order() {
        let p = Pending::default();
        let (id, mut rx) = p.register();
        p.push_script_error(&id, "first".into()).unwrap();
        p.push_script_error(&id, "second".into()).unwrap();
        assert!(rx.try_recv().is_err(), "a Script error alone does not complete the Exec");
        p.push_chunk(&id, true, 0, 1, "nil".into()).unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            Outcome::Ok {
                result: "nil".into(),
                script_errors: vec!["first".into(), "second".into()]
            }
        );
    }

    #[test]
    fn script_error_for_unknown_id_is_error() {
        let p = Pending::default();
        assert!(p.push_script_error("e9", "x".into()).is_err());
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

    #[test]
    fn a_total_out_of_range_is_rejected_and_the_exec_stays_pending() {
        let p = Pending::default();
        let (id, mut rx) = p.register();
        let err = p.push_chunk(&id, true, 0, 4_000_000_000, "a".into()).unwrap_err();
        assert_eq!(err, "chunk total 4000000000 out of range (1..=65536)");
        assert_eq!(
            p.push_chunk(&id, true, 0, 0, "a".into()).unwrap_err(),
            "chunk total 0 out of range (1..=65536)"
        );
        p.push_chunk(&id, true, 0, 1, "a".into()).unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            Outcome::Ok { result: "a".into(), script_errors: vec![] }
        );
    }

    #[test]
    fn a_poisoned_map_keeps_working() {
        let p = Pending::default();
        let (id, mut rx) = p.register();
        p.poison();
        p.push_script_error(&id, "first".into()).unwrap();
        p.push_chunk(&id, true, 0, 1, "nil".into()).unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            Outcome::Ok { result: "nil".into(), script_errors: vec!["first".into()] }
        );
        let (_b, mut rb) = p.register();
        assert!(!p.remove("e99"));
        p.cancel_all("context changed");
        assert_eq!(rb.try_recv().unwrap(), Outcome::Aborted("context changed".into()));
    }
}
