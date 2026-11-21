//! What keeps a panic from reaching Arma (ADR-0011).
//!
//! arma-rs does not catch panics, and a panic unwinding out of its `extern "C"` entry points
//! aborts the game. Commands run their body through [`catch`], and every lock goes through
//! [`lock`]/[`read`]/[`write`], which take the data back from a poisoned lock instead of
//! panicking: the guarded data is always a whole `Option` or independent map entries, so a
//! panic elsewhere never leaves it half-updated.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Longest panic message put in a reply, in characters.
const MAX_MESSAGE_CHARS: usize = 200;

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read<T>(l: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    l.read().unwrap_or_else(PoisonError::into_inner)
}

pub fn write<T>(l: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    l.write().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `body`; a panic becomes `Err` with its message, ready to put in a reply.
pub fn catch<R>(body: impl FnOnce() -> R) -> Result<R, String> {
    // Unwind safety: the state `body` touches is behind the recovering locks above.
    catch_unwind(AssertUnwindSafe(body)).map_err(message)
}

/// The panic's message, cut to [`MAX_MESSAGE_CHARS`], with `;` replaced by `,` so it cannot
/// pass for one of `ready`'s `;`-separated reply flags.
fn message(payload: Box<dyn Any + Send>) -> String {
    let text = match payload.downcast::<String>() {
        Ok(s) => *s,
        Err(payload) => match payload.downcast::<&'static str>() {
            Ok(s) => (*s).to_string(),
            Err(_) => "unknown panic".to_string(),
        },
    };
    text.chars().take(MAX_MESSAGE_CHARS).map(|c| if c == ';' { ',' } else { c }).collect()
}

/// Poisons `m`: a thread panics while holding it.
#[cfg(test)]
pub fn poison_mutex<T: Send>(m: &Mutex<T>) {
    std::thread::scope(|s| {
        let _ = s
            .spawn(|| {
                let _guard = m.lock();
                panic!("poisoning on purpose");
            })
            .join();
    });
    assert!(m.is_poisoned());
}

/// Poisons `l`: a thread panics while holding its write lock.
#[cfg(test)]
pub fn poison_rwlock<T: Send + Sync>(l: &RwLock<T>) {
    std::thread::scope(|s| {
        let _ = s
            .spawn(|| {
                let _guard = l.write();
                panic!("poisoning on purpose");
            })
            .join();
    });
    assert!(l.is_poisoned());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_recover_after_poisoning() {
        let m = Mutex::new(Some(1));
        poison_mutex(&m);
        *lock(&m) = Some(2);
        assert_eq!(*lock(&m), Some(2));

        let l = RwLock::new(Some(1));
        poison_rwlock(&l);
        *write(&l) = Some(2);
        assert_eq!(*read(&l), Some(2));
    }

    #[test]
    fn catch_passes_the_value_through() {
        assert_eq!(catch(|| 42), Ok(42));
    }

    #[test]
    fn catch_turns_a_panic_into_its_message() {
        assert_eq!(catch(|| panic!("boom")), Err::<(), _>("boom".into()));
        let n = 7;
        assert_eq!(catch(|| panic!("boom {n}")), Err::<(), _>("boom 7".into()));
        let r: Result<(), _> = catch(|| std::panic::panic_any(3));
        assert_eq!(r, Err("unknown panic".into()));
    }

    #[test]
    fn panic_message_is_cut_and_never_looks_like_a_flag() {
        let long = "ñ".repeat(500);
        let r: Result<(), _> = catch(|| panic!("{long}"));
        assert_eq!(r.unwrap_err().chars().count(), MAX_MESSAGE_CHARS);
        let r: Result<(), _> = catch(|| panic!("a;addon-mismatch:x"));
        assert_eq!(r, Err("a,addon-mismatch:x".into()));
    }
}
