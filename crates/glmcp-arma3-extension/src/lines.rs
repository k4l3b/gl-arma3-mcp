//! Reading a connection's lines (its `hello`, then its Session's requests) with a size cap, so
//! whoever reaches the port can't make the Extension buffer a line of any length inside Arma's
//! process.

use std::io;

use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};

/// Why a line could not be read.
#[derive(Debug)]
pub enum LineError {
    /// The line went past the cap; reading stopped there, so the stream is mid-line.
    TooLong,
    Io(io::Error),
}

/// Reads `\n`-terminated lines, each capped in bytes.
pub struct LineReader<R> {
    inner: BufReader<R>,
}

impl<R: AsyncRead + Unpin> LineReader<R> {
    pub fn new(reader: R) -> Self {
        Self { inner: BufReader::new(reader) }
    }

    /// The next line without its `\n` (or `\r\n`); `None` at the end of the stream. `max` caps
    /// the line's bytes, its `\r\n` or `\n` left out: past it, reading stops and the line is
    /// [`LineError::TooLong`], having buffered no more than `max + 1` bytes of it.
    ///
    /// Not cancel-safe: dropping the future mid-line loses the part already read, so don't
    /// race it in a `select!` against anything that lets the Session go on reading.
    pub async fn next_line(&mut self, max: usize) -> Result<Option<String>, LineError> {
        let mut line = Vec::new();
        loop {
            let available = self.inner.fill_buf().await.map_err(LineError::Io)?;
            if available.is_empty() {
                if line.is_empty() {
                    return Ok(None);
                }
                // No `\n` came, so a last `\r` is part of the line.
                if line.len() > max {
                    return Err(LineError::TooLong);
                }
                break;
            }
            let newline = available.iter().position(|&b| b == b'\n');
            let take = newline.unwrap_or(available.len());
            // A `\r` read last may be the start of the line's `\r\n`: not counted yet.
            let last = if take > 0 { available.get(take - 1) } else { line.last() };
            if line.len() + take - usize::from(last == Some(&b'\r')) > max {
                return Err(LineError::TooLong);
            }
            line.extend_from_slice(&available[..take]);
            self.inner.consume(take + usize::from(newline.is_some()));
            if newline.is_some() {
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                break;
            }
        }
        String::from_utf8(line)
            .map(Some)
            .map_err(|e| LineError::Io(io::Error::new(io::ErrorKind::InvalidData, e)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read_all(input: &[u8], max: usize) -> Vec<Result<Option<String>, String>> {
        let mut r = LineReader::new(input);
        let mut out = vec![];
        loop {
            let line = r.next_line(max).await.map_err(|e| format!("{e:?}"));
            let end = !matches!(line, Ok(Some(_)));
            out.push(line);
            if end {
                return out;
            }
        }
    }

    #[tokio::test]
    async fn a_line_at_the_cap_is_read_one_byte_more_is_too_long() {
        assert_eq!(read_all(b"abcd\n", 4).await, [Ok(Some("abcd".into())), Ok(None)]);
        assert_eq!(read_all(b"abcde\n", 4).await, [Err("TooLong".into())]);
    }

    #[tokio::test]
    async fn the_cap_leaves_out_the_line_ending() {
        assert_eq!(read_all(b"abcd\r\n", 4).await, [Ok(Some("abcd".into())), Ok(None)]);
        assert_eq!(read_all(b"abcd\rx\n", 4).await, [Err("TooLong".into())]);
        assert_eq!(read_all(b"abcd\r", 4).await, [Err("TooLong".into())]);
    }

    #[tokio::test]
    async fn a_last_line_without_newline_is_still_read() {
        assert_eq!(
            read_all(b"a\nb", 10).await,
            [Ok(Some("a".into())), Ok(Some("b".into())), Ok(None)]
        );
    }

    #[tokio::test]
    async fn invalid_utf8_is_an_error() {
        let lines = read_all(b"\xff\n", 10).await;
        assert!(matches!(&lines[..], [Err(e)] if e.contains("InvalidData")), "{lines:?}");
    }

    #[tokio::test]
    async fn the_cap_holds_across_reads_and_without_a_newline() {
        // Longer than the reader's 8 KiB buffer, so the line arrives over several reads.
        let long = vec![b'x'; 20_000];
        assert_eq!(read_all(&long, 16_384).await, [Err("TooLong".into())]);
        let mut at_cap = vec![b'x'; 16_384];
        at_cap.push(b'\n');
        assert_eq!(read_all(&at_cap, 16_384).await[0], Ok(Some("x".repeat(16_384))));
    }

    #[tokio::test]
    async fn crlf_is_stripped() {
        assert_eq!(
            read_all(b"a\r\nb\n", 10).await,
            [Ok(Some("a".into())), Ok(Some("b".into())), Ok(None)]
        );
    }
}
