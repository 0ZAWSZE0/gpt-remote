# GPT Remote Operations

**Status:** ready-for-human

## Problem Statement

GPT Remote currently has a Web Control Plane for operating Codex Threads, but no dependable way for the Owner to inspect or control the local runtime services that make the deployment work. The Owner must remember terminal commands, infer whether the Gateway and Host Agent are healthy, and recover failed processes manually. A page hosted inside the Gateway cannot solve recovery because it is unavailable when the Gateway itself is stopped or broken.

The Codex app-server belongs to the Owner's existing ChatGPT/Codex desktop environment and Windows user profile. GPT Remote bridges that app-server to the Web UI; the desktop application remains solely responsible for account, login, and provider configuration. Running a management daemon as LocalSystem would lose that context, while making the Flutter UI own service lifetime would stop or orphan services when the window closes.

## Solution

Add a local operations subsystem with two new components:

- A Rust **Service Supervisor** running in the Owner's interactive Windows session.
- A Flutter **Operations App** that connects only to the Service Supervisor.

The Service Supervisor is started by a current-user Task Scheduler entry at login. It owns the Gateway and Host Agent process trees, observes their Lifecycle State and Health State, records Service Events and Audit Entries, and sends Windows failure notifications. The Host Agent remains the sole owner of the Codex app-server and exposes a Supervisor-only loopback management interface for nested status and restart operations.

The Operations App provides task-focused Services, Logs and Audit, and Settings pages, bounded Service Operations, configuration, Services-page Web Login Password management, event history, redacted Log Excerpts, Windows notifications, and read-only Network Readiness checks. It is the only formal management UI in the first release; no CLI is promised.

This work is governed by ADR-0016 (user-session Supervisor), ADR-0017 (operations state outside the Gateway), ADR-0018 (versioned loopback operations contract), ADR-0020 (task-focused Operations UI), and ADR-0021 (Web login password administration).

## Goals

1. Keep operations available when the Gateway is down or unhealthy.
2. Detect and explain the state of the Gateway, Host Agent, and Codex app-server.
3. Provide safe, allowlisted lifecycle controls without exposing arbitrary shell execution.
4. Preserve the existing Owner, Host Agent, app-server, Thread-content, and capability boundaries.
5. Keep management traffic local to the Owner's Windows session.
6. Produce durable, redacted diagnostic and audit evidence.
7. Deliver deterministic automated tests plus real Windows UI and process-control acceptance.
8. Package and upgrade the complete runtime as one version-consistent per-user suite.

## Non-goals

- A generic Windows service manager.
- Adding, deleting, or renaming arbitrary services.
- Arbitrary shell, PowerShell, command arguments, PID, process-name, or service-name controls.
- Managing a remote Codex Host or exposing Supervisor APIs over the LAN.
- Exposing management APIs or data through the Gateway Web Control Plane.
- Reading or writing Gateway Thread content or the Gateway SQLite database, except the explicitly confirmed one-time legacy copy and the bounded Web Login Password administration described by ADR-0021.
- Codex login, account switching, provider changes, configuration writes, plugin installation, or sandbox changes.
- Firewall mutation, automatic elevation, remote tunneling, TLS, MFA, passkeys, or public exposure.
- Full log archival, metrics dashboards, charts, terminals, or a file browser.
- PWA, mobile UI, tray integration, or automatic online updates.
- Treating Chromium or Flutter UI tests as a substitute for Windows process-control and notification smoke tests.

## Domain Model

Use the vocabulary in `GLOSSARY.md`. The central concepts are:

- **Managed Service**: one of `gateway`, `host-agent`, or `codex-app-server`.
- **Managed Instance**: a process launched by the Service Supervisor.
- **Unmanaged Instance**: a matching process launched outside the Service Supervisor.
- **Nested Managed Service**: the Codex app-server, owned by the Host Agent.
- **Lifecycle State**: process lifecycle, independent from Health State.
- **Health State**: whether the service is actually usable.
- **Desired State**: whether the Owner intends the service to be running or stopped.
- **Service Operation**: bounded start, stop, restart, force-stop, or inspect action.
- **Stack Operation**: dependency-ordered start-all or stop-all action.
- **Service Observation**: Lifecycle State + Health State + connectivity + recent evidence.
- **Service Event**, **Audit Entry**, and **Log Excerpt**: bounded diagnostic records.

The UI must not use these words as synonyms. A running process is not automatically healthy, and a disconnected Gateway is not automatically an unhealthy Host Agent.

## Component Responsibilities

