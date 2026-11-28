use service_supervisor::operation_action::wire_name;
use service_supervisor::operations_contract::OperationAction;

#[test]
fn operation_action_wire_names_remain_protocol_stable() {
    let cases = [
        (OperationAction::Inspect, "inspect"),
        (OperationAction::Start, "start"),
        (OperationAction::Stop, "stop"),
        (OperationAction::Restart, "restart"),
        (OperationAction::ForceStop, "force-stop"),
        (OperationAction::Rollback, "rollback"),
        (OperationAction::StartAll, "start-all"),
        (OperationAction::StopAll, "stop-all"),
    ];

    for (action, expected) in cases {
        assert_eq!(wire_name(action), expected);
    }
}
