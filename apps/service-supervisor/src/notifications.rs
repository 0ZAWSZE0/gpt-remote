use crate::operations_contract::{
    DesiredState, EventSeverity, FailureCategory, HealthState, LifecycleState, ServiceEventKind,
    ServiceId,
};
use crate::persistence::{
    NewServiceEvent, NotificationDeliveryState, NotificationReservation, StateStore,
};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const TOAST_APP_USER_MODEL_ID: &str = "GPTRemote.Operations";
pub const NOTIFICATION_COOLDOWN: Duration = Duration::from_secs(15 * 60);
const TOAST_QUEUE_CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationTrigger {
    LifecycleFailed,
    ConsecutiveHealthFailures,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotificationCandidate {
    pub service_id: ServiceId,
    pub failure_category: FailureCategory,
    pub trigger: NotificationTrigger,
    pub lifecycle_state: LifecycleState,
    pub health_state: HealthState,
    pub desired_state: DesiredState,
    pub occurred_at_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToastMessage {
    pub service_id: ServiceId,
    pub failure_category: FailureCategory,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastReceipt {
    Delivered,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastError {
    NotificationsDisabled,
    IdentityMissing,
    WinrtInitializationFailed,
    ShowFailed(u32),
    WorkerBusy,
    WorkerTimeout,
}

impl fmt::Display for ToastError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotificationsDisabled => formatter.write_str("notifications_disabled"),
            Self::IdentityMissing => formatter.write_str("identity_missing"),
            Self::WinrtInitializationFailed => formatter.write_str("winrt_initialization_failed"),
            Self::ShowFailed(code) => write!(formatter, "show_failed(0x{code:08x})"),
            Self::WorkerBusy => formatter.write_str("worker_busy"),
            Self::WorkerTimeout => formatter.write_str("worker_timeout"),
        }
    }
}

pub trait ToastPort: Send + Sync {
    fn initialize(&self) -> Result<(), ToastError> {
        Ok(())
    }

    fn show(&self, message: ToastMessage) -> Result<ToastReceipt, ToastError>;

    fn shutdown(&self) {}
}

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> u64;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NotificationDecision {
    Scheduled,
    Suppressed,
}

pub trait NotificationSink: Send + Sync {
    fn on_failure(&self, candidate: NotificationCandidate) -> anyhow::Result<NotificationDecision>;
    fn on_recovery(&self, service_id: ServiceId) -> anyhow::Result<()>;
}

pub(crate) struct NoopNotificationSink;

impl NotificationSink for NoopNotificationSink {
    fn on_failure(
        &self,
        _candidate: NotificationCandidate,
    ) -> anyhow::Result<NotificationDecision> {
        Ok(NotificationDecision::Suppressed)
    }

    fn on_recovery(&self, _service_id: ServiceId) -> anyhow::Result<()> {
        Ok(())
    }
}

struct NotificationWork {
    candidate: NotificationCandidate,
    message: ToastMessage,
}

pub struct NotificationDispatcher {
    state_store: StateStore,
    clock: Arc<dyn Clock>,
    cooldown: Duration,
    sender: Option<SyncSender<NotificationWork>>,
}

impl NotificationDispatcher {
    pub fn production(state_store: StateStore) -> Self {
        #[cfg(windows)]
        let port: Arc<dyn ToastPort> = Arc::new(WindowsToastPort::new(TOAST_APP_USER_MODEL_ID));
        #[cfg(not(windows))]
        let port: Arc<dyn ToastPort> = Arc::new(UnsupportedToastPort);
        Self::new(
            state_store,
            port,
            Arc::new(SystemClock),
            NOTIFICATION_COOLDOWN,
        )
    }

    pub fn new(
        state_store: StateStore,
        port: Arc<dyn ToastPort>,
        clock: Arc<dyn Clock>,
        cooldown: Duration,
    ) -> Self {
        let (sender, receiver) = sync_channel::<NotificationWork>(TOAST_QUEUE_CAPACITY);
        let worker_store = state_store.clone();
        let sender = match std::thread::Builder::new()
            .name("gpt-remote-toast-worker".to_string())
            .spawn(move || {
                let initialization_error = port.initialize().err();
                while let Ok(work) = receiver.recv() {
                    let result = match initialization_error {
                        Some(error) => Err(error),
                        None => catch_unwind(AssertUnwindSafe(|| port.show(work.message.clone())))
                            .unwrap_or(Err(ToastError::ShowFailed(0x8000_4005))),
                    };
                    let occurred_at_ms = SystemClock.now_ms();
                    if let Err(error) = record_notification_outcome(
                        &worker_store,
                        &work.candidate,
                        result,
                        occurred_at_ms,
                    ) {
                        tracing::error!(%error, "could not record Windows notification outcome");
                    }
                }
                port.shutdown();
            }) {
            Ok(_) => Some(sender),
            Err(error) => {
                tracing::error!(%error, "could not start Windows notification worker");
                None
            }
        };
        Self {
            state_store,
            clock,
            cooldown,
            sender,
        }
    }

    fn reserve(&self, candidate: &NotificationCandidate) -> anyhow::Result<NotificationDecision> {
        let now_ms = self.clock.now_ms();
        match self.state_store.reserve_notification(
            candidate.service_id,
            candidate.failure_category,
            now_ms,
            self.cooldown,
        )? {
            NotificationReservation::Suppressed(_) => Ok(NotificationDecision::Suppressed),
            NotificationReservation::Scheduled(_) => Ok(NotificationDecision::Scheduled),
        }
    }
}

impl NotificationSink for NotificationDispatcher {
    fn on_failure(&self, candidate: NotificationCandidate) -> anyhow::Result<NotificationDecision> {
        if self.reserve(&candidate)? == NotificationDecision::Suppressed {
            return Ok(NotificationDecision::Suppressed);
        }

        let message = toast_message(&candidate);
        let work = NotificationWork {
            candidate: candidate.clone(),
            message,
        };
        let Some(sender) = &self.sender else {
            record_enqueue_failure(
                &self.state_store,
                &candidate,
                ToastError::WorkerBusy,
                SystemClock.now_ms(),
            )?;
            return Err(anyhow::anyhow!("notification worker is unavailable"));
        };
        match sender.try_send(work) {
            Ok(()) => Ok(NotificationDecision::Scheduled),
            Err(TrySendError::Full(_)) => {
                record_enqueue_failure(
                    &self.state_store,
                    &candidate,
                    ToastError::WorkerBusy,
                    SystemClock.now_ms(),
                )?;
                Err(anyhow::anyhow!("notification worker queue is full"))
            }
            Err(TrySendError::Disconnected(_)) => {
                record_enqueue_failure(
                    &self.state_store,
                    &candidate,
                    ToastError::WorkerBusy,
                    SystemClock.now_ms(),
                )?;
                Err(anyhow::anyhow!("notification worker is unavailable"))
            }
        }
    }

    fn on_recovery(&self, service_id: ServiceId) -> anyhow::Result<()> {
        self.state_store
            .clear_notification_suppressions(service_id)?;
        Ok(())
    }
}

fn record_enqueue_failure(
    state_store: &StateStore,
    candidate: &NotificationCandidate,
    error: ToastError,
    occurred_at_ms: u64,
) -> anyhow::Result<()> {
    record_notification_outcome(state_store, candidate, Err(error), occurred_at_ms)
}

fn record_notification_outcome(
    state_store: &StateStore,
    candidate: &NotificationCandidate,
    result: Result<ToastReceipt, ToastError>,
    occurred_at_ms: u64,
) -> anyhow::Result<()> {
    let (delivery_state, severity, message, error_text) = match result {
        Ok(ToastReceipt::Delivered) => (
            NotificationDeliveryState::Delivered,
            EventSeverity::Info,
            "Windows failure notification was delivered.".to_string(),
            None,
        ),
        Err(error) => {
            let delivery_state = match error {
                ToastError::NotificationsDisabled
                | ToastError::IdentityMissing
                | ToastError::WinrtInitializationFailed => NotificationDeliveryState::Unavailable,
                ToastError::WorkerTimeout => NotificationDeliveryState::Timeout,
                ToastError::ShowFailed(_) | ToastError::WorkerBusy => {
                    NotificationDeliveryState::Failed
                }
            };
            (
                delivery_state,
                EventSeverity::Warning,
                format!(
                    "Windows failure notification delivery failed: {error}. Service recovery remained active."
                ),
                Some(error.to_string()),
            )
        }
    };
    state_store.complete_notification(
        candidate.service_id,
        candidate.failure_category,
        delivery_state,
        error_text.as_deref(),
        occurred_at_ms,
    )?;
    state_store.append_service_event(NewServiceEvent {
        service_id: candidate.service_id,
        kind: ServiceEventKind::Health,
        severity,
        occurred_at_ms,
        lifecycle_state: candidate.lifecycle_state,
        health_state: candidate.health_state,
        desired_state: candidate.desired_state,
        failure_category: Some(candidate.failure_category),
        operation_id: None,
        client_operation_id: None,
        message,
    })?;
    Ok(())
}

#[cfg(not(windows))]
struct UnsupportedToastPort;

#[cfg(not(windows))]
impl ToastPort for UnsupportedToastPort {
    fn show(&self, _message: ToastMessage) -> Result<ToastReceipt, ToastError> {
        Err(ToastError::WinrtInitializationFailed)
    }
}

#[cfg(windows)]
pub struct WindowsToastPort {
    app_user_model_id: String,
}

#[cfg(windows)]
impl WindowsToastPort {
    pub fn new(app_user_model_id: impl Into<String>) -> Self {
        Self {
            app_user_model_id: app_user_model_id.into(),
        }
    }
}

#[cfg(windows)]
impl ToastPort for WindowsToastPort {
    fn initialize(&self) -> Result<(), ToastError> {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        use windows::core::HSTRING;

        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|_| ToastError::WinrtInitializationFailed)?;
            SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(self.app_user_model_id.clone()))
                .map_err(|_| ToastError::IdentityMissing)?;
        }
        Ok(())
    }

    fn show(&self, message: ToastMessage) -> Result<ToastReceipt, ToastError> {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{
            NotificationSetting, ToastNotification, ToastNotificationManager,
        };
        use windows::core::HSTRING;

        let app_id = HSTRING::from(self.app_user_model_id.clone());
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app_id)
            .map_err(|_| ToastError::IdentityMissing)?;
        if let Ok(setting) = notifier.Setting()
            && setting != NotificationSetting::Enabled
        {
            return Err(ToastError::NotificationsDisabled);
        }

        let xml = format!(
            "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual><audio silent=\"true\"/></toast>",
            escape_xml(&message.title),
            escape_xml(&message.body),
        );
        let document =
            XmlDocument::new().map_err(|error| ToastError::ShowFailed(error.code().0 as u32))?;
        document
            .LoadXml(&HSTRING::from(xml))
            .map_err(|error| ToastError::ShowFailed(error.code().0 as u32))?;
        let toast = ToastNotification::CreateToastNotification(&document)
            .map_err(|error| ToastError::ShowFailed(error.code().0 as u32))?;
        notifier
            .Show(&toast)
            .map_err(|error| ToastError::ShowFailed(error.code().0 as u32))?;
        Ok(ToastReceipt::Delivered)
    }

    fn shutdown(&self) {
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn toast_message(candidate: &NotificationCandidate) -> ToastMessage {
    ToastMessage {
        service_id: candidate.service_id,
        failure_category: candidate.failure_category,
        title: "GPT Remote 服务故障".to_string(),
        body: format!(
            "{}发生故障（{}）。打开 GPT Remote 运维应用查看详情。",
            service_label(candidate.service_id),
            failure_category_label(candidate.failure_category)
        ),
    }
}

fn service_label(service_id: ServiceId) -> &'static str {
    match service_id {
        ServiceId::Gateway => "Gateway ",
        ServiceId::HostAgent => "Host Agent ",
        ServiceId::CodexAppServer => "Codex app-server ",
    }
}