### Service Supervisor (Rust)

- Run as a single instance in the Owner's interactive login session.
- Generate a per-session bearer token and random loopback port.
- Publish `supervisor-session.json` with restrictive current-user ACL.
- Start, stop, restart, force-stop, and observe Managed Instances.
- Bind child process trees with a Windows Job Object so children terminate when the Supervisor exits.
- Maintain Desired State and dependency ordering.
- Perform Health Checks, state transitions, bounded retries, and notifications.
- Own the Supervisor SQLite database, Service Events, Audit Entries, Log Excerpts, and operation records.
- Serve the versioned loopback HTTP/WebSocket API.
- Invoke the Host Agent management interface for nested app-server operations.
- Invoke the existing read-only LAN preflight only when requested.
- Never accept arbitrary commands, service discovery, PIDs, or remote connections.

### Operations App (Flutter)

- Read the Supervisor session descriptor and connect through loopback only.
- Render the Services page from the Service Tree and Service Observations.
- Submit confirmed Service Operations and show operation progress.
- Stream events and redacted Log Excerpts.
- Edit only allowlisted configuration fields.
- Show actionable Failure Categories and remediation.
- Require strict protocol major-version compatibility.
- Remain single-instance; activating a second launch focuses the existing window.
- Exit without stopping the Supervisor or Managed Instances.
- Default to Simplified Chinese UI; service names and protocol states remain English.

### Host Agent

- Continue to own the Codex app-server lifecycle and stdio session.
- Expose a loopback-only management interface for app-server observation and restart.
- Accept the management port/token only from Supervisor-provided environment variables.
- Never expose that management interface through the Gateway capability allowlist.
- Report Gateway Connectivity independently from Host Agent health.
- Keep app-server output bounded and redacted before relaying it to the Supervisor.

### Gateway and Web Control Plane

- Remain responsible for Owner authentication, Device sessions, Host routing, Thread metadata, and existing app-server relay behavior.
- Do not proxy Operations API requests.
- Do not read Supervisor state or expose a management button that requires remote access.
- Continue to support the existing LAN HTTP model and capability allowlist.

## Repository and Toolchain

- `apps/operations-app`: Flutter desktop application.
- `apps/service-supervisor`: Rust Service Supervisor.
- `packages/operations-protocol`: OpenAPI 3.1 and WebSocket JSON Schema contract plus generated/validated Rust and Dart artifacts.
- Existing `apps/gateway`, `apps/web`, `apps/host-agent`, and `packages/protocol` remain in place.
- Pin Flutter `3.50.0` and Dart `3.14.0`.
- The repository must provide a project wrapper that resolves `FLUTTER_ROOT` or the known `D:\tools\flutter` SDK without requiring Flutter on the shell PATH.
- Document the Windows Developer Mode/plugin-symlink and sandbox APPDATA workarounds in the development guide.
- The Flutter app communicates with the Supervisor only through HTTP/WebSocket; it does not use FFI, `flutter_rust_bridge`, or direct process APIs.

## Managed Service Matrix

| ID                 | Parent       |      Auto-start | Unexpected-exit auto-restart | Health Check                                                                          | First-version controls                    |
| ------------------ | ------------ | --------------: | ---------------------------: | ------------------------------------------------------------------------------------- | ----------------------------------------- |
| `gateway`          | none         |             yes |                          yes | Loopback `/api/health` with expected service identity                                 | inspect, start, stop, restart, force-stop |
| `host-agent`       | none         |             yes |                          yes | Loopback management health; Gateway Connectivity reported separately                  | inspect, start, stop, restart, force-stop |
| `codex-app-server` | `host-agent` | with Host Agent |                           no | Host Agent reports nested process and completed initialization/capability negotiation | inspect, restart                          |

The Supervisor must not directly own, signal, or identify the Codex app-server process by PID. App-server restart is delegated to the Host Agent.

### Defaults

- Gateway port: `8787`.
- Gateway bind address: `0.0.0.0` for existing LAN behavior.
- Gateway health endpoint: `http://127.0.0.1:<port>/api/health`.
- Host Agent Gateway URL: derived as `ws://127.0.0.1:<gateway-port>/ws/host`.
- Codex CLI: resolved from the Owner's `PATH` by default, configurable by path.
- Host Agent display name: current Windows hostname by default.
- Supervisor API: random loopback port; no fixed production port.
- Supervisor and Operations App language: Simplified Chinese with English service/protocol names.

## Ownership and Instance Rules

