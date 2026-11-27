use std::time::{Duration, Instant};

pub const MAX_LINE_BYTES: usize = 64 * 1024;
pub const MAX_COALESCED_BYTES: usize = 16 * 1024;
const COALESCE_IDLE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawLogLine {
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub had_invalid_utf8: bool,
}

pub struct RawLineDecoder {
    pending: Vec<u8>,
    truncated: bool,
    discarding_until_newline: bool,
}

impl RawLineDecoder {
    pub fn new() -> Self {
        Self {
            pending: Vec::new(),
            truncated: false,
            discarding_until_newline: false,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<RawLogLine> {
        if bytes.is_empty() {
            return Vec::new();
        }
        let mut output = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if self.discarding_until_newline {
                    self.discarding_until_newline = false;
                    if self.truncated {
                        output.push(self.finish_line());
                    }
                    continue;
                }
                if !self.pending.is_empty() || self.truncated {
                    output.push(self.finish_line());
                }
                continue;
            }
            if self.discarding_until_newline {
                continue;
            }
            if self.pending.len() >= MAX_LINE_BYTES {
                self.truncated = true;
                self.discarding_until_newline = true;
                continue;
            }
            self.pending.push(byte);
        }
        output
    }

    pub fn finish(&mut self) -> Option<RawLogLine> {
        if self.pending.is_empty() && !self.truncated {
            return None;
        }
        Some(self.finish_line())
    }

    fn finish_line(&mut self) -> RawLogLine {
        let mut bytes = std::mem::take(&mut self.pending);
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        let truncated = self.truncated;
        self.truncated = false;
        self.discarding_until_newline = false;
        RawLogLine {
            had_invalid_utf8: std::str::from_utf8(&bytes).is_err(),
            bytes,
            truncated,
        }
    }
}

impl Default for RawLineDecoder {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CoalescedLog {
    pub source_sequence_start: u64,
    pub source_sequence_end: u64,
    pub bytes: Vec<u8>,
    pub truncated: bool,
}

#[derive(Default)]
pub struct LogCoalescer {
    bytes: Vec<u8>,
    source_sequence_start: Option<u64>,
    source_sequence_end: u64,
    truncated: bool,
    last_push_at: Option<Instant>,
}

impl LogCoalescer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, source_sequence: u64, line: RawLogLine) -> Option<CoalescedLog> {
        let would_exceed = !self.bytes.is_empty()
            && self
                .bytes
                .len()
                .saturating_add(1)
                .saturating_add(line.bytes.len())
                > MAX_COALESCED_BYTES;
        let mut ready = would_exceed.then(|| self.take()).flatten();

        if self.bytes.is_empty() {
            self.source_sequence_start = Some(source_sequence);
        } else {
            self.bytes.push(b'\n');
        }
        self.bytes.extend_from_slice(&line.bytes);
        self.source_sequence_end = source_sequence;
        self.truncated |= line.truncated;
        self.last_push_at = Some(Instant::now());

        if ready.is_none() && self.bytes.len() >= MAX_COALESCED_BYTES {
            ready = self.take();
        }
        ready
    }

    pub fn idle_flush_due(&self, now: Instant) -> bool {
        self.last_push_at.is_some_and(|last_push| {
            !self.bytes.is_empty() && now.duration_since(last_push) >= COALESCE_IDLE
        })
    }

    pub fn take(&mut self) -> Option<CoalescedLog> {
        let source_sequence_start = self.source_sequence_start.take()?;
        let output = CoalescedLog {
            source_sequence_start,
            source_sequence_end: self.source_sequence_end,
            bytes: std::mem::take(&mut self.bytes),
            truncated: self.truncated,
        };
        self.source_sequence_end = 0;
        self.truncated = false;
        self.last_push_at = None;
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiline_output_is_preserved_as_separate_lines() {
        let mut decoder = RawLineDecoder::new();
        let lines = decoder.push(b"first line\r\nsecond line\n");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].bytes, b"first line");
        assert_eq!(lines[1].bytes, b"second line");
        assert!(!lines[0].had_invalid_utf8);
        assert!(!lines[1].had_invalid_utf8);
    }

    #[test]
    fn invalid_utf8_is_marked_and_survives_lossy_conversion() {
        let mut decoder = RawLineDecoder::new();
        let lines = decoder.push(b"token=secret\xFFtail\n");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].had_invalid_utf8);
        assert!(String::from_utf8_lossy(&lines[0].bytes).contains('\u{FFFD}'));
    }

    #[test]
    fn multibyte_codepoints_can_cross_chunks() {
        let mut decoder = RawLineDecoder::new();
        assert!(decoder.push(b"starter\xE4").is_empty());
        let lines = decoder.push(b"\xB8\xAD\n");
        assert_eq!(lines.len(), 1);
        assert_eq!(
            String::from_utf8(lines[0].bytes.clone()).unwrap(),
            "starter中"
        );
        assert!(!lines[0].had_invalid_utf8);
    }

    #[test]
    fn overlong_lines_are_marked_truncated_at_a_fixed_bound() {
        let mut decoder = RawLineDecoder::new();
        let mut line = vec![b'a'; MAX_LINE_BYTES + 10];
        line.push(b'\n');
        let lines = decoder.push(&line);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].truncated);
        assert_eq!(lines[0].bytes.len(), MAX_LINE_BYTES);
    }

    #[test]
    fn trailing_line_is_emitted_at_eof() {
        let mut decoder = RawLineDecoder::new();
        assert!(decoder.push(b"last line").is_empty());
        let line = decoder.finish().expect("trailing line");
        assert_eq!(line.bytes, b"last line");
    }

    #[test]
    fn coalescer_preserves_physical_newlines_for_multiline_redaction() {
        let mut coalescer = LogCoalescer::new();
        assert!(
            coalescer
                .push(
                    1,
                    RawLogLine {
                        bytes: b"Authorization: Bearer secret".to_vec(),
                        truncated: false,
                        had_invalid_utf8: false,
                    },
                )
                .is_none()
        );
        assert!(
            coalescer
                .push(
                    2,
                    RawLogLine {
                        bytes: b"  folded-secret".to_vec(),
                        truncated: false,
                        had_invalid_utf8: false,
                    },
                )
                .is_none()
        );
        let excerpt = coalescer.take().expect("coalesced excerpt");
        assert_eq!(excerpt.source_sequence_start, 1);
        assert_eq!(excerpt.source_sequence_end, 2);
        assert_eq!(
            excerpt.bytes,
            b"Authorization: Bearer secret\n  folded-secret"
        );
    }

    #[test]
    fn coalescer_flushes_an_oversized_single_line_without_splitting_it() {
        let mut coalescer = LogCoalescer::new();
        let line = vec![b'a'; MAX_COALESCED_BYTES + 1];
        let excerpt = coalescer
            .push(
                1,
                RawLogLine {
                    bytes: line.clone(),
                    truncated: true,
                    had_invalid_utf8: false,
                },
            )
            .expect("oversized line should flush immediately");
        assert_eq!(excerpt.bytes, line);
        assert!(excerpt.truncated);
    }
}
