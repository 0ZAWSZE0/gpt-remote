use anyhow::Result;
use service_supervisor::operations_contract::{
    GatewayConfiguration, GlobalSettings, HostAgentConfiguration, SettingEffectStatus,
};
use service_supervisor::persistence::StateStore;
use service_supervisor::settings::{EffectiveHealthSchedule, HealthSchedule, SettingsRuntime};
use service_supervisor::task_scheduler::{
    TaskSchedulerPort, TaskSnapshot, cleanup_retired_supervisor_task,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct FakeTaskState {
    exists: bool,
    trigger_enabled: bool,
    applied: Vec<bool>,
    removed_count: usize,
}

struct FakeTaskScheduler {
    state: Arc<Mutex<FakeTaskState>>,
}

impl FakeTaskScheduler {
    fn new(trigger_enabled: bool) -> (Self, Arc<Mutex<FakeTaskState>>) {
        let state = Arc::new(Mutex::new(FakeTaskState {
            exists: true,
            trigger_enabled,
            applied: Vec::new(),
            removed_count: 0,
        }));
        (
            Self {
                state: state.clone(),
            },
            state,
        )
    }
}

impl TaskSchedulerPort for FakeTaskScheduler {
    fn register_or_update(&self) -> Result<TaskSnapshot> {
        self.query()?
            .ok_or_else(|| anyhow::anyhow!("fake task is absent"))
    }

    fn remove(&self) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        state.exists = false;
        state.trigger_enabled = false;
        state.removed_count += 1;
        Ok(())
    }

    fn run(&self) -> Result<()> {
        Ok(())
    }

    fn query(&self) -> Result<Option<TaskSnapshot>> {
        let state = self.state.lock().unwrap();
        if !state.exists {
            return Ok(None);
        }
        Ok(Some(TaskSnapshot {
            task_path: "\\GPT Remote Operations\\test".to_string(),
            user_id: "test-user".to_string(),
            logon_type: 3,
            run_level: 0,
            enabled: true,
            hidden: true,
            start_when_available: true,
            multiple_instances: 2,
            disallow_start_if_on_batteries: false,
            stop_if_going_on_batteries: false,
            execution_time_limit: "PT0S".to_string(),
            restart_count: 3,
            restart_interval: "PT1M".to_string(),
            trigger_type: 9,
            trigger_delay: "PT10S".to_string(),
            trigger_enabled: state.trigger_enabled,
            action_path: "C:\\Operations\\test.exe".to_string(),
            action_arguments: String::new(),
            action_working_directory: "C:\\Operations".to_string(),
        }))
    }

    fn set_logon_trigger_enabled(&self, enabled: bool) -> Result<TaskSnapshot> {
        let mut state = self.state.lock().unwrap();
        state.trigger_enabled = enabled;
        state.applied.push(enabled);
        drop(state);
        self.query()?
            .ok_or_else(|| anyhow::anyhow!("fake task is absent"))
    }
}

fn bootstrap(store: &StateStore, root: &std::path::Path) {
    store
        .bootstrap_configuration(
            GatewayConfiguration {
                port: 8787,
                data_directory: root.join("gateway-data").display().to_string(),
            },
            HostAgentConfiguration {
                display_name: "Owner desktop".to_string(),
                codex_cli_path: "C:\\Tools\\codex.exe".to_string(),
            },
            GlobalSettings {
                health_interval_seconds: 5,
                log_retention_days: 7,
                lan_address: None,
                supervisor_login_start: true,
                operations_app_login_start: false,
            },
        )
        .expect("bootstrap configuration");
}

#[test]
fn settings_apply_health_cadence_and_both_login_triggers() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let schedule = HealthSchedule::new(EffectiveHealthSchedule {
        probe_interval: Duration::from_secs(5),
        stale_after: Duration::from_secs(15),
    });
    let (supervisor, supervisor_state) = FakeTaskScheduler::new(true);
    let (operations_app, operations_app_state) = FakeTaskScheduler::new(false);
    let runtime = SettingsRuntime::new(
        store.clone(),
        schedule.clone(),
        Some(Arc::new(supervisor)),
        Some(Arc::new(operations_app)),
    )
    .expect("settings runtime");

    let state = runtime
        .save(GlobalSettings {
            health_interval_seconds: 30,
            log_retention_days: 3,
            lan_address: Some("10.20.30.40".to_string()),
            supervisor_login_start: false,
            operations_app_login_start: true,
        })
        .expect("save settings");

    assert_eq!(schedule.current().probe_interval, Duration::from_secs(30));
    assert_eq!(schedule.current().stale_after, Duration::from_secs(35));
    assert_eq!(
        state.effects.health_interval.status,
        SettingEffectStatus::Applied
    );
    assert_eq!(
        state.effects.log_retention.status,
        SettingEffectStatus::Applied
    );
    assert!(state.effects.log_retention.message.contains("3 days"));
    assert_eq!(state.effects.supervisor_login_start.observed, Some(false));
    assert_eq!(
        state.effects.supervisor_login_start.status,
        SettingEffectStatus::Applied
    );
    assert_eq!(
        state.effects.operations_app_login_start.observed,
        Some(true)
    );
    assert!(supervisor_state.lock().unwrap().applied.is_empty());
    assert_eq!(supervisor_state.lock().unwrap().removed_count, 1);
    assert_eq!(operations_app_state.lock().unwrap().applied, vec![true]);
    assert_eq!(store.global_settings().unwrap().settings, state.settings);
}