- A Managed Instance is identified by Supervisor-owned process handles and Job Object membership, never by a mutable PID stored across restarts.
- Existing Gateway or Host Agent processes not launched by the Supervisor are `Unmanaged`.
- Unmanaged Instances are observable but must not be automatically terminated, adopted, or controlled.
- The Operations App must instruct the Owner to stop the Unmanaged process manually, refresh and confirm that it exited, then use Start so the Supervisor launches a Managed Instance. The Supervisor must never signal, adopt, or terminate the external process by PID or process name. ADR-0019 records the ownership rationale.
- The Supervisor must never silently create a second instance if one is already running under its control.
- The Operations App and Service Supervisor are both single-instance.

## Lifecycle, Desired State, and Recovery

### Supervisor startup

1. Acquire a named single-instance mutex.
2. Open and migrate the Supervisor database.
3. Generate a new session token and select a free loopback port.
4. Write the session descriptor with current-user ACL.
5. Reconcile persisted Desired States.
6. Start Gateway when desired, wait for its health threshold, then start Host Agent when desired.
7. Begin Health Checks and WebSocket event publishing.

If the Supervisor exits unexpectedly, its Job Object terminates Managed Instances. The per-user Task Scheduler entry restarts the Supervisor, which restores the persisted desired state.

### Desired State

- `running`: the service should be running and supervised.
- `stopped`: the service should remain stopped.
- Owner-requested `Stop` or `Stop all` sets the relevant Desired State to `stopped`.
- Owner-requested `Start` or `Start all` sets Desired State to `running` only after the operation succeeds.
- A failed automatic restart does not silently change Desired State to stopped; the service enters `failed` for Owner review.

### Automatic restart

- Applies only to Gateway and Host Agent.
- Trigger only for an unexpected exit while Desired State is `running`.
- Backoff sequence: 5 seconds, 15 seconds, then 30 seconds.
- Maximum three restart attempts within a rolling 10-minute window.
- Exceeding the limit transitions the service to `failed` and stops automatic retries.
- A stable healthy period of 10 minutes resets the automatic-restart window.
- Owner-requested stop never triggers automatic restart.
- Codex app-server never auto-restarts in the first version because a crash may correspond to an interrupted Turn.

### Normal stop

- Request graceful shutdown and wait 15 seconds.
- If the process exits, transition to `stopped`.
- If it does not exit, transition to `stop-timed-out`; do not kill automatically.
- A separate Force Stop operation must require explicit confirmation.
- Restart uses the same graceful stop behavior and must not implicitly force-stop.

### Stack operations

**Start all**

1. Start Gateway if needed.
2. Require Gateway healthy within 60 seconds.
3. Start Host Agent.
4. Host Agent starts its nested Codex app-server.
5. Require Host Agent and app-server healthy within their thresholds.

If Gateway does not become healthy, do not start Host Agent and report the failed prerequisite.

**Stop all**

1. Stop Host Agent gracefully.
2. If Host Agent times out, pause and require Owner choice: Force stop or continue without stopping Gateway.
3. Stop Gateway gracefully.
4. Report every service that returned `stop-timed-out`.

### Operation rules

- Per-service mutations are serialized.
- Conflicting requests fail with `operation_in_progress`.
- Every mutation uses a client-provided operation ID and is idempotent for that ID.
- Start/Restart succeeds only when the target becomes healthy within 60 seconds.
- A health timeout returns a failed operation but does not kill the process by default.
- Operations continue when the Operations App exits.
- Cancel is a best-effort request accepted only before the Supervisor or Host Agent claims an irreversible process mutation. A `queued` or `running` display is not proof that cancellation remains possible; rejected cancellation must report `operation_too_late` and must not claim that the mutation was stopped.
- Force stop requires confirmation and records a high-severity Audit Entry.

### Confirmation rules

- No confirmation: Inspect, Start.
- Confirmation: Stop, Restart, Start all, Stop all.
- Strong confirmation: Force stop.
- Confirmation dialogs identify all affected Service Tree nodes and warn when Host Agent or app-server action can interrupt an active Turn.

## Lifecycle and Health Model

### Lifecycle States

- `stopped`
- `starting`
- `running`
- `stopping`
- `stop-timed-out`
- `failed`
- `unknown`

### Health States

- `healthy`
- `unhealthy`
- `unknown`

### Stack summary

- `healthy`: all required services healthy.
- `degraded`: required processes are alive but a dependency, nested service, or non-critical health check is impaired.
- `unhealthy`: one or more required services failed or unhealthy.
- `stopped`: explicitly desired stopped state is satisfied.
- `unknown`: the Supervisor lacks current evidence.

