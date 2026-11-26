use crate::definition::{HealthCheckSpec, ManagementEndpointSpec};
use crate::operations_contract::{
    AppServerObservation, FailureCategory, GatewayConnectivity, HealthProbeResult, HostAgentHealth,
    PROTOCOL_MAJOR, PROTOCOL_MAJOR_HEADER,
};
use chrono::{SecondsFormat, Utc};
use reqwest::Client;
use serde_json::Value;

pub struct HealthProbeReport {
    pub result: HealthProbeResult,
    pub failure_category: Option<FailureCategory>,
    pub checked_at: String,
}

pub struct HostAgentProbeReport {
    pub result: HealthProbeResult,
    pub failure_category: Option<FailureCategory>,
    pub checked_at: String,
    pub gateway_connectivity: Option<GatewayConnectivity>,
    pub app_server: Option<AppServerObservation>,
    pub app_server_failure: Option<FailureCategory>,
}

pub async fn probe_host_agent(
    client: &Client,
    management: &ManagementEndpointSpec,
    expected_instance_id: &str,
) -> HostAgentProbeReport {
    let mut gateway_connectivity = None;
    let mut app_server = None;
    let mut app_server_failure = None;
    let checked_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);

    let health_response = client
        .get(&management.health_url)
        .bearer_auth(&management.token)
        .header(PROTOCOL_MAJOR_HEADER, PROTOCOL_MAJOR.to_string())
        .send()
        .await;
    let (result, failure_category) = match health_response {
        Ok(response) if response.status().is_success() => {
            match response.json::<HostAgentHealth>().await {
                Ok(health)
                    if health.service == management.expected_service
                        && health.instance_id == expected_instance_id
                        && health.protocol_major == PROTOCOL_MAJOR =>
                {
                    gateway_connectivity = Some(health.gateway_connectivity);
                    (HealthProbeResult::Healthy, None)
                }
                _ => (
                    HealthProbeResult::Unhealthy,
                    Some(FailureCategory::HostAgentInvalidResponse),
                ),
            }
        }
        Ok(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::HostAgentInvalidResponse),
        ),
        Err(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::HostAgentUnreachable),
        ),
    };

    if result == HealthProbeResult::Healthy {
        let response = client
            .get(&management.app_server_url)
            .bearer_auth(&management.token)
            .header(PROTOCOL_MAJOR_HEADER, PROTOCOL_MAJOR.to_string())
            .send()
            .await;
        match response {
            Ok(response) if response.status().is_success() => {
                match response.json::<AppServerObservation>().await {
                    Ok(observation) if observation.protocol_major == PROTOCOL_MAJOR => {
                        app_server = Some(observation);
                    }
                    _ => app_server_failure = Some(FailureCategory::HostAgentInvalidResponse),
                }
            }
            Ok(_) => app_server_failure = Some(FailureCategory::HostAgentInvalidResponse),
            Err(_) => app_server_failure = Some(FailureCategory::HostAgentUnreachable),
        }
    }

    HostAgentProbeReport {
        result,
        failure_category,
        checked_at,
        gateway_connectivity,
        app_server,
        app_server_failure,
    }
}

pub async fn probe_unmanaged_gateway(
    client: &Client,
    health: &HealthCheckSpec,
) -> HealthProbeReport {
    let checked_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let response = client.get(&health.url).send().await;
    let (result, failure_category) = match response {
        Ok(response) if response.status().is_success() => match response.json::<Value>().await {
            Ok(body)
                if body.get("ok").and_then(Value::as_bool) == Some(true)
                    && body.get("service").and_then(Value::as_str)
                        == Some(health.expected_service.as_str()) =>
            {
                (HealthProbeResult::Healthy, None)
            }
            _ => (
                HealthProbeResult::Unhealthy,
                Some(FailureCategory::GatewayInvalidResponse),
            ),
        },
        Ok(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayInvalidResponse),
        ),
        Err(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayUnreachable),
        ),
    };
    HealthProbeReport {
        result,
        failure_category,
        checked_at,
    }
}

pub async fn probe_gateway(
    client: &Client,
    health: &HealthCheckSpec,
    expected_instance_id: &str,
) -> HealthProbeReport {
    let checked_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let response = client.get(&health.url).send().await;
    let (result, failure_category) = match response {
        Ok(response) if response.status().is_success() => match response.json::<Value>().await {
            Ok(body)
                if body.get("ok").and_then(Value::as_bool) == Some(true)
                    && body.get("service").and_then(Value::as_str)
                        == Some(health.expected_service.as_str())
                    && body.get("instanceId").and_then(Value::as_str)
                        == Some(expected_instance_id) =>
            {
                (HealthProbeResult::Healthy, None)
            }
            _ => (
                HealthProbeResult::Unhealthy,
                Some(FailureCategory::GatewayInvalidResponse),
            ),
        },
        Ok(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayInvalidResponse),
        ),
        Err(_) => (
            HealthProbeResult::Unhealthy,
            Some(FailureCategory::GatewayUnreachable),
        ),
    };
    HealthProbeReport {
        result,
        failure_category,
        checked_at,
    }
}
