use crate::operations_contract::{
    GatewayConfiguration, GlobalSettings, HostAgentConfiguration, ServiceId,
};
use crate::persistence::ServiceConfiguration;
use serde_json::Value;
use std::net::Ipv4Addr;
use std::path::{Component, Path};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigurationValidationError {
    pub message: String,
    pub remediation: &'static str,
}

impl ConfigurationValidationError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            remediation: "Use only the documented fields with valid absolute paths and retry.",
        }
    }
}

pub fn parse_service_configuration(
    service_id: ServiceId,
    value: Value,
) -> Result<ServiceConfiguration, ConfigurationValidationError> {
    match service_id {
        ServiceId::Gateway => {
            let configuration =
                serde_json::from_value::<GatewayConfiguration>(value).map_err(|error| {
                    ConfigurationValidationError::new(format!(
                        "Gateway Configuration must contain exactly port and dataDirectory: {error}"
                    ))
                })?;
            validate_gateway(&configuration)?;
            Ok(ServiceConfiguration::Gateway(configuration))
        }
        ServiceId::HostAgent => {
            let configuration = serde_json::from_value::<HostAgentConfiguration>(value).map_err(
                |error| {
                    ConfigurationValidationError::new(format!(
                        "Host Agent Configuration must contain exactly displayName and codexCliPath: {error}"
                    ))
                },
            )?;
            validate_host_agent(&configuration)?;
            Ok(ServiceConfiguration::HostAgent(configuration))
        }
        ServiceId::CodexAppServer => Err(ConfigurationValidationError {
            message: "Codex app-server has no independent Service Configuration.".to_string(),
            remediation: "Edit the Host Agent Codex CLI path instead.",
        }),
    }
}

pub fn parse_global_settings(value: Value) -> Result<GlobalSettings, ConfigurationValidationError> {
    let settings = serde_json::from_value::<GlobalSettings>(value).map_err(|error| {
        ConfigurationValidationError::new(format!(
            "Global settings must contain exactly healthIntervalSeconds, logRetentionDays, lanAddress, supervisorLoginStart, and operationsAppLoginStart: {error}"
        ))
    })?;
    if !(5..=60).contains(&settings.health_interval_seconds) {
        return Err(ConfigurationValidationError::new(
            "healthIntervalSeconds must be between 5 and 60.",
        ));
    }
    if !(1..=7).contains(&settings.log_retention_days) {
        return Err(ConfigurationValidationError::new(
            "logRetentionDays must be between 1 and 7.",
        ));
    }
    if let Some(lan_address) = settings.lan_address.as_deref() {
        let address = lan_address.parse::<Ipv4Addr>().map_err(|_| {
            ConfigurationValidationError::new(
                "lanAddress must be null or an explicit RFC1918 IPv4 address.",
            )
        })?;
        if !address.is_private() {
            return Err(ConfigurationValidationError::new(
                "lanAddress must be an RFC1918 private IPv4 address; public and wildcard addresses are rejected.",
            ));
        }
    }
    Ok(settings)
}

fn validate_gateway(
    configuration: &GatewayConfiguration,
) -> Result<(), ConfigurationValidationError> {
    if configuration.port == 0 {
        return Err(ConfigurationValidationError::new(
            "Gateway port must be between 1 and 65535.",
        ));
    }
    validate_absolute_directory("dataDirectory", &configuration.data_directory)
}

fn validate_host_agent(
    configuration: &HostAgentConfiguration,
) -> Result<(), ConfigurationValidationError> {
    let display_name = configuration.display_name.trim();
    if display_name.is_empty() || display_name != configuration.display_name {
        return Err(ConfigurationValidationError::new(
            "displayName must be non-empty without leading or trailing whitespace.",
        ));
    }
    if display_name.chars().count() > 64 || display_name.chars().any(char::is_control) {
        return Err(ConfigurationValidationError::new(
            "displayName must be at most 64 characters and contain no control characters.",
        ));
    }
    validate_absolute_path("codexCliPath", &configuration.codex_cli_path)?;
    let path = Path::new(&configuration.codex_cli_path);
    if !path.is_file() {
        return Err(ConfigurationValidationError::new(
            "codexCliPath must reference an existing file.",
        ));
    }
    Ok(())
}

fn validate_absolute_directory(
    field: &str,
    value: &str,
) -> Result<(), ConfigurationValidationError> {
    let path = validate_absolute_path(field, value)?;
    if path.parent().is_none() {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must not be a filesystem root."
        )));
    }
    if path.exists() && !path.is_dir() {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must reference a directory, not a file."
        )));
    }
    Ok(())
}

fn validate_absolute_path<'a>(
    field: &str,
    value: &'a str,
) -> Result<&'a Path, ConfigurationValidationError> {
    if value.trim() != value || value.is_empty() {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must be a non-empty absolute path without surrounding whitespace."
        )));
    }
    let path = Path::new(value);
    if !path.is_absolute() {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must be an absolute path."
        )));
    }
    if path.parent().is_none() {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must not be a filesystem root."
        )));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err(ConfigurationValidationError::new(format!(
            "{field} must not contain '.' or '..' components."
        )));
    }
    Ok(path)
}