### Health probes

- Probe every 5 seconds by default; configurable from 5 to 60 seconds.
- Three consecutive failures transition Health State to `unhealthy`.
- Three consecutive successes transition Health State to `healthy`.
- No valid result for 15 seconds transitions Health State to `unknown`.
- Gateway health requires HTTP success and the expected Gateway service identity.
- Host Agent health requires the local management endpoint.
- Host Agent health does not require Gateway Connectivity.
- Gateway Connectivity is a separate value: `connected`, `disconnected`, or `unknown`.
- Codex app-server health is reported by Host Agent and requires nested-process presence plus completed initialization/capability negotiation.

### Failure Categories

At minimum:

- `gateway_unreachable`
- `gateway_invalid_response`
- `host_agent_unreachable`
- `host_agent_gateway_disconnected`
- `codex_cli_missing`
- `codex_not_authenticated`
- `app_server_start_failed`
- `app_server_crashed`
- `app_server_incompatible`
- `configuration_invalid`
- `insufficient_privileges`
- `unknown_failure`

The UI maps each category to a remediation message. It must not offer a credential-bypass path or ask the Supervisor to manipulate Codex login state.

## Configuration Model

The UI exposes only validated Service Definition fields.

| Scope            | Editable fields                                                          |
| ---------------- | ------------------------------------------------------------------------ |
| Gateway          | port, data directory                                                     |
| Host Agent       | display name, Codex CLI path                                             |
| Codex app-server | no independent startup fields; inherits Host Agent Codex CLI path        |
| Global           | health interval, log retention, LAN address, Supervisor login auto-start |

No arbitrary arguments, environment maps, command snippets, executable discovery, or extra services are accepted.

### Apply semantics

- Validate changes before saving.
- Running services store changes as Pending Configuration.
- A saved change that affects a running service marks `restartRequired=true`.
- Restart applies the Pending Configuration.
- On successful health, the Pending Configuration becomes the applied configuration and updates Last Known Good Configuration.
- On failure, retain the failed applied attempt, show its Failure Category, and offer `Rollback and restart` using Last Known Good Configuration.
- Do not automatically roll back when health fails because external causes may be responsible.
- Never apply partial configuration.

### Secrets

- Service configuration contains no passwords, bearer tokens, session cookies, or enrollment codes.
- The Operations App may set, read, or change the Gateway Web Login Password through the Supervisor-only password-admin operation. The Gateway stores the same password in an AES-256-GCM-encrypted local record; plaintext is never stored in Operations state, Service Configuration, or Audit Entries.
- Web Login Password setup and later changes use one non-confirmed password field authorized by the local Supervisor session. The field prefills the reversible current password when available; legacy one-way-hash records receive a generated replacement that must be saved once.
- A successful password change revokes all Web Control Plane sessions. The Operations App's Supervisor session remains independent.
- Supervisor management tokens are runtime-generated and excluded from user-editable configuration.
- Logging and event persistence must redact bearer tokens, password fields, session cookies, Authorization headers, and one-time enrollment codes.

## Operations Protocol

Use a versioned contract package at `packages/operations-protocol`.

- REST contract: OpenAPI 3.1.
- WebSocket event envelope: JSON Schema.
- Rust and Dart DTOs must be generated from or validated against the contract in CI.
- Unknown major versions are rejected.
- All Supervisor endpoints use the `/v1` prefix.

### Session descriptor

Path:

```text
%LOCALAPPDATA%\GPT Remote Operations\run\supervisor-session.json
```

Contents include protocol version, PID, loopback port, random bearer token, and start time. The file uses current-Owner-only ACL. It is replaced on every Supervisor start and removed during graceful shutdown. A stale descriptor must never be followed blindly.

### Supervisor REST surface

- `GET /v1/session`: handshake, protocol version, Supervisor version.
- `GET /v1/services`: Service Tree snapshot.
- `GET /v1/services/{id}`: one Service Observation.
- `GET /v1/services/{id}/events`: paginated Service Events.
- `GET /v1/services/{id}/logs`: redacted Log Excerpts.
- `POST /v1/services/{id}/operations`: inspect/start/stop/restart/force-stop or nested app-server restart.
- `GET /v1/operations/{id}`: operation result and progress.
- `POST /v1/operations/{id}/cancel`: cancel when still reversible.
- `POST /v1/stack/operations`: start-all or stop-all.
- `GET /v1/settings` and `PUT /v1/settings`: validated global settings.
- `POST /v1/network-readiness/check`: run the read-only preflight.
- `GET /v1/network-readiness/latest`: latest result.
- `WS /v1/events`: ordered observations, operation updates, events, log excerpts, notifications, and network results.

