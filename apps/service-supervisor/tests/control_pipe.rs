#![cfg(windows)]

use service_supervisor::control::{
    ControlAction, ControlClient, ControlRequest, ControlServer, ControlStatus,
    control_pipe_name_for_runtime,
};
use tokio::time::{Duration, timeout};

#[test]
fn parses_only_exact_fixed_control_requests() {
    let status = ControlRequest::parse(br#"{"type":"status"}"#).expect("status request");
    assert!(matches!(status, ControlRequest::Status));

    let restart = ControlRequest::parse(
        br#"{"type":"restart","instanceId":"11111111-2222-4333-8444-555555555555"}"#,
    )
    .expect("restart request");
    assert!(matches!(restart, ControlRequest::Restart { .. }));

    for invalid in [
        br#"{"type":"restart","instanceId":"x","extra":true}"#.as_slice(),
        br#"{"type":"shell","command":"whoami"}"#.as_slice(),
        br#"{"type":"restart"}"#.as_slice(),
        br#"{"type":"status"} trailing"#.as_slice(),
    ] {
        assert!(
            ControlRequest::parse(invalid).is_err(),
            "invalid control frame was accepted: {}",
            String::from_utf8_lossy(invalid)
        );
    }
}

#[tokio::test]
async fn fixed_pipe_reports_status_and_rejects_stale_restart_requests() {
    let instance_id = "11111111-2222-4333-8444-555555555555";
    let runtime = tempfile::tempdir().expect("temporary runtime directory");
    let pipe_name =
        control_pipe_name_for_runtime(runtime.path()).expect("runtime-isolated pipe name");
    let (server, mut actions) = ControlServer::start(instance_id, pipe_name.clone()).unwrap();
    let client = ControlClient::new(pipe_name).unwrap();

    let status = timeout(Duration::from_secs(2), async { client.status().await })
        .await
        .expect("status request timed out")
        .expect("status request failed");
    assert_eq!(
        status,
        ControlStatus {
            ok: true,
            instance_id: instance_id.to_string(),
            code: "status".to_string(),
        }
    );

    let stale = client
        .restart("99999999-2222-4333-8444-555555555555")
        .await
        .expect("stale restart request failed");
    assert!(!stale.ok);
    assert_eq!(stale.code, "stale_instance");
    assert!(
        timeout(Duration::from_millis(100), actions.recv())
            .await
            .is_err()
    );

    let accepted = client
        .restart(instance_id)
        .await
        .expect("restart request failed");
    assert!(accepted.ok);
    assert_eq!(accepted.code, "accepted");
    assert!(matches!(actions.recv().await, Some(ControlAction::Restart)));
    drop(server);
}
