use crate::operations_contract::{
    GlobalSettings, GlobalSettingsEffects, GlobalSettingsState, SettingEffect, SettingEffectStatus,
    StartupSettingEffect,
};
use crate::persistence::StateStore;
use crate::task_scheduler::{TaskSchedulerPort, cleanup_retired_supervisor_task};
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EffectiveHealthSchedule {
    pub probe_interval: Duration,
    pub stale_after: Duration,
}

#[derive(Clone)]
pub struct HealthSchedule {
    sender: watch::Sender<EffectiveHealthSchedule>,
    timeout: Duration,
    base_stale_after: Duration,
}

impl HealthSchedule {
    pub fn new(initial: EffectiveHealthSchedule) -> Self {
        Self::from_config(initial, Duration::from_secs(3), initial.stale_after)
    }

    pub fn from_config(
        initial: EffectiveHealthSchedule,
        timeout: Duration,
        base_stale_after: Duration,
    ) -> Self {
        let (sender, _) = watch::channel(initial);
        Self {
            sender,
            timeout,
            base_stale_after,
        }
    }

    pub fn current(&self) -> EffectiveHealthSchedule {
        *self.sender.borrow()
    }

    pub fn subscribe(&self) -> watch::Receiver<EffectiveHealthSchedule> {
        self.sender.subscribe()
    }

    pub fn apply_interval_seconds(&self, seconds: u16) -> EffectiveHealthSchedule {
        let probe_interval = Duration::from_secs(u64::from(seconds));
        let stale_after = self
            .base_stale_after
            .max(probe_interval + self.timeout + Duration::from_secs(2));
        let next = EffectiveHealthSchedule {
            probe_interval,
            stale_after,
        };
        self.sender.send_replace(next);
        next
    }
}

#[derive(Clone)]
pub struct SettingsRuntime {
    state_store: StateStore,
    health_schedule: HealthSchedule,
    supervisor_task: Option<Arc<dyn TaskSchedulerPort>>,
    operations_app_task: Option<Arc<dyn TaskSchedulerPort>>,
    apply_persisted_health_interval: bool,
}

impl SettingsRuntime {
    pub fn new(
        state_store: StateStore,
        health_schedule: HealthSchedule,
        supervisor_task: Option<Arc<dyn TaskSchedulerPort>>,
        operations_app_task: Option<Arc<dyn TaskSchedulerPort>>,
    ) -> Result<Self> {
        Self::new_inner(
            state_store,
            health_schedule,
            supervisor_task,
            operations_app_task,
            true,
        )
    }

    pub fn new_with_external_health_override(
        state_store: StateStore,
        health_schedule: HealthSchedule,
        supervisor_task: Option<Arc<dyn TaskSchedulerPort>>,
        operations_app_task: Option<Arc<dyn TaskSchedulerPort>>,
    ) -> Result<Self> {
        Self::new_inner(
            state_store,
            health_schedule,
            supervisor_task,
            operations_app_task,
            false,
        )
    }

    fn new_inner(
        state_store: StateStore,
        health_schedule: HealthSchedule,
        supervisor_task: Option<Arc<dyn TaskSchedulerPort>>,
        operations_app_task: Option<Arc<dyn TaskSchedulerPort>>,
        apply_persisted_health_interval: bool,
    ) -> Result<Self> {
        let runtime = Self {
            state_store,
            health_schedule,
            supervisor_task,
            operations_app_task,
            apply_persisted_health_interval,
        };
        if runtime.apply_persisted_health_interval {
            let settings = runtime.state_store.global_settings()?.settings;
            runtime
                .health_schedule
                .apply_interval_seconds(settings.health_interval_seconds);
        }
        Ok(runtime)
    }

    pub fn get(&self) -> Result<GlobalSettingsState> {
        let mut state = self.state_store.global_settings()?;
        state.effects = self.effects(&state.settings);
        Ok(state)
    }

    pub fn save(&self, settings: GlobalSettings) -> Result<GlobalSettingsState> {
        let mut state = self.state_store.save_global_settings(settings)?;
        if self.apply_persisted_health_interval {
            self.health_schedule
                .apply_interval_seconds(state.settings.health_interval_seconds);
        }
        state.effects = self.effects(&state.settings);
        Ok(state)
    }