### Host Agent management surface

The Supervisor injects a random management port and token into the Host Agent environment. The Host Agent binds only `127.0.0.1` and exposes:

- `GET /v1/health`
- `GET /v1/app-server`
- `GET /v1/app-server/logs`
- `POST /v1/app-server/operations` with inspect or restart only
- `GET /v1/app-server/operations/{id}`

These endpoints are unavailable through the Gateway and must not be added to the Gateway Capability allowlist.

### Security

- Supervisor API binds only `127.0.0.1`.
- Requests require the session bearer token.
- Browser `Origin` requests not explicitly associated with the Operations App are rejected.
- The file ACL permits only the current Windows Owner and required system identities.
- Token comparison uses constant-time comparison.
- Request bodies are size-limited and schema-validated.
- No endpoint changes firewall rules, starts an elevated process, or executes arbitrary commands.
- The threat model does not defend against a malicious process already running with the same Windows user privileges.

### Error codes

At minimum:

- `confirmation_required`
- `force_stop_required`
- `invalid_configuration`
- `invalid_operation`
- `gateway_password_unavailable`
- `gateway_password_update_failed`
- `invalid_current_password`
- `invalid_password_payload`
- `network_preflight_unavailable`
- `not_authorized`
- `password_too_short`
- `operation_in_progress`
- `operation_not_found`
- `operation_not_supported`
- `operation_terminal`
- `operation_too_late`
- `protocol_incompatible`
- `rollback_unavailable`
- `service_not_found`
- `stale_operation`
- `supervisor_unavailable`

Errors use a stable code plus human-readable message and remediation metadata.

### Event ordering and replay

- Every persisted event has a monotonically increasing event ID.
- WebSocket clients receive a snapshot followed by ordered events.
- Reconnect includes the last received event ID; missed events are replayed from persistence.
- Duplicate event IDs are ignored by the Operations App.
- Event ordering is by Supervisor sequence, not wall-clock timestamp alone.

## Data and Retention

Paths:

- Install: `%LOCALAPPDATA%\Programs\GPT Remote Operations`
- Data: `%LOCALAPPDATA%\GPT Remote Operations`
- Supervisor DB: `%LOCALAPPDATA%\GPT Remote Operations\data\supervisor.db`
- Gateway default data: `%LOCALAPPDATA%\GPT Remote Operations\gateway-data`
- Host Agent default data: `%LOCALAPPDATA%\GPT Remote Operations\host-agent-data`

The Supervisor database stores:

- Service Definitions and applied/Pending Configuration
- Desired State
- Operation records
- Service Events
- Audit Entries
- Log Excerpts
- Last Known Good Configuration
- Network Readiness results
- Notification suppression state

Retention:

- Service Events: 7 days or 10,000 rows, whichever limit is reached first.
- Log Excerpts: 2 MiB per Managed Service and at most 7 days by default.
- Audit Entries: 90 days or 20,000 rows.
- The UI can lower log retention within a safe range but cannot disable Audit Entries.

The Supervisor must not read or write `apps/gateway/data/gpt-remote.db` or any Gateway Thread content during normal observation, operations, upgrade, backup, rollback, or restore. The only exception is the explicitly confirmed one-time legacy migration described under Packaging and Installation: it copies opaque SQLite bytes read-only through SQLite backup, never parses Thread content or modifies the source, and records source hashes to prove the source stayed unchanged.

## Operations App UX

### Window and theme

- Material 3 desktop UI.
- Follow system dark/light mode.
- Default window `1280x800`; minimum `1024x720`.
- Simplified Chinese labels; English Managed Service IDs and protocol state names.
- Keyboard focus, accessible labels, high-DPI rendering, and non-color status indicators are required.
- Closing the window exits the Operations App; the Supervisor continues.
- The app does not auto-start at login by default and has no tray mode in the first version.

### Primary navigation

- Fixed left navigation with three pages: Services, Logs and Audit, and Settings.
- The App starts on Services. Page and selected-service state persist only while the App is running.
- Global connection, active-operation, conflict, and configuration banners remain visible across pages.
- Navigation is keyboard accessible and indicates the current page with shape and text, not color alone.

### Services page

