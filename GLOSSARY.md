# gpt-remote

Self-hosted remote control for Codex Hosts, with a responsive web interface for the Owner.

## Language

**Owner**:
The sole human account authorized to use this deployment and the owner of all paired Devices and Codex Hosts.
_Avoid_: User, tenant, admin

**Bootstrap**:
The one-time first-run process that establishes the Owner's password and control-plane configuration.
_Avoid_: Signup, registration, onboarding

**Codex Host**:
A machine that owns projects, tool execution, Codex credentials, and app-server state for one or more Threads.
_Avoid_: Server, node, computer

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

**Turn**:
One execution cycle in a Thread initiated by an Owner instruction and ending when Codex completes or is interrupted.
_Avoid_: Run, request, job

**Approval**:
A request from Codex that asks the Owner to authorize a consequential Codex Host action before it proceeds.
_Avoid_: Prompt, confirmation, permission
