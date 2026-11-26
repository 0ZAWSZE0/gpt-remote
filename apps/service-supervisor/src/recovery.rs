use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecoveryDecision {
    Attempt { attempt: u8, delay: Duration },
    Exhausted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecoveryPolicy {
    delays: [Duration; 3],
    window: Duration,
    healthy_reset: Duration,
}

impl RecoveryPolicy {
    pub fn new(delays: [Duration; 3], window: Duration, healthy_reset: Duration) -> Self {
        Self {
            delays,
            window,
            healthy_reset,
        }
    }

    pub fn decide(&self, now_ms: u64, attempts_ms: &[u64]) -> RecoveryDecision {
        let window_ms = self.window.as_millis().min(u64::MAX as u128) as u64;
        let recent = attempts_ms
            .iter()
            .copied()
            .filter(|attempt| *attempt <= now_ms && now_ms.saturating_sub(*attempt) <= window_ms)
            .count();
        if recent >= self.delays.len() {
            return RecoveryDecision::Exhausted;
        }
        RecoveryDecision::Attempt {
            attempt: (recent + 1) as u8,
            delay: self.delays[recent],
        }
    }

    pub fn health_reset_due(&self, healthy_since_ms: u64, now_ms: u64) -> bool {
        let reset_ms = self.healthy_reset.as_millis().min(u64::MAX as u128) as u64;
        now_ms.saturating_sub(healthy_since_ms) >= reset_ms
    }
}