fn failure_category_label(category: FailureCategory) -> &'static str {
    match category {
        FailureCategory::GatewayUnreachable => "无法连接 Gateway",
        FailureCategory::GatewayInvalidResponse => "Gateway 响应无效",
        FailureCategory::HostAgentInvalidResponse => "Host Agent 响应无效",
        FailureCategory::HostAgentUnreachable => "无法连接 Host Agent",
        FailureCategory::HostAgentGatewayDisconnected => "Host Agent 与 Gateway 断开",
        FailureCategory::CodexCliMissing => "找不到 Codex CLI",
        FailureCategory::CodexNotAuthenticated => "Codex 未登录",
        FailureCategory::AppServerStartFailed => "app-server 启动失败",
        FailureCategory::AppServerCrashed => "app-server 已崩溃",
        FailureCategory::AppServerIncompatible => "app-server 协议不兼容",
        FailureCategory::ConfigurationInvalid => "配置无效",
        FailureCategory::InsufficientPrivileges => "权限不足",
        FailureCategory::UnknownFailure => "未知故障",
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0_0, PropVariantClear,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoUninitialize,
        IPersistFile,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::IShellLinkW;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::core::{GUID, HSTRING, IUnknown, Interface, PWSTR};

    const SHELL_LINK_CLASS: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };

    struct TestShortcut {
        path: PathBuf,
        app_user_model_id: String,
    }

    impl TestShortcut {
        fn create(app_user_model_id: &str) -> anyhow::Result<Self> {
            let app_data = std::env::var_os("APPDATA")
                .ok_or_else(|| anyhow::anyhow!("APPDATA is unavailable"))?;
            let directory = PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("GPT Remote Operations Tests");
            std::fs::create_dir_all(&directory)?;
            let path = directory.join(format!("Toast Smoke {}.lnk", uuid::Uuid::new_v4()));
            let target = std::env::current_exe()?;
            let target_hstring = HSTRING::from(target.to_string_lossy().to_string());
            let path_hstring = HSTRING::from(path.to_string_lossy().to_string());
            let registry_key = format!(r"HKCU\Software\Classes\AppUserModelId\{app_user_model_id}");
            let registry_status = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    &registry_key,
                    "/v",
                    "DisplayName",
                    "/d",
                    "GPT Remote Notification Test",
                    "/f",
                ])
                .status()?;
            if !registry_status.success() {
                anyhow::bail!("could not register temporary AppUserModelID");
            }
            let notification_settings_key = format!(
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{app_user_model_id}"
            );
            for (name, value) in [
                ("Enabled", "1"),
                ("ShowInActionCenter", "1"),
                ("ShowBanner", "1"),
            ] {
                let status = std::process::Command::new("reg.exe")
                    .args([
                        "add",
                        &notification_settings_key,
                        "/v",
                        name,
                        "/t",
                        "REG_DWORD",
                        "/d",
                        value,
                        "/f",
                    ])
                    .status()?;
                if !status.success() {
                    anyhow::bail!("could not enable temporary AppUserModelID notifications");
                }
            }

            // SAFETY: This test initializes COM for the current thread and balances it below.
            unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }
                .ok()?;
            let result = (|| -> anyhow::Result<()> {
                // SAFETY: The shell link CLSID is a documented in-process COM class.
                let shell_link: IShellLinkW = unsafe {
                    CoCreateInstance(&SHELL_LINK_CLASS, None::<&IUnknown>, CLSCTX_INPROC_SERVER)?
                };
                // SAFETY: The HSTRING remains alive for the duration of the call.
                unsafe { shell_link.SetPath(&target_hstring)? };
                // SAFETY: The description is static test metadata.
                unsafe {
                    shell_link
                        .SetDescription(&HSTRING::from("GPT Remote notification smoke test"))?
                };
                let property_store: IPropertyStore = shell_link.cast()?;
                let wide: Vec<u16> = app_user_model_id
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                // SAFETY: CoTaskMemAlloc returns storage suitable for PROPVARIANT strings.
                let memory =
                    unsafe { CoTaskMemAlloc(wide.len() * std::mem::size_of::<u16>()) } as *mut u16;
                if memory.is_null() {
                    anyhow::bail!("could not allocate test AppUserModelID");
                }
                // SAFETY: The allocation has room for every UTF-16 unit.
                unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), memory, wide.len()) };
                let mut value = PROPVARIANT::default();
                // SAFETY: PROPVARIANT is zero-initialized and the VT_LPWSTR layout matches the fields set here.
                unsafe {
                    let inner = &mut *(&mut value.Anonymous as *mut _ as *mut PROPVARIANT_0_0);
                    inner.vt = VT_LPWSTR;
                    inner.Anonymous.pwszVal = PWSTR(memory);
                }
                // SAFETY: The property key and PROPVARIANT follow the documented IPropertyStore contract.
                let set_result =
                    unsafe { property_store.SetValue(&PKEY_APP_USER_MODEL_ID, &value) };
                // SAFETY: PropVariantClear releases the CoTaskMem allocation exactly once.
                unsafe { PropVariantClear(&mut value) }?;
                set_result?;
                // SAFETY: The property store belongs to the shell link and this test owns it until save completes.
                unsafe { property_store.Commit() }?;
                let persist_file: IPersistFile = shell_link.cast()?;
                // SAFETY: The shell link is saved to the unique test path and remains valid until dropped.
                unsafe { persist_file.Save(&path_hstring, true) }?;
                Ok(())
            })();
            // SAFETY: This balances the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
            result?;
            Ok(Self {
                path,
                app_user_model_id: app_user_model_id.to_string(),
            })
        }
    }

    impl Drop for TestShortcut {
        fn drop(&mut self) {
            if std::env::var_os("GPT_REMOTE_TOAST_SMOKE_KEEP_IDENTITY").is_some() {
                eprintln!("KEEPING_TOAST_TEST_IDENTITY={}", self.app_user_model_id);
                eprintln!("KEEPING_TOAST_TEST_SHORTCUT={}", self.path.display());
                return;
            }
            let _ = std::fs::remove_file(&self.path);
            if let Some(parent) = self.path.parent() {
                let _ = std::fs::remove_dir(parent);
            }
            let registry_key = format!(
                r"HKCU\Software\Classes\AppUserModelId\{}",
                self.app_user_model_id
            );
            let _ = std::process::Command::new("reg.exe")
                .args(["delete", &registry_key, "/f"])
                .status();
            let notification_settings_key = format!(
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{}",
                self.app_user_model_id
            );
            let _ = std::process::Command::new("reg.exe")
                .args(["delete", &notification_settings_key, "/f"])
                .status();
        }
    }

    #[test]
    fn toast_identity_contract_is_stable() {
        assert_eq!(TOAST_APP_USER_MODEL_ID, "GPTRemote.Operations");
        assert_eq!(NOTIFICATION_COOLDOWN, Duration::from_secs(15 * 60));
    }

    #[test]
    #[ignore = "requires the final per-user installation and an interactive Windows notification session"]
    fn real_windows_toast_smoke_with_installed_identity() {
        let app_user_model_id = TOAST_APP_USER_MODEL_ID.to_string();
        let notification_settings_key = format!(
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\{app_user_model_id}"
        );
        for (name, value) in [
            ("Enabled", "1"),
            ("ShowInActionCenter", "1"),
            ("ShowBanner", "1"),
        ] {
            let status = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    &notification_settings_key,
                    "/v",
                    name,
                    "/t",
                    "REG_DWORD",
                    "/d",
                    value,
                    "/f",
                ])
                .status()
                .expect("prepare installed-identity notification settings");
            assert!(
                status.success(),
                "could not prepare installed-identity notification settings"
            );
        }
        let app_processes = std::process::Command::new("tasklist.exe")
            .args([
                "/FI",
                "IMAGENAME eq gpt_remote_operations.exe",
                "/FO",
                "CSV",
                "/NH",
            ])
            .output()
            .expect("query Operations App process state");
        let operations_app_running =
            String::from_utf8_lossy(&app_processes.stdout).contains("gpt_remote_operations.exe");
        assert!(
            !operations_app_running,
            "Operations App must be closed for installed-identity toast acceptance"
        );

        let marker = format!("GPTRemoteToast-{}", uuid::Uuid::new_v4());
        println!("TOAST_AUMID={app_user_model_id}");
        println!("TOAST_MARKER={marker}");
        let history = windows::UI::Notifications::ToastNotificationManager::History()
            .expect("open notification history");
        history
            .ClearWithId(&windows::core::HSTRING::from(app_user_model_id.clone()))
            .expect("clear prior installed-identity notification history");
        let port = WindowsToastPort::new(app_user_model_id.clone());
        port.initialize().expect("initialize WinRT toast worker");
        port.show(ToastMessage {
            service_id: ServiceId::Gateway,
            failure_category: FailureCategory::GatewayUnreachable,
            title: format!("GPT Remote 发布验收 {marker}"),
            body: format!("正式 AUMID GPTRemote.Operations 的 Windows toast 验收。{marker}"),
        })
        .expect("show installed-identity Windows toast");

        let history = windows::UI::Notifications::ToastNotificationManager::History()
            .expect("open notification history");
        let notifications = history
            .GetHistoryWithId(&windows::core::HSTRING::from(app_user_model_id.clone()))
            .expect("read installed notification history");
        let count = notifications.Size().expect("notification history size");
        let mut content_matched = false;
        for index in 0..count {
            let Ok(notification) = notifications.GetAt(index) else {
                continue;
            };
            let Ok(content) = notification.Content() else {
                continue;
            };
            let Ok(xml) = content.GetXml() else {
                continue;
            };
            if xml.to_string().contains(&marker) {
                content_matched = true;
                break;
            }
        }
        println!("TOAST_HISTORY_COUNT={count}");
        println!("TOAST_CONTENT_MATCHED={content_matched}");
        assert!(
            content_matched,
            "the exact toast marker must be present in Windows notification history"
        );

        if let Some(evidence_path) = std::env::var_os("GPT_REMOTE_TOAST_SMOKE_EVIDENCE_PATH") {
            let path = PathBuf::from(evidence_path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("create toast evidence directory");
            }
            let evidence = serde_json::json!({
                "schemaVersion": 1,
                "phase": "toast",
                "platform": "windows",
                "appUserModelId": app_user_model_id,
                "operationsAppRunning": operations_app_running,
                "historyCount": count,
                "markerMatched": content_matched,
            });
            std::fs::write(
                &path,
                serde_json::to_vec_pretty(&evidence).expect("serialize toast evidence"),
            )
            .expect("write toast evidence");
            eprintln!("TOAST_EVIDENCE={}", path.display());
        }

        port.shutdown();
        let hold_seconds = std::env::var("GPT_REMOTE_TOAST_SMOKE_HOLD_SECS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(8);
        std::thread::sleep(Duration::from_secs(hold_seconds));
    }
    #[test]
    #[ignore = "requires an interactive Windows notification session and visible notification smoke"]
    fn real_windows_toast_smoke_with_temporary_identity() {
        let app_user_model_id = format!("GPTRemote.Operations.Test.{}", uuid::Uuid::new_v4());
        let shortcut = TestShortcut::create(&app_user_model_id)
            .expect("register temporary Start Menu shortcut and AppUserModelID");
        println!("TOAST_AUMID={app_user_model_id}");
        println!("TOAST_SHORTCUT={}", shortcut.path.display());
        std::thread::sleep(Duration::from_secs(2));
        let port = WindowsToastPort::new(app_user_model_id.clone());
        port.initialize().expect("initialize WinRT toast worker");
        let result = port.show(ToastMessage {
            service_id: ServiceId::Gateway,
            failure_category: FailureCategory::GatewayUnreachable,
            title: "GPT Remote 服务故障".to_string(),
            body: "Gateway 发生故障（无法连接 Gateway）。打开 GPT Remote 运维应用查看详情。"
                .to_string(),
        });
        result.expect("show real Windows toast");
        let history = windows::UI::Notifications::ToastNotificationManager::History()
            .expect("open notification history");
        let notifications = history
            .GetHistoryWithId(&windows::core::HSTRING::from(app_user_model_id.clone()))
            .expect("read temporary notification history");
        let count = notifications.Size().expect("notification history size");
        println!("TOAST_HISTORY_COUNT={count}");
        assert!(
            count >= 1,
            "toast must be present in Windows notification history"
        );
        port.shutdown();
        let hold_seconds = std::env::var("GPT_REMOTE_TOAST_SMOKE_HOLD_SECS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(8);
        std::thread::sleep(Duration::from_secs(hold_seconds));
    }
}
