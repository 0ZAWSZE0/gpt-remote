# Never control Unmanaged Instances

## Decision

The Service Supervisor may observe a matching Gateway or Host Agent process that it did not launch, classify it as an Unmanaged Instance, and explain the condition. It must never signal, adopt, terminate, force-stop, or otherwise control that external process, and it must never persist or target a PID for later control.

For root services, the Operations App instructs the Owner to stop the external process manually, refresh and confirm that it exited, then use Start so the Supervisor launches a Managed Instance. For the nested Codex app-server, control remains with the owning Host Agent.

## Rationale

PID reuse, inherited handles, active Turns, and unknown process ownership make automatic control unsafe. Superseding an external process by PID could terminate an unrelated process or conceal a stale or duplicated runtime. The safe behavior is to fail closed, preserve ownership boundaries, and require an explicit Owner action in the process's original control context.

## Consequences

Unmanaged Instances appear as non-color, explicitly labelled states with manual remediation. Start, Stop, Restart, Force Stop, and stack operations remain unavailable until the external process exits and the Owner starts the service under the Supervisor. The Operations App and Supervisor never claim that a cancelled, adopted, or forced transition occurred.
