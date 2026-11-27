#![cfg(windows)]

use service_supervisor::task_scheduler::{TaskSchedulerPort, TaskSpec, WindowsTaskScheduler};
use std::path::PathBuf;
use uuid::Uuid;

struct RegisteredTask {
    scheduler: WindowsTaskScheduler,
    registered: bool,
}

impl Drop for RegisteredTask {
    fn drop(&mut self) {
        if self.registered {
            let _ = self.scheduler.remove();
        }
    }
}

#[test]
fn registers_fixed_current_user_login_task_without_credentials() {
    let task_name = format!("GPT Remote Operations Test {}", Uuid::new_v4());
    let supervisor = PathBuf::from(env!("CARGO_BIN_EXE_gpt-remote-service-supervisor"));
    let working_directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let scheduler = WindowsTaskScheduler::new(TaskSpec::new(
        &task_name,
        supervisor.clone(),
        working_directory.clone(),
    ));
    let mut cleanup = RegisteredTask {
        scheduler,
        registered: false,
    };

    cleanup
        .scheduler
        .register_or_update()
        .expect("register disposable current-user task");
    cleanup.registered = true;

    let task = cleanup
        .scheduler
        .query()
        .expect("query disposable task")
        .expect("registered task must exist");

    assert!(
        task.user_id
            .eq_ignore_ascii_case(&std::env::var("USERNAME").unwrap()),
        "task must be scoped to the current interactive Owner, got {}",
        task.user_id
    );
    assert_eq!(task.logon_type, 3, "must use InteractiveToken");
    assert_eq!(task.run_level, 0, "must run at least privilege");
    assert!(task.hidden);
    assert!(task.enabled);
    assert!(task.start_when_available);
    assert_eq!(task.multiple_instances, 2, "must ignore duplicate launches");
    assert!(!task.disallow_start_if_on_batteries);
    assert!(!task.stop_if_going_on_batteries);
    assert_eq!(task.execution_time_limit, "PT0S");
    assert_eq!(task.restart_count, 3);
    assert_eq!(task.restart_interval, "PT1M");
    assert_eq!(task.trigger_type, 9, "must use an AtLogOn trigger");
    assert_eq!(task.trigger_delay, "PT10S");
    assert!(task.trigger_enabled, "logon trigger must start enabled");
    assert_eq!(task.action_path, supervisor.to_string_lossy());
    assert_eq!(task.action_arguments, "");
    assert_eq!(
        task.action_working_directory,
        working_directory.to_string_lossy()
    );

    let disabled = cleanup
        .scheduler
        .set_logon_trigger_enabled(false)
        .expect("disable disposable logon trigger");
    assert!(!disabled.trigger_enabled);
    assert!(disabled.enabled, "task must remain manually runnable");
    let enabled = cleanup
        .scheduler
        .set_logon_trigger_enabled(true)
        .expect("re-enable disposable logon trigger");
    assert!(enabled.trigger_enabled);

    cleanup.scheduler.remove().expect("remove disposable task");
    cleanup.registered = false;
    assert!(
        cleanup
            .scheduler
            .query()
            .expect("query removed task")
            .is_none(),
        "removed task must no longer exist"
    );
}
