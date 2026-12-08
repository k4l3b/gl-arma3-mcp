//! Splitting payloads that exceed Arma's callback/argument size limits.

/// Max bytes per `ExtensionCallback` Chunk (Extension -> Addon). Measured in issue #69 (Arma 3 2.22): callbacks up to 282 KB arrive intact, and
/// `parseSimpleArray` of a 64 KB one costs about 0.18 ms on the game thread. The size is half the limit
/// capped at 64 KB, so the cost of each callback stays bounded (several can arrive in one frame). The
/// Addon's argument size (`GLMCP_MAX_ARG_CHUNK` in `addons/main/script_component.hpp`) was measured
/// separately.
pub const MAX_CALLBACK_CHUNK: usize = 65536;

/// Payload budget per callback chunk: leaves room for the array framing, the id,
/// mode, index and total that travel in the same callback.
pub const CALLBACK_PAYLOAD_BUDGET: usize = MAX_CALLBACK_CHUNK - 256;

/// Splits `s` without breaking UTF-8 characters, measuring each piece as it will be serialized
/// into an SQF string by arma-rs (every `"` is doubled), so `len + quotes <= max_escaped_bytes`.
/// Always returns at least one (possibly empty) piece.
pub fn split_escaped(s: &str, max_escaped_bytes: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut size = 0;
    for c in s.chars() {
        let w = if c == '"' { 2 } else { c.len_utf8() };
        if size + w > max_escaped_bytes && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
            size = 0;
        }
        current.push(c);
        size += w;
    }
    parts.push(current);
    parts
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChunkError {
    IndexOutOfRange { index: u32, total: u32 },
    Duplicate(u32),
    TotalOutOfRange(u32),
}

impl std::fmt::Display for ChunkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChunkError::IndexOutOfRange { index, total } => {
                write!(f, "chunk index {index} out of range (total {total})")
            }
            ChunkError::Duplicate(i) => write!(f, "duplicate chunk {i}"),
            ChunkError::TotalOutOfRange(total) => {
                write!(f, "chunk total {total} out of range (1..={MAX_CHUNKS})")
            }
        }
    }
}

/// Most chunks one result may come in. `total` comes from SQF and sizes an allocation, and a
/// failed allocation aborts the game (ADR-0011), so it is capped: about 100 times the most a
/// real result needs (SQF strings top out near 10 M characters, ~16 300 per chunk).
pub const MAX_CHUNKS: u32 = 65_536;

/// Reassembles chunks that may arrive out of order.
#[derive(Debug)]
pub struct ChunkAssembler {
    parts: Vec<Option<String>>,
    received: u32,
}

impl ChunkAssembler {
    /// Fails for a `total` of 0 (it could never complete) or over [`MAX_CHUNKS`].
    pub fn new(total: u32) -> Result<Self, ChunkError> {
        if !(1..=MAX_CHUNKS).contains(&total) {
            return Err(ChunkError::TotalOutOfRange(total));
        }
        Ok(Self { parts: vec![None; total as usize], received: 0 })
    }

    /// Stores a chunk; returns the full payload once every chunk has arrived.
    pub fn push(&mut self, index: u32, data: String) -> Result<Option<String>, ChunkError> {
        let total = self.parts.len() as u32;
        let slot = self
            .parts
            .get_mut(index as usize)
            .ok_or(ChunkError::IndexOutOfRange { index, total })?;
        if slot.is_some() {
            return Err(ChunkError::Duplicate(index));
        }
        *slot = Some(data);
        self.received += 1;
        if self.received < total {
            return Ok(None);
        }
        Ok(Some(self.parts.iter_mut().filter_map(Option::take).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_respects_utf8() {
        let parts = split_escaped("ññññ", 3);
        assert!(parts.iter().all(|p| p.len() <= 3));
        assert_eq!(parts.concat(), "ññññ");
    }

    #[test]
    fn split_large_roundtrip() {
        let unit = "a\"b\nñ";
        let s = unit.repeat(200_000 / unit.len());
        let parts = split_escaped(&s, 8192);
        assert!(parts.len() > 1);
        assert!(parts.iter().all(|p| p.len() + p.matches('"').count() <= 8192));
        assert_eq!(parts.concat(), s);
    }

    #[test]
    fn split_escaped_budgets_doubled_quotes() {
        // arma-rs doubles every '"' when it serializes the callback array.
        let s = format!("{}ñ{}", "\"".repeat(10_000), "x".repeat(5_000));
        let parts = split_escaped(&s, 1000);
        assert!(parts.iter().all(|p| p.len() + p.matches('"').count() <= 1000));
        assert_eq!(parts.concat(), s);
        assert!(parts.len() >= 25);
    }

    #[test]
    fn split_empty() {
        assert_eq!(split_escaped("", 10), vec![String::new()]);
    }

    #[test]
    fn assembler_out_of_order() {
        let mut a = ChunkAssembler::new(3).unwrap();
        assert_eq!(a.push(2, "c".into()).unwrap(), None);
        assert_eq!(a.push(0, "a".into()).unwrap(), None);
        assert_eq!(a.push(1, "b".into()).unwrap(), Some("abc".into()));
    }

    #[test]
    fn assembler_rejects_duplicate_and_out_of_range() {
        let mut a = ChunkAssembler::new(2).unwrap();
        a.push(0, "a".into()).unwrap();
        assert_eq!(a.push(0, "a".into()), Err(ChunkError::Duplicate(0)));
        assert_eq!(a.push(2, "x".into()), Err(ChunkError::IndexOutOfRange { index: 2, total: 2 }));
    }

    #[test]
    fn assembler_rejects_a_total_out_of_range() {
        assert_eq!(ChunkAssembler::new(0).unwrap_err(), ChunkError::TotalOutOfRange(0));
        let over = ChunkAssembler::new(MAX_CHUNKS + 1).unwrap_err();
        assert_eq!(over.to_string(), "chunk total 65537 out of range (1..=65536)");
        assert!(ChunkAssembler::new(MAX_CHUNKS).is_ok());
    }
}