- A compact single-line page summary shows overall status and the `Start all` / `Stop all` controls.
- Managed Services render as content-sized, equal-height minimal Service Summary Cards. Normal desktop widths use a horizontal dependency chain; narrow windows switch to the same chain vertically.
- Directional arrows connect the cards directly to show `网关 → 本机助手 → Codex 引擎`; there is no separate dependency strip. Arrow semantics describe the relationship without relying on direction or color alone.
- Gateway, Host Agent, and Codex app-server use the concise Chinese user-facing names `网关`, `本机助手`, and `Codex 引擎`. Each card has a distinct visual icon; any nested-ownership explanation stays in Logs and Audit rather than adding another tag to the card.
- Each card shows only the visual icon, Chinese service name, top-right Service Status Point, a short abnormal-state hint when needed, and the applicable controls. Lifecycle State, Health State, Desired State, Failure Category, Instance Kind, health evidence, and current Service Operation remain available on Logs and Audit.
- The Service Status Point uses `red > yellow > green > gray` precedence: red for `failed`, `unhealthy`, or `stop-timed-out`; yellow for `starting`, `stopping`, `degraded`, unknown or disconnected Host Agent Gateway Connectivity, or `Unmanaged`; green only for a managed, running, healthy service with connected Gateway Connectivity where applicable; gray for `stopped` or an unknown state without an instance.
- A Service Status Point never replaces the explicit text states required for accessibility.
- A single stateful power control shows Start when a root service is stopped or failed and Stop when it is running or transitional. Restart, Force Stop, restart app-server, Start all, and Stop all remain separate controls. Controls may wrap but are not hidden behind an overflow menu.
- Clicking a card body or pressing Enter opens Logs and Audit with that service selected. Control buttons do not trigger navigation.
- Events, Audit Entries, Log Excerpts, configuration editors, and rollback controls do not render inside a Service Summary Card.

### Logs and Audit page

- A top service selector shows service name and Service Status Point. The first abnormal service is selected by default, otherwise Gateway; card navigation preselects the card service.
- A selected-service detail header shows recent health probes, consecutive success/failure counts, Gateway Connectivity, Instance ID, version, and About information when available.
- Tabs expose Events, Audit Entries, and Log Excerpts while preserving severity/category filters, pagination, real-time streaming, copy/export, retention notices, and replay-gap evidence.
- Service Events, Audit Entries, and Log Excerpts remain independently identified and presented; the page title does not collapse them into a single generic log stream.

### Settings page

- Internal tabs: Service Configuration, Global Settings, and Network Readiness.
- Service Configuration contains Gateway and Host Agent sections, Pending/Active/Applied/Last Known Good values, `restartRequired` guidance, failed-attempt evidence, and explicit Rollback controls.
- Global Settings contains health interval, log retention, LAN address, Supervisor login startup, and optional Operations App login startup. The WebUI no longer renders password setup or change forms; its unconfigured state directs the Owner to the Services page.
- Network Readiness remains read-only and keeps its existing preflight, privilege, remediation, and no-firewall-mutation behavior.

### Connection failure

If the Supervisor is unavailable:

- Show a blocking connection state with Retry.
- Offer Start Supervisor.
- Offer Open supervisor log.
- Offer controlled Restart Supervisor when the process exists but the API is unresponsive.
- Do not show fabricated or last-known data as live state; label cached data and timestamps explicitly.

## Network Readiness

- Manual, read-only check initiated from the Operations App.
- Requires an explicitly configured RFC1918 local address.
- The Supervisor invokes the existing LAN preflight logic without guessing an adapter.
- PASS/FAIL, partial evidence, Failure Categories, and `Next:` remediation are shown.
- No automatic elevation.
- Without administrator privileges, show `insufficient_privileges` and an actionable administrative remediation.
- The Operations App and Supervisor must not create, remove, or modify firewall rules or expose the Gateway publicly.

## Notifications

- The Supervisor emits a Windows toast when a Managed Service first enters `failed` or reaches three consecutive health failures.
- Notifications are delivered even when the Operations App is closed.
- Cooldown: 15 minutes per service and Failure Category.
- Recovery to healthy clears the cooldown.
- Notification history is represented by Service Events and, when emitted, Audit Entries.
- Notification-delivery failure is logged but must not crash the Supervisor.

## Packaging and Installation