#[tokio::test]
async fn health_interval_change_notifies_probe_and_stale_schedule_watchers() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let schedule = HealthSchedule::new(EffectiveHealthSchedule {
        probe_interval: Duration::from_secs(5),
        stale_after: Duration::from_secs(15),
    });
    let mut probe_schedule = schedule.subscribe();
    let mut stale_schedule = schedule.subscribe();
    let runtime =
        SettingsRuntime::new(store, schedule.clone(), None, None).expect("settings runtime");

    runtime
        .save(GlobalSettings {
            health_interval_seconds: 30,
            log_retention_days: 3,
            lan_address: None,
            supervisor_login_start: false,
            operations_app_login_start: false,
        })
        .expect("save settings");

    tokio::time::timeout(Duration::from_secs(1), probe_schedule.changed())
        .await
        .expect("probe schedule update timed out")
        .expect("probe schedule watcher closed");
    tokio::time::timeout(Duration::from_secs(1), stale_schedule.changed())
        .await
        .expect("stale schedule update timed out")
        .expect("stale schedule watcher closed");

    let expected = EffectiveHealthSchedule {
        probe_interval: Duration::from_secs(30),
        stale_after: Duration::from_secs(35),
    };
    assert_eq!(*probe_schedule.borrow(), expected);
    assert_eq!(*stale_schedule.borrow(), expected);
    assert_eq!(schedule.current(), expected);
}

#[test]
fn external_health_override_preserves_runtime_cadence() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let initial = EffectiveHealthSchedule {
        probe_interval: Duration::from_millis(40),
        stale_after: Duration::from_millis(250),
    };
    let schedule = HealthSchedule::new(initial);
    let runtime =
        SettingsRuntime::new_with_external_health_override(store, schedule.clone(), None, None)
            .expect("settings runtime");

    let state = runtime
        .save(GlobalSettings {
            health_interval_seconds: 30,
            log_retention_days: 7,
            lan_address: None,
            supervisor_login_start: false,
            operations_app_login_start: false,
        })
        .expect("save settings");

    assert_eq!(schedule.current(), initial);
    assert_eq!(
        state.effects.health_interval.status,
        SettingEffectStatus::Unsupported
    );
}

#[test]
fn missing_optional_task_is_reported_instead_of_claiming_success() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let runtime = SettingsRuntime::new(
        store,
        HealthSchedule::new(EffectiveHealthSchedule {
            probe_interval: Duration::from_secs(5),
            stale_after: Duration::from_secs(15),
        }),
        None,
        None,
    )
    .expect("settings runtime");

    let state = runtime
        .save(GlobalSettings {
            health_interval_seconds: 15,
            log_retention_days: 7,
            lan_address: None,
            supervisor_login_start: true,
            operations_app_login_start: true,
        })
        .expect("persist requested settings");

    assert_eq!(
        state.effects.supervisor_login_start.status,
        SettingEffectStatus::Unsupported
    );
    assert_eq!(state.effects.supervisor_login_start.observed, Some(false));
    assert_eq!(
        state.effects.operations_app_login_start.status,
        SettingEffectStatus::Failed
    );
}

#[test]
fn retired_supervisor_login_start_does_not_enable_task_and_cleans_up_existing_task() {
    let directory = tempfile::tempdir().expect("state directory");
    let store = StateStore::open(directory.path()).expect("open state store");
    bootstrap(&store, directory.path());
    let (supervisor, supervisor_state) = FakeTaskScheduler::new(true);
    let runtime = SettingsRuntime::new(
        store,
        HealthSchedule::new(EffectiveHealthSchedule {
            probe_interval: Duration::from_secs(5),
            stale_after: Duration::from_secs(15),
        }),
        Some(Arc::new(supervisor)),
        None,
    )
    .expect("settings runtime");

    let state = runtime
        .save(GlobalSettings {
            health_interval_seconds: 15,
            log_retention_days: 7,
            lan_address: None,
            supervisor_login_start: true,
            operations_app_login_start: false,
        })
        .expect("persist requested settings");

    assert_eq!(
        state.effects.supervisor_login_start.status,
        SettingEffectStatus::Unsupported
    );
    assert_eq!(state.effects.supervisor_login_start.observed, Some(false));
    let guard = supervisor_state.lock().unwrap();
    assert!(guard.applied.is_empty());
    assert!(!guard.exists);
    assert_eq!(guard.removed_count, 1);
}

#[test]
fn cleanup_retired_supervisor_task_removes_existing_task_and_is_idempotent() {
    let (supervisor, supervisor_state) = FakeTaskScheduler::new(true);

    let removed_first =
        cleanup_retired_supervisor_task(&supervisor).expect("cleanup existing task");
    let removed_second = cleanup_retired_supervisor_task(&supervisor).expect("cleanup absent task");

    assert!(removed_first);
    assert!(!removed_second);
    let guard = supervisor_state.lock().unwrap();
    assert!(!guard.exists);
    assert_eq!(guard.removed_count, 1);
}
