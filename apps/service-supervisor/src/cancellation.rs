use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CancelOutcome {
    Cancelled,
    TooLate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CancellationPhase {
    PreMutation,
    Claimed,
    Cancelled,
}

#[derive(Clone)]
pub struct OperationCancellationRegistry {
    entries: Arc<Mutex<HashMap<String, CancellationPhase>>>,
    mutation_delay: Duration,
}

impl OperationCancellationRegistry {
    pub fn from_env() -> Self {
        let milliseconds = std::env::var("GPT_REMOTE_OPERATIONS_MUTATION_DELAY_MS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0)
            .min(60_000);
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
            mutation_delay: Duration::from_millis(milliseconds),
        }
    }

    pub fn register(&self, operation_id: &str) {
        self.entries
            .lock()
            .expect("operation cancellation registry poisoned")
            .insert(operation_id.to_string(), CancellationPhase::PreMutation);
    }

    pub fn cancel(&self, operation_id: &str) -> Option<CancelOutcome> {
        let mut entries = self
            .entries
            .lock()
            .expect("operation cancellation registry poisoned");
        match entries.get(operation_id).copied()? {
            CancellationPhase::PreMutation => {
                entries.insert(operation_id.to_string(), CancellationPhase::Cancelled);
                Some(CancelOutcome::Cancelled)
            }
            CancellationPhase::Claimed | CancellationPhase::Cancelled => {
                Some(CancelOutcome::TooLate)
            }
        }
    }

    pub fn is_cancelled(&self, operation_id: &str) -> bool {
        self.entries
            .lock()
            .expect("operation cancellation registry poisoned")
            .get(operation_id)
            == Some(&CancellationPhase::Cancelled)
    }

    pub async fn claim_mutation(&self, operation_id: &str) -> bool {
        if !self.mutation_delay.is_zero() {
            tokio::time::sleep(self.mutation_delay).await;
        }
        let mut entries = self
            .entries
            .lock()
            .expect("operation cancellation registry poisoned");
        match entries.get(operation_id).copied() {
            None => true,
            Some(CancellationPhase::PreMutation) => {
                entries.insert(operation_id.to_string(), CancellationPhase::Claimed);
                true
            }
            Some(CancellationPhase::Claimed) => true,
            Some(CancellationPhase::Cancelled) => false,
        }
    }

    pub fn clear(&self, operation_id: &str) {
        self.entries
            .lock()
            .expect("operation cancellation registry poisoned")
            .remove(operation_id);
    }
}
