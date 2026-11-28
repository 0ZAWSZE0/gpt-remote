use crate::operations_contract::OperationAction;

pub fn wire_name(action: OperationAction) -> &'static str {
    match action {
        OperationAction::Inspect => "inspect",
        OperationAction::Start => "start",
        OperationAction::Stop => "stop",
        OperationAction::Restart => "restart",
        OperationAction::ForceStop => "force-stop",
        OperationAction::Rollback => "rollback",
        OperationAction::StartAll => "start-all",
        OperationAction::StopAll => "stop-all",
    }
}
