# gpt-remote

Self-hosted remote control for Codex Hosts, with a responsive web interface for the Owner.

## Language

**Owner**:
The sole human account authorized to use this deployment and the owner of all paired Devices and Codex Hosts.
_Avoid_: User, tenant, admin

**Bootstrap**:
The one-time first-run process that establishes the Owner's password and control-plane configuration. The normal first-run path is the local Operations App; Gateway setup APIs may remain available for compatibility and recovery.
_Avoid_: Signup, registration, onboarding

**Codex Host**:
A machine that owns projects, tool execution, Codex credentials, and app-server state for one or more Threads.
_Avoid_: Server, node, computer

**Project**:
A named local workspace known to a Codex Host, with one or more root paths. Every Thread belongs to at most one Project.
_Avoid_: Repository, folder, workspace tab

**Project Tree**:
The Web Control Plane sidebar presentation that lists Project folders separately from a collapsible Recent section containing Threads. A Thread may be associated by Project ID or by its working directory when older records omit the Project ID.
_Avoid_: Chat list, flat history, other conversations

**Host Agent**:
The process on a Codex Host that maintains the Host's connection to the Gateway and carries out operations requested through the Web Control Plane.
_Avoid_: Daemon, worker, bridge

**Host Enrollment**:
The one-time process that binds a Host Agent identity to the Owner's Gateway.
_Avoid_: Pairing, registration, setup

**Gateway**:
The central service that authenticates the Owner, routes requests between Devices and Host Agents, and maintains control-plane metadata without owning Thread content.
_Avoid_: Proxy, relay, backend

**Web Control Plane**:
The browser-facing service through which the Owner selects Codex Hosts and operates Threads.
_Avoid_: Web app, dashboard, portal

**Web Login Password**:
The single Owner password that authenticates a browser to the Web Control Plane. It is stored by the Gateway in a reversible AES-GCM-encrypted local record, using a user-local key, so the authenticated Operations App can echo the current value. It is configured from the Services page in the local Operations App. When absent, the Operations App generates a strong random password.
_Avoid_: Gateway password, admin password, setup password

**Device**:
A phone or browser installation authenticated as the Owner for access to allowlisted Codex Hosts.
_Avoid_: Client, phone, browser

**Capability**:
An app-server method or notification that the Gateway permits the Web Control Plane to use.
_Avoid_: Permission, scope, feature

**Thread**:
A durable Codex conversation tied to a project and stored by its Codex Host.
_Avoid_: Chat, session, task

**Thread Draft**:
An unsent Host, project, model, and prompt selection that has not yet become a Thread.
_Avoid_: Empty chat, draft session, new task

**Thread Lease**:
The exclusive right of one connected surface to drive a Turn in a Thread.
_Avoid_: Lock, ownership, control

**Thread Driver**:
The Device that holds a Thread's Lease and may start, steer, or interrupt its Turn.
_Avoid_: Controller, owner, writer

**Thread Viewer**:
A Device receiving a Thread's live events without the right to drive its Turn.
_Avoid_: Watcher, observer, reader

**Thread Activity Group**:
A contiguous run of reasoning, intermediate commentary, file, command, and tool activity within a Turn, presented as a live process stream while running and a collapsible summary once completed.
_Avoid_: Tool card, activity batch, raw tool log

**Turn**:
One execution cycle in a Thread initiated by an Owner instruction and ending when Codex completes or is interrupted.
_Avoid_: Run, request, job

**Approval**:
A request from Codex that asks the Owner to authorize a consequential Codex Host action before it proceeds.
_Avoid_: Prompt, confirmation, permission

**Managed Service**:
One of the known GPT Remote runtime components managed by the Service Supervisor: the Gateway, the Host Agent, or the Codex app-server.
_Avoid_: Service, process, daemon

**Service Supervisor**:
The local process spawned and lifecycle-bound by the **Operations App** in the **Owner**'s Windows session that controls **Managed Services** and remains available when the **Gateway** is down.
_Avoid_: Manager, watchdog, controller, Windows Service

**Operations App**:
The Flutter desktop application that owns the lifecycle of the **Service Supervisor** and **Managed Services**, through which the **Owner** inspects and controls them.
_Avoid_: Management app, admin app, dashboard

**Nested Managed Service**:
A Managed Service whose lifecycle is owned by another Managed Service and controlled through it; the Codex app-server is nested under the Host Agent.
_Avoid_: Child process, helper service

**Managed Instance**:
A running Managed Service process that was started and is supervised by the Service Supervisor.
_Avoid_: Child process, owned process

