use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{SecondsFormat, Utc};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::process::ChildStderr;

use crate::operations_contract::{HostAgentLogChunk, HostAgentLogPage};
use crate::redaction::redact_text;

const DEFAULT_MAX_BYTES: usize = 1024 * 1024;
const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_COALESCED_BYTES: usize = 16 * 1024;
const COALESCE_IDLE: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub struct AppServerLogRelay {
    inner: Arc<Mutex<RelayState>>,
}

struct RelayState {
    items: VecDeque<RelayItem>,
    next_sequence: u64,
    dropped_bytes: u64,
    max_bytes: usize,
}

struct RelayItem {
    chunk: HostAgentLogChunk,
    raw_bytes: usize,
}

impl AppServerLogRelay {
    pub fn new() -> Self {
        Self::with_max_bytes(DEFAULT_MAX_BYTES)
    }

    pub fn with_max_bytes(max_bytes: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RelayState {
                items: VecDeque::new(),
                next_sequence: 0,
                dropped_bytes: 0,
                max_bytes: max_bytes.max(1),
            })),
        }
    }

    pub fn attach_stderr(&self, stderr: ChildStderr, generation: String) {
        let relay = self.clone();
        tokio::spawn(async move {
            let mut decoder = RelayLineDecoder::new();
            let mut coalescer = RelayCoalescer::new();
            let mut stderr = stderr;
            let mut buffer = vec![0_u8; 16 * 1024];
            let mut flush_tick = tokio::time::interval(Duration::from_millis(25));
            flush_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    read = stderr.read(&mut buffer) => match read {
                        Ok(0) => break,
                        Ok(count) => {
                            for line in decoder.push(&buffer[..count]) {
                                if let Some(line) = coalescer.push(line) {
                                    relay.push_line(&generation, line);
                                }
                            }
                        }
                        Err(_) => break,
                    },
                    _ = flush_tick.tick() => {
                        if coalescer.idle_flush_due(Instant::now())
                            && let Some(line) = coalescer.take()
                        {
                            relay.push_line(&generation, line);
                        }
                    }
                }
            }
            if let Some(line) = decoder.finish()
                && let Some(line) = coalescer.push(line)
            {
                relay.push_line(&generation, line);
            }
            if let Some(line) = coalescer.take() {
                relay.push_line(&generation, line);
            }
        });
    }

    pub fn push_line(&self, generation: &str, line: RelayLine) {
        // Redact here, before the bounded relay stores or serves the bytes.
        // The Supervisor repeats redaction as defense in depth.
        let redacted = redact_text(&String::from_utf8_lossy(&line.bytes)).into_bytes();
        let mut state = self.inner.lock().expect("app-server log relay poisoned");
        state.next_sequence = state.next_sequence.saturating_add(1);
        let sequence = state.next_sequence;
        let chunk = HostAgentLogChunk {
            sequence,
            generation: generation.to_string(),
            bytes_base64: STANDARD.encode(&redacted),
            occurred_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            truncated: line.truncated,
            had_invalid_utf8: line.had_invalid_utf8,
            gap: false,
            gap_reason: None,
            dropped_bytes: None,
        };
        state.items.push_back(RelayItem {
            raw_bytes: redacted.len(),
            chunk,
        });
        state.enforce_bound();
    }

    pub fn page(&self, after: u64, limit: usize) -> HostAgentLogPage {
        let state = self.inner.lock().expect("app-server log relay poisoned");
        let oldest_retained_sequence = state.items.front().map(|item| item.chunk.sequence);
        let high_water_sequence = state.next_sequence;
        let oldest = oldest_retained_sequence.unwrap_or(0);
        let gap = after > high_water_sequence
            || (oldest > 0 && after.saturating_add(1) < oldest)
            || (state.items.is_empty() && state.dropped_bytes > 0 && after < high_water_sequence);
        let items = if after > high_water_sequence {
            Vec::new()
        } else {
            state
                .items
                .iter()
                .filter(|item| item.chunk.sequence > after)
                .take(limit.max(1))
                .map(|item| item.chunk.clone())
                .collect()
        };
        HostAgentLogPage {
            items,
            high_water_sequence,
            oldest_retained_sequence,
            gap,
            dropped_bytes: state.dropped_bytes,
        }
    }
}

