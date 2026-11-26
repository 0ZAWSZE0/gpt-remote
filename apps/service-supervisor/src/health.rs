use crate::definition::HealthCheckSpec;
use crate::operations_contract::{FailureCategory, HealthProbeResult};
use chrono::{SecondsFormat, Utc};
use reqwest::Client;
use serde_json::Value;

pub struct HealthProbeReport {
    pub result: HealthProbeResult,
    pub failure_category: Option<FailureCategory>,
    pub checked_at: String,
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