**Unmanaged Instance**:
A running Managed Service process that was not started by the Service Supervisor; it may be observed but is not automatically adopted or controlled.
_Avoid_: Orphan, external process

**Desired State**:
The state the Owner intends a Managed Service to occupy: running or stopped.
_Avoid_: Desired status, target state

**Health Check**:
An independent probe with its own timeout that determines whether a Managed Service is actually usable.
_Avoid_: Status check, heartbeat

**Service Event**:
A time-stamped lifecycle, health, or control occurrence recorded by the Service Supervisor for diagnosis.
_Avoid_: Log line, metric

**Failure Notification**:
A Supervisor-originated Windows toast for a Managed Service failure transition, suppressed by service and Failure Category for 15 minutes and cleared by recovery to healthy.
_Avoid_: Alert, log notification

**Force Stop**:
A confirmed Service Operation that terminates a Managed Service after normal shutdown has failed or timed out.
_Avoid_: Kill, terminate

**Stack Operation**:
A group Service Operation that starts or stops all Managed Services in dependency order.
_Avoid_: Batch command, global action

**Gateway Connectivity**:
Whether the Host Agent currently has a usable connection to the Gateway, reported independently from Host Agent health.
_Avoid_: Gateway status, host connection

**Service Definition**:
The fixed metadata and validated configuration that describe how the Service Supervisor starts and checks a Managed Service.
_Avoid_: Custom service, user command

**Pending Configuration**:
Validated configuration that has been saved for a Managed Service but has not yet been applied by a restart.
_Avoid_: Draft config, unsaved config

**Active Configuration**:
The immutable configuration revision handed to the latest Managed Instance generation. It may be a failed candidate that never reached healthy.
_Avoid_: Current config, running config

**Applied Configuration**:
The latest immutable configuration revision that completed a healthy restart. It remains distinct from Pending Configuration and Last Known Good Configuration while a failed candidate is active.
_Avoid_: Saved config, live config

**Last Known Good Configuration**:
The most recent applied Service Definition configuration that previously reached healthy.
_Avoid_: Backup config, previous config

**Log Excerpt**:
A bounded, redacted portion of a Managed Service's process output retained for diagnosis.
_Avoid_: Service log, full log

**Service Tree**:
The Owner-facing hierarchy of Managed Services that reflects nested ownership; the Codex app-server appears beneath the Host Agent.
_Avoid_: Service list, flat inventory

**Network Readiness**:
Read-only evidence that the Gateway listener, health endpoints, private adapter, and firewall policy support LAN access.
_Avoid_: Firewall status, network health

**Audit Entry**:
A durable record of a Service Operation, its confirmation, outcome, and timing.
_Avoid_: Log, history

**Failure Category**:
A stable diagnosis of why a Managed Service is not healthy, used to present a specific remediation path.
_Avoid_: Error string, status code

**Lifecycle State**:
Whether a Managed Service is stopped, starting, running, stopping, stop-timed-out, failed, or unknown.
_Avoid_: Status, availability

**Health State**:
The result of an independent health check for a Managed Service: healthy, unhealthy, or unknown.
_Avoid_: Status, process state

**Service Operation**:
A bounded action against a Managed Service: start, stop, restart, force stop, or inspect.
_Avoid_: Command, job, task

**Service Observation**:
The composite operational view of a Managed Service built from its Lifecycle State, Health State, and recent status events or log evidence.
_Avoid_: Metric, dashboard status

**Service Summary Card**:
A compact presentation of one Managed Service on the Services page, containing its operational state and immediate controls but not detailed events, logs, or configuration.
_Avoid_: Service tile, service widget

**Service Status Point**:
A color indicator on a Service Summary Card that represents end-to-end availability from Lifecycle State, Health State, Gateway Connectivity where applicable, and ownership; it supplements and never replaces explicit text status.
_Avoid_: Health light, process light

**Services Page**:
The Operations App page where Managed Services are summarized as minimal icon-led Service Summary Cards connected by directional arrows in `网关 → 本机助手 → Codex 引擎` order, with lifecycle controls, Web Login Password management, and detailed evidence linked through Logs and Audit.
_Avoid_: Dashboard, service tree page

**Logs and Audit Page**:
The Operations App page that presents Service Events, Audit Entries, and Log Excerpts for the selected Managed Service.
_Avoid_: Logs page, event page

**Settings Page**:
The Operations App page that presents Service Configuration, rollback, global runtime settings, and Network Readiness.
_Avoid_: Configuration page, admin page