impl Default for AppServerLogRelay {
    fn default() -> Self {
        Self::new()
    }
}

impl RelayState {
    fn enforce_bound(&mut self) {
        let mut total = self.items.iter().map(|item| item.raw_bytes).sum::<usize>();
        while total > self.max_bytes {
            let Some(item) = self.items.pop_front() else {
                break;
            };
            total = total.saturating_sub(item.raw_bytes);
            self.dropped_bytes = self.dropped_bytes.saturating_add(item.raw_bytes as u64);
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelayLine {
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub had_invalid_utf8: bool,
}

struct RelayLineDecoder {
    pending: Vec<u8>,
    truncated: bool,
    discarding: bool,
}

#[derive(Default)]
struct RelayCoalescer {
    bytes: Vec<u8>,
    truncated: bool,
    last_push_at: Option<Instant>,
}

impl RelayCoalescer {
    fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, line: RelayLine) -> Option<RelayLine> {
        let would_exceed = !self.bytes.is_empty()
            && self
                .bytes
                .len()
                .saturating_add(1)
                .saturating_add(line.bytes.len())
                > MAX_COALESCED_BYTES;
        let mut ready = would_exceed.then(|| self.take()).flatten();

        if !self.bytes.is_empty() {
            self.bytes.push(b'\n');
        }
        self.bytes.extend_from_slice(&line.bytes);
        self.truncated |= line.truncated;
        self.last_push_at = Some(Instant::now());

        if ready.is_none() && self.bytes.len() >= MAX_COALESCED_BYTES {
            ready = self.take();
        }
        ready
    }

    fn idle_flush_due(&self, now: Instant) -> bool {
        self.last_push_at.is_some_and(|last_push| {
            !self.bytes.is_empty() && now.duration_since(last_push) >= COALESCE_IDLE
        })
    }

    fn take(&mut self) -> Option<RelayLine> {
        if self.bytes.is_empty() && !self.truncated {
            return None;
        }
        let bytes = std::mem::take(&mut self.bytes);
        let truncated = self.truncated;
        self.truncated = false;
        self.last_push_at = None;
        Some(RelayLine {
            had_invalid_utf8: std::str::from_utf8(&bytes).is_err(),
            bytes,
            truncated,
        })
    }
}

impl RelayLineDecoder {
    fn new() -> Self {
        Self {
            pending: Vec::new(),
            truncated: false,
            discarding: false,
        }
    }

    fn push(&mut self, bytes: &[u8]) -> Vec<RelayLine> {
        let mut output = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if self.discarding {
                    self.discarding = false;
                    if self.truncated {
                        output.push(self.finish_line());
                    }
                } else if !self.pending.is_empty() || self.truncated {
                    output.push(self.finish_line());
                }
                continue;
            }
            if self.discarding {
                continue;
            }
            if self.pending.len() >= MAX_LINE_BYTES {
                self.truncated = true;
                self.discarding = true;
                continue;
            }
            self.pending.push(byte);
        }
        output
    }

    fn finish(&mut self) -> Option<RelayLine> {
        (!self.pending.is_empty() || self.truncated).then(|| self.finish_line())
    }