- One per-user Inno Setup installer installs the Flutter Operations App, Rust Service Supervisor, compiled Host Agent, built Gateway artifacts, and a pinned Node runtime.
- The ChatGPT/Codex desktop application and its app-server are not bundled, logged in, or reconfigured by GPT Remote; the program only bridges the existing desktop runtime to the Web UI.
- The installer requires no administrator privileges.
- It registers a current-user Task Scheduler entry to start the Supervisor hidden at login.
- It creates any required Start Menu shortcut/AppUserModelID for Windows notifications.
- The application and Supervisor are single-instance.
- The installer supports explicit one-time migration from a detected existing Gateway data directory; it never overwrites or deletes the old data automatically. This is the only allowed Gateway database read: SQLite backup copies opaque bytes read-only to a new destination, does not parse or modify Thread content, and preserves the source primary/WAL/SHM hashes.
- Normal upgrade backups exclude the Gateway database and Gateway data directory. They preserve Supervisor state, Host Agent identity/data, Desired State, Task Scheduler state, the active-version transaction, and Operations-owned evidence only.
- Normal preflight validates the package manifest and Supervisor schema only; it does not open or parse any Gateway database. A corrupt or changed Gateway database cannot block a normal suite upgrade or be restored by that upgrade.
- Upgrade gracefully stops the Supervisor; the Job Object terminates Managed Instances; binaries are replaced; the scheduled Supervisor restarts and restores Desired State. The installer warns that the stack will be briefly unavailable. If setup ends after shutdown but before activation, `DeinitializeSetup` restarts the old active suite and preserves the rollback record without force-killing. Normal manifest/activation failures continue through the rollback helper.
- No automatic online update in the first version.
- Uninstall stops the Supervisor, removes the login task, and preserves data by default. A separate unchecked `Delete local operations data` option must be explicit.
- Code signing is required before distribution outside the Owner's trusted machine.

## Security and Privacy

- The Supervisor does not require administrative privileges for normal service lifecycle operations.
- No credentials are stored in the operations database.
- The bearer token is session-scoped and current-user-readable only.
- The Operations App never receives Gateway Thread content.
- The Gateway cannot call Supervisor APIs.
- The Host Agent management interface is loopback-only and Supervisor-only.
- All process commands are fixed by Service Definitions.
- All logs and events are redacted before persistence.
- Installer and Supervisor must not modify firewall, UAC, Codex authentication, or Gateway capability policy.

## Testing Decisions

### Rust

- State-machine tests for Lifecycle, Desired, Health, restart backoff, and stop timeout.
- Process-fixture tests for start/stop/restart/force-stop, Job Object cleanup, and Unmanaged Instance detection.
- Configuration validation, pending apply, Last Known Good, and rollback tests.
- Secret redaction and retention boundary tests.
- Single-instance and stale session descriptor tests.
- API authorization, Origin rejection, protocol mismatch, idempotency, and operation conflict tests.
- Notification suppression tests.

### Protocol

- Validate checked-in OpenAPI and WebSocket schemas.
- Generate/check Rust and Dart DTO compatibility.
- Test stable error codes and unknown-field behavior.

### Flutter

- Widget tests for all state and Failure Category presentations.
- Golden screenshots at `1440x900` dark/light and `1024x720`.
- Tests for long service names, high DPI, keyboard navigation, confirmation dialogs, and cached-data labeling.
- No completion claim based only on mocked widget tests.

### Windows integration

- Real Supervisor process with test-only Managed Service fixtures.
- Real Gateway and Host Agent smoke tests with no real Codex Turn required for lifecycle testing.
- Real Host Agent nested app-server management smoke when Codex CLI is available.
- Real per-user Task Scheduler login-start and Windows toast smoke.
- Verify no firewall/network configuration changes during Network Readiness checks.
- Verify clean shutdown, Job Object child cleanup, upgrade stop/restart, and uninstall data-preservation behavior.

### Repository gate

The existing `pnpm verify` full profile must invoke or compose:

- Existing TypeScript, Gateway, Web, Rust Host Agent, PowerShell, tracker, and protocol checks.
- Rust Supervisor format, Clippy, tests, and contract checks.
- Flutter `pub get --enforce-lockfile`, analyze, tests, and Windows build smoke using a project wrapper for the pinned Flutter SDK.
- Operations protocol validation.
- Operations screenshot/UI E2E when the Windows fixture is available.

The fast pre-commit profile remains a fast subset and must not run the full Windows E2E suite.

## Acceptance Criteria