    fn effects(&self, settings: &GlobalSettings) -> GlobalSettingsEffects {
        GlobalSettingsEffects {
            health_interval: if self.apply_persisted_health_interval {
                SettingEffect {
                    status: SettingEffectStatus::Applied,
                    message: format!(
                        "Steady health probes now use {} seconds; startup probes remain accelerated.",
                        settings.health_interval_seconds
                    ),
                }
            } else {
                SettingEffect {
                    status: SettingEffectStatus::Unsupported,
                    message: format!(
                        "The value {} seconds is persisted, but an explicit external health interval override is active for this process.",
                        settings.health_interval_seconds
                    ),
                }
            },
            log_retention: SettingEffect {
                status: SettingEffectStatus::Applied,
                message: format!(
                    "Redacted Log Excerpts are retained for {} days and pruned on every append plus the hourly retention sweep.",
                    settings.log_retention_days
                ),
            },
            supervisor_login_start: retired_supervisor_startup_effect(
                settings.supervisor_login_start,
                self.supervisor_task.as_ref(),
            ),
            operations_app_login_start: startup_effect(
                settings.operations_app_login_start,
                self.operations_app_task.as_ref(),
                "Operations App",
            ),
        }
    }
}

fn retired_supervisor_startup_effect(
    requested: bool,
    task: Option<&Arc<dyn TaskSchedulerPort>>,
) -> StartupSettingEffect {
    if let Some(task) = task
        && let Err(error) = cleanup_retired_supervisor_task(task.as_ref())
    {
        return StartupSettingEffect {
            requested,
            observed: None,
            status: SettingEffectStatus::Failed,
            message: format!(
                "Service Supervisor login startup is retired, but the legacy task could not be cleaned up: {error:#}"
            ),
        };
    }

    StartupSettingEffect {
        requested,
        observed: Some(false),
        status: if requested {
            SettingEffectStatus::Unsupported
        } else {
            SettingEffectStatus::Applied
        },
        message: if requested {
            "Service Supervisor login startup is retired; Service Supervisor lifecycle is bound to the Operations App."
                .to_string()
        } else {
            "Service Supervisor login startup is retired and disabled; no credential is stored."
                .to_string()
        },
    }
}

fn startup_effect(
    requested: bool,
    task: Option<&Arc<dyn TaskSchedulerPort>>,
    label: &str,
) -> StartupSettingEffect {
    let Some(task) = task else {
        return StartupSettingEffect {
            requested,
            observed: if requested { None } else { Some(false) },
            status: if requested {
                SettingEffectStatus::Failed
            } else {
                SettingEffectStatus::Applied
            },
            message: if requested {
                format!(
                    "{label} login startup could not be enabled because its fixed current-user task adapter is unavailable."
                )
            } else {
                format!("{label} login startup remains disabled; no credential is stored.")
            },
        };
    };

    let snapshot = match task.query() {
        Ok(snapshot) => snapshot,
        Err(error) => {
            return StartupSettingEffect {
                requested,
                observed: None,
                status: SettingEffectStatus::Failed,
                message: format!("{label} login task could not be queried: {error:#}"),
            };
        }
    };
    let Some(snapshot) = snapshot else {
        return StartupSettingEffect {
            requested,
            observed: if requested { None } else { Some(false) },
            status: if requested {
                SettingEffectStatus::Failed
            } else {
                SettingEffectStatus::Applied
            },
            message: if requested {
                format!(
                    "{label} login task is not registered. Reinstall the suite or repair the fixed task before enabling login startup."
                )
            } else {
                format!("{label} login startup is disabled and its task is not registered.")
            },
        };
    };

    if snapshot.trigger_enabled != requested
        && let Err(error) = task.set_logon_trigger_enabled(requested)
    {
        return StartupSettingEffect {
            requested,
            observed: Some(snapshot.trigger_enabled),
            status: SettingEffectStatus::Failed,
            message: format!("{label} login trigger could not be updated: {error:#}"),
        };
    }

    match task.query() {
        Ok(Some(updated)) if updated.trigger_enabled == requested => StartupSettingEffect {
            requested,
            observed: Some(updated.trigger_enabled),
            status: SettingEffectStatus::Applied,
            message: format!(
                "{label} login trigger is {}; the task remains manually runnable and no Windows credential is stored.",
                if requested { "enabled" } else { "disabled" }
            ),
        },
        Ok(Some(updated)) => StartupSettingEffect {
            requested,
            observed: Some(updated.trigger_enabled),
            status: SettingEffectStatus::Failed,
            message: format!(
                "{label} login trigger remains observed as {} after the update request.",
                if updated.trigger_enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            ),
        },
        Ok(None) => StartupSettingEffect {
            requested,
            observed: if requested { None } else { Some(false) },
            status: if requested {
                SettingEffectStatus::Failed
            } else {
                SettingEffectStatus::Applied
            },
            message: format!("{label} login task disappeared during the trigger update."),
        },
        Err(error) => StartupSettingEffect {
            requested,
            observed: None,
            status: SettingEffectStatus::Failed,
            message: format!("{label} login trigger could not be verified: {error:#}"),
        },
    }
}