    fn finish_line(&mut self) -> RelayLine {
        let mut bytes = std::mem::take(&mut self.pending);
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        let truncated = self.truncated;
        self.truncated = false;
        self.discarding = false;
        RelayLine {
            had_invalid_utf8: std::str::from_utf8(&bytes).is_err(),
            bytes,
            truncated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relay_keeps_invalid_utf8_and_reports_buffer_gap() {
        let relay = AppServerLogRelay::with_max_bytes(10);
        let mut decoder = RelayLineDecoder::new();
        let lines = decoder.push(b"token=\xFF\nsecond\nthird\n");
        for line in lines {
            relay.push_line("generation-1", line);
        }
        let page = relay.page(0, 10);
        assert!(page.gap);
        assert!(page.dropped_bytes > 0);
        assert!(
            !page.items.is_empty(),
            "retained lines must accompany a gap"
        );
        assert!(page.items.len() < 3);
        let consumed = page.items.last().expect("retained line").sequence;
        let next = relay.page(consumed, 10);
        assert!(next.gap || !next.items.is_empty() || consumed == next.high_water_sequence);
        let latest = relay.page(page.high_water_sequence, 10);
        assert!(!latest.gap);
        assert!(latest.items.is_empty());
    }

    #[test]
    fn relay_excludes_stdout_by_construction_and_retains_final_partial_line() {
        let relay = AppServerLogRelay::new();
        let mut decoder = RelayLineDecoder::new();
        assert!(decoder.push(b"stderr final").is_empty());
        let line = decoder.finish().expect("final line");
        relay.push_line("generation-1", line);
        let page = relay.page(0, 10);
        assert_eq!(page.items.len(), 1);
        assert_eq!(
            STANDARD
                .decode(page.items[0].bytes_base64.as_bytes())
                .unwrap(),
            b"stderr final"
        );
    }

    #[test]
    fn relay_redacts_folded_sensitive_headers_before_base64_encoding() {
        let mut coalescer = RelayCoalescer::new();
        assert!(
            coalescer
                .push(RelayLine {
                    bytes: b"Authorization: Bearer secret".to_vec(),
                    truncated: false,
                    had_invalid_utf8: false,
                })
                .is_none()
        );
        assert!(
            coalescer
                .push(RelayLine {
                    bytes: b"  folded-secret".to_vec(),
                    truncated: false,
                    had_invalid_utf8: false,
                })
                .is_none()
        );
        let line = coalescer.take().expect("coalesced relay chunk");
        let relay = AppServerLogRelay::new();
        relay.push_line("generation-1", line);
        let page = relay.page(0, 10);
        let decoded = STANDARD
            .decode(page.items[0].bytes_base64.as_bytes())
            .expect("relay base64");
        let decoded = String::from_utf8(decoded).expect("redacted relay output is UTF-8");
        assert!(!decoded.contains("secret"));
        assert!(decoded.contains("<redacted>"));
        assert!(decoded.contains("Authorization:"));
    }

    #[test]
    fn relay_redacts_invalid_utf8_lines_without_relaying_raw_bytes() {
        let relay = AppServerLogRelay::new();
        let mut decoder = RelayLineDecoder::new();
        let lines = decoder.push(b"Authorization: Bearer invalid-\xFF-secret\n");

        for line in lines {
            relay.push_line("generation-1", line);
        }

        let page = relay.page(0, 10);
        assert!(page.items[0].had_invalid_utf8);
        let decoded = STANDARD
            .decode(page.items[0].bytes_base64.as_bytes())
            .expect("relay base64");
        assert!(std::str::from_utf8(&decoded).is_ok());
        let decoded = String::from_utf8(decoded).expect("relay output is UTF-8");
        assert!(!decoded.contains("invalid-"));
        assert!(!decoded.contains("-secret"));
        assert!(decoded.contains("<redacted>"));
    }

    #[test]
    fn relay_redaction_retains_bounded_line_truncation_marker() {
        let relay = AppServerLogRelay::new();
        let mut line = vec![b'a'; MAX_LINE_BYTES];
        line.extend_from_slice(b" password=leaked");
        relay.push_line(
            "generation-1",
            RelayLine {
                bytes: line,
                truncated: true,
                had_invalid_utf8: false,
            },
        );

        let page = relay.page(0, 10);
        assert!(page.items[0].truncated);
        let decoded = STANDARD
            .decode(page.items[0].bytes_base64.as_bytes())
            .expect("relay base64");
        let decoded = String::from_utf8(decoded).expect("relay output is UTF-8");
        assert!(!decoded.contains("leaked"));
        assert!(decoded.contains("<redacted>"));
    }
}