- [x] The Service Supervisor runs in the Owner's login session and is the only controller of Gateway and Host Agent Managed Instances.
- [x] Codex app-server remains owned by Host Agent and is exposed only through its loopback management interface.
- [x] The Operations App connects through the versioned authenticated loopback contract and refuses incompatible protocol majors.
- [ ] Services uses compact Service Summary Cards with the agreed composite Service Status Point, responsive layout, ownership labelling, and unchanged controls.
- [ ] Fixed left navigation separates Services, Logs and Audit, and Settings while keeping global banners visible across pages.
- [x] Lifecycle State, Health State, Desired State, Gateway Connectivity, and Failure Category are displayed independently.
- [x] Start, Stop, Restart, Force stop, Start all, Stop all, and nested app-server Restart follow the agreed confirmation and timeout semantics.
- [x] Unexpected Gateway and Host Agent exits use bounded backoff; Owner stops do not auto-restart; app-server does not auto-restart.
- [x] Unmanaged Instances are never silently adopted, terminated, or duplicated.
- [x] Pending Configuration, `restartRequired`, Last Known Good, and explicit Rollback behavior are implemented.
- [x] Service Events, Audit Entries, and Log Excerpts obey retention and redaction rules.
- [x] Network Readiness is read-only, does not guess an adapter, never mutates firewall state, and reports privilege limitations.
- [x] The Supervisor emits Windows failure notifications with the agreed cooldown.
- [ ] The app supports Simplified Chinese, Material 3 dark/light themes, the specified window sizes, and accessible non-color status indicators. Automated UI/golden checks pass; manual DPI and accessibility acceptance remains human-only and is tracked in Ticket 16.
- [x] Automated tests cover Supervisor state/process behavior, protocol compatibility, Flutter widget/golden behavior, and real Windows process fixtures.
- [x] The unified per-user installer, login task, upgrade interruption, and uninstall data-preservation behavior are verified on Windows.
- [x] No management endpoint is exposed through the Gateway, LAN, or public network.
- [x] Gateway Thread content and the Gateway database remain untouched by Operations.

- [ ] Clean standard-user sign-out/sign-in on a real Windows VM; automated task registration is not a substitute.
- [ ] Visible Notification Center toast confirmation for the final installed identity; emission/cooldown tests are automated.
- [ ] Manual DPI and screen-reader/keyboard accessibility review on real hardware.
- [ ] Release certificate signing and SmartScreen/distribution verification.
- [ ] One live Web UI bridge smoke against the Owner's existing ChatGPT/Codex desktop app-server; the suite must not perform or modify ChatGPT/OpenAI login.
- [ ] Owner release sign-off for final hashes and residual decisions.

Agent-completed items are checked only where final code/tests and Windows smoke cover them. The unchecked items above and the manual UI item are tracked in `docs/features/gpt-remote-operations/acceptance/16-real-windows-release-acceptance.md`; Ticket 16 remains `ready-for-human`.

## Out of Scope

- Arbitrary Windows service discovery or CRUD.
- User-defined commands, arguments, environment maps, or process selectors.
- Terminal, shell, file manager, log download of complete unbounded files.
- Remote management, LAN management, public ingress, TLS, VPN, or tunnel.
- Firewall mutation or silent elevation.
- Account switching, Codex login automation, provider changes, plugin installation, or sandbox bypass.
- Automatic online updates.
- System tray, mobile Flutter targets, and background UI notifications beyond the Supervisor toast.
- Metrics, charts, tracing platforms, or long-term log archives.
- Multi-user ownership or shared-device isolation.

## Risks and Mitigations

- **Windows notifications require app identity**: install a Start Menu shortcut/AUMID and verify real toast delivery.
- **Flutter Developer Mode/plugin symlink friction**: pin Flutter 3.50.0 and document the project wrapper and sandbox workaround.
- **Supervisor crash kills children**: a per-user scheduled task restarts the Supervisor and restores Desired State; real process tests must prove Job Object cleanup.
- **Host Agent management endpoint exposure**: bind loopback only, inject a per-start token, reject browser origins, and test it is absent from the Gateway capability policy.
- **Process identity confusion**: use Supervisor-owned handles/Job Object membership, never PID persistence; mark external processes Unmanaged.
- **Operational data leakage**: redact before persistence and keep the database under current-user ACL.
- **Configuration regression**: preserve Last Known Good and require explicit rollback.
- **LAN preflight needs elevation**: report partial readiness and remediation; never silently elevate.
- **Installer/version skew**: one unified installer and protocol/version compatibility refusal.

## Further Notes

- The existing release-hardening baseline remains the current product foundation.
- The first release intentionally remains single-Owner and single-machine.
- Future extension points: Linux Supervisor, tray UI, remote troubleshooting, code signing/update service, and additional declared services. None are part of this spec.
