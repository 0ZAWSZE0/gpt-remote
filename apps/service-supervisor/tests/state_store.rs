use service_supervisor::operations_contract::{DesiredState, ServiceId};
use service_supervisor::persistence::{JournalPort, JournalRecord, StateStore};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct RecordingJournal {
    records: Mutex<Vec<JournalRecord>>,
}

impl JournalPort for RecordingJournal {
    fn append(&self, record: &JournalRecord) -> anyhow::Result<()> {
        self.records.lock().unwrap().push(record.clone());
        Ok(())
    }
}

#[test]
fn desired_state_and_recovery_attempts_survive_a_supervisor_restart() {
    let directory = tempfile::tempdir().expect("state directory");
    let journal = Arc::new(RecordingJournal::default());

    {
        let store = StateStore::open_with_journal(directory.path(), journal.clone())
            .expect("open state store");
        assert_eq!(
            store.desired(ServiceId::Gateway).unwrap(),
            DesiredState::Running
        );
        store
            .set_desired(ServiceId::Gateway, DesiredState::Stopped)
            .unwrap();
        store
            .record_recovery_attempt(ServiceId::Gateway, 1_000)
            .unwrap();
        store
            .record_recovery_attempt(ServiceId::Gateway, 2_000)
            .unwrap();
    }

    let reopened = StateStore::open(directory.path()).expect("reopen state store");
    assert_eq!(
        reopened.desired(ServiceId::Gateway).unwrap(),
        DesiredState::Stopped
    );
    assert_eq!(
        reopened.recovery_attempts(ServiceId::Gateway).unwrap(),
        vec![1_000, 2_000]
    );
    let records = journal.records.lock().unwrap();
    assert_eq!(records.len(), 3);
    assert!(matches!(
        records[0].kind,
        service_supervisor::persistence::JournalKind::DesiredState
    ));
}

#[test]
fn stable_health_resets_recovery_state_after_ten_minutes() {
    let store = StateStore::open_in_memory().expect("in-memory state store");
    for attempted_at in [10_000, 20_000, 30_000] {
        store
            .record_recovery_attempt(ServiceId::HostAgent, attempted_at)
            .unwrap();
    }
    store.mark_recovery_exhausted(ServiceId::HostAgent).unwrap();
    store.mark_healthy(ServiceId::HostAgent, 40_000).unwrap();

    assert!(
        !store
            .reset_recovery_after_stable_health(ServiceId::HostAgent, 609_999)
            .unwrap()
    );
    assert_eq!(
        store.recovery_attempts(ServiceId::HostAgent).unwrap(),
        vec![10_000, 20_000, 30_000]
    );

    assert!(
        store
            .reset_recovery_after_stable_health(ServiceId::HostAgent, 640_000)
            .unwrap()
    );
    assert!(
        store
            .recovery_attempts(ServiceId::HostAgent)
            .unwrap()
            .is_empty()
    );
    assert!(!store.recovery_exhausted(ServiceId::HostAgent).unwrap());
}
