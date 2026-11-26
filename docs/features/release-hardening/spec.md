# Release Hardening

**Status:** ready-for-human

## Problem Statement

The Owner has a working Web Control Plane for the Codex Host, but the release is not yet easy to trust as a repeatable engineering system. The current verification path depends on manually remembering several commands and live environment setup. The UI end-to-end suite can depend on a real Owner password, an online Codex Host, and a pre-existing Thread, so a missing prerequisite can look like a successful run. The local Markdown tracker is mixed with Host Agent test data and is currently ignored by version control. LAN access is manually inferred from startup logs rather than checked against the actual listener, health endpoints, firewall rule, and administrator state. Physical-device acceptance is also still outstanding.

The Owner needs the same working product to become a reliable release-hardening baseline: durable issue history, one authoritative verification gate, hermetic browser tests, explicit live smoke evidence, machine-checkable LAN readiness, and an honest separation between automated coverage and physical-phone acceptance.

## Solution

Turn the existing Web Control Plane into a verifiable release candidate without changing its product boundary.

The solution provides:

- A durable local Markdown tracker for specs, maps, and tickets, separated from runtime scratch data.
- A single verification gate that checks the Gateway, Web Control Plane, shared protocol, Host Agent, and operator scripts.
- Regression coverage for Owner session lifecycle and Host capability trust boundaries.
- Hermetic browser E2E tests driven by a fixed control-plane fixture, with deterministic Golden screenshots and no live credentials.
- A separate live Codex smoke test that proves the real Gateway, Host Agent, and app-server path works when explicitly requested.
- A LAN preflight command that checks local and private-LAN reachability, firewall state, and administrator privileges.
- A physical-phone acceptance ticket that remains human-owned and cannot be replaced by browser emulation.

The production product behavior remains unchanged. The new fixture is test infrastructure, not a second production control plane. Thread content remains Host-owned in accordance with ADR-0005. The capability-scoped relay remains closed by default in accordance with ADR-0007 and ADR-0015. The LAN release remains HTTP plus Owner password authentication in accordance with ADR-0014.

## User Stories

1. As the Owner, I want the local issue tracker to survive normal repository cleanup, so that specs and tickets remain available across implementation sessions.
2. As the Owner, I want runtime Host Agent data, logs, traces, and screenshots to stay separate from tracker records, so that operational artifacts cannot be mistaken for issue history.
3. As an implementer agent, I want tracker files and runtime files to have distinct retention rules, so that I can safely update ticket status without touching live Host data.
4. As the Owner, I want one verification command to run every required build and test gate, so that I do not need to remember a sequence of package-specific commands.
5. As a reviewer agent, I want the verification gate to identify the failing layer, so that I can distinguish a protocol build failure from a Gateway, browser, Rust, or operator-script failure.
6. As the Owner, I want the verification gate to return a non-zero exit code on any failure, so that automation cannot report a false success.
7. As a maintainer, I want the pre-commit hook to run a fast useful subset of verification, so that routine commits stay practical.
8. As the Owner, I want the complete verification gate available on demand, so that release checks include Rust and operator-script validation even when the commit hook is intentionally fast.
9. As a maintainer, I want the verification gate to avoid rewriting generated or unrelated files, so that a successful check does not create review noise.
10. As the Owner, I want logout to revoke only the current Device session, so that signing out on one Device does not unexpectedly sign out every Device.
11. As the Owner, I want logout-all to revoke every active session, so that I can remove access from all Devices at once.
12. As the Owner, I want active sessions to slide on use, so that repeated legitimate use does not expire unexpectedly.
13. As the Owner, I want expired sessions to fail closed, so that stale browser state cannot regain access.
14. As the Owner, I want an incompatible Host to be visibly rejected, so that a Host missing required capabilities never appears to be a safe execution target.
15. As the Owner, I want an incompatible Host enrollment attempt to preserve an existing enrolled Host public key, so that a replay or configuration mistake cannot silently replace a trusted Host identity.
16. As the Owner, I want the Gateway test suite to cover session and Host capability boundaries without a live Codex Host, so that security regressions are found quickly and locally.
17. As the Owner, I want hermetic browser tests to render the Web Control Plane from a fixed fixture, so that visual checks do not depend on my current Host, password, or Thread history.
18. As a reviewer agent, I want Golden screenshots to compare a fixed desktop dark layout at 1440x900, so that desktop visual regressions fail deterministically.
19. As a reviewer agent, I want Golden screenshots to compare a fixed desktop light layout at 1440x900, so that system theme regressions fail deterministically.
20. As a reviewer agent, I want Golden screenshots to compare the phone single-column layout at 390x844, so that the ChatGPT-style mobile presentation remains stable.
21. As the Owner, I want the hermetic phone test to exercise navigation, settings, and Activity surfaces, so that fixed screenshots do not hide broken interactions.
22. As the Owner, I want the hermetic UI suite to fail on console errors, warnings, failed resources, or form warnings, so that browser-visible defects are not accepted.
23. As a reviewer agent, I want Golden baselines updated only through an explicit update command, so that a normal test run cannot hide a visual regression by rewriting evidence.
24. As the Owner, I want a separate live Codex smoke test, so that the real Gateway, Host Agent, and app-server path is still exercised when I explicitly request it.
25. As the Owner, I want live smoke prerequisites to be explicit, so that a missing password, Host, or Thread is reported as NOT RUN rather than PASS.
26. As the Owner, I want live smoke to send a unique prompt through the Web Control Plane, so that I can observe a real Thread and Turn rather than a mocked response.
27. As the Owner, I want live smoke to observe a streamed response and completion notification, so that the real event path is covered end to end.
28. As the Owner, I want live credentials supplied only through environment variables, so that secrets do not enter tracker files, commits, screenshots, or logs.
29. As the Owner, I want a LAN preflight command to verify the Gateway listener and health endpoint, so that I know the service is running on the intended network interface.
30. As the Owner, I want LAN preflight to verify a private-LAN health endpoint, so that binding to loopback is not confused with LAN access.
31. As the Owner, I want LAN preflight to report the required Private-profile firewall rule, so that I can distinguish a service failure from a Windows firewall failure.
32. As the Owner, I want LAN preflight to report administrator privileges, so that I know whether firewall remediation can be applied from the current terminal.
33. As the Owner, I want LAN preflight failures to include a concise remediation command, so that I can recover without rediscovering the setup procedure.
34. As the Owner, I want LAN checks to keep the Gateway on the private network, so that a convenience check does not accidentally create public exposure.
35. As the Owner, I want a physical-phone acceptance ticket, so that the final LAN experience is validated on a real Device rather than only Chromium emulation.
36. As the Owner, I want physical acceptance to cover sign-in, Thread viewing, a real Turn, the mobile layout, and the Activity surface, so that the complete remote-control journey is tested.
37. As the Owner, I want physical acceptance evidence to identify the phone platform and tested conditions, so that the release report is auditable.
38. As the Owner, I want unavailable phone platforms to remain explicitly unverified, so that the acceptance report never overstates evidence.
39. As a maintainer, I want the hardening work to preserve the existing capability allowlist and Host-owned Thread content boundary, so that release quality work does not widen the security surface.
40. As a maintainer, I want the hardening work to remain compatible with the existing Gateway, Web Control Plane, Host Agent, and official app-server architecture, so that the release does not acquire a parallel control path.

## Implementation Decisions

- The work is split into a task graph of seven tickets. Tickets 01 through 06 are agent-implementable; ticket 07 is human-owned physical-device acceptance.
- The local Markdown tracker retains specs, maps, and tickets. Runtime Host Agent state, test databases, logs, traces, and captured screenshots remain outside the retained tracker namespace.
- The verification gate is a process-level capability. It runs project-owned checks and reports a failure by layer. A fast subset runs in pre-commit; the full gate remains an explicit release operation.
- The Gateway continues to use its existing Fastify request-injection seam for HTTP and session behavior.
- Host enrollment, capability rejection, public-key protection, and Lease behavior continue to use the existing fake WebSocket seam rather than introducing a production test-only transport.
- The hermetic UI suite uses one fixture-backed control plane seam. The fixture provides fixed Owner, Host, Thread, event, and interaction data to the real browser application.
- The fixture is test infrastructure only. It does not become a second production Gateway and does not own Thread content outside the test run.
- The live smoke suite targets the real Gateway, Host Agent, and official app-server. It is intentionally separated from the hermetic verification gate.
- Live smoke requirements are explicit inputs. Missing inputs produce a NOT RUN result, not a passing result.
- Golden screenshots are retained release evidence. Normal test execution compares them; an explicit update operation is the only path that changes them.
- The hermetic UI suite uses fixed desktop and phone viewport expectations. Physical-device acceptance uses the actual Device viewport and browser conditions instead of pretending emulation is equivalent.
- LAN preflight is a command-level operator interface. It checks listener state, local health, private-LAN health, firewall state, and administrator state without widening the Gateway's exposure.
- The tracker durability check is deterministic. It distinguishes retained tracker files from ignored runtime files.
- The existing capability allowlist remains unchanged. Account login, configuration writes, plugin installation, arbitrary filesystem operations, and other excluded app-server surfaces remain unavailable.
- Thread content remains Host-owned. The hardening work does not add a Gateway conversation mirror.
- The existing LAN HTTP plus Owner password model remains the release boundary. TLS, remote tunneling, MFA, Passkeys, and external network exposure remain outside this spec.
- Physical-device acceptance is recorded as human evidence and cannot be closed by an implementer agent.

## Testing Decisions

- Tests describe external behavior and operator-visible outcomes, not internal helper calls.
- Gateway session tests cover setup, login, current-session logout, logout-all, sliding expiry, expired-session rejection, and unauthorized access.
- Gateway Host tests cover enrollment, required capability rejection, incompatible-state visibility, public-key replay protection, single Thread Driver Lease, approval relay, and allowlisted RPC forwarding.
- Hermetic Web Control Plane tests run in a real Chromium browser against a fixed fixture rather than mocked component trees alone.
- Hermetic visual tests compare dark desktop, light desktop, and phone Golden screenshots at the approved viewport sizes.
- Hermetic interaction tests cover navigation, settings, Activity, streaming display, approval presentation, and completion notification without requiring a live Codex Host.
- Browser error checks fail on console errors, warnings, failed requests, and password-form warnings.
- The live smoke command is explicitly opt-in, requires a preloaded Thread and an online Host, accepts the Owner password only through the environment, and reports NOT RUN with a distinct non-zero status when any prerequisite is unavailable.
- The live smoke command first proves the preloaded Thread is readable and driveable through the real Gateway and Host, then creates a new Thread through the Web Control Plane with a uniquely marked prompt.
- The prompt-created Thread must reach the official app-server path, expose an observable streamed delta before Turn completion, and raise the live completion notification.
- The verification gate is tested through its process exit behavior. A failing layer must make the gate fail, and a successful run must leave the worktree free of unrelated changes.
- LAN preflight is tested at the command boundary for success, missing health, missing firewall configuration, insufficient privileges, and failure exit codes.
- Prior art for HTTP tests is the existing Fastify injection suite; prior art for browser tests is the existing Playwright Golden and real-Turn suites; prior art for Host behavior is the existing fake WebSocket relay suite.
- Physical-phone acceptance is manual by design. It is not simulated by a smaller viewport or treated as covered by Chromium device emulation.

## Out of Scope

- New product features such as attachment upload, attachment retention, or Host temporary-file cleanup.
- Tauri Tray, Windows installer, background notifications, PWA, and Web Push.
- Remote access, tunnel setup, TLS termination, MFA, Passkeys, Device approval, or public exposure.
- Account login and switching, configuration writes, provider changes, plugin installation, arbitrary filesystem access, shell execution, or sandbox bypass.
- Per-method app-server version negotiation beyond the required Host capability gate.
- A remote issue tracker, pull-request integration, or hosted CI service.
- Treating Chromium phone emulation as physical-phone acceptance.
- Rewriting the existing production architecture or creating a second control plane.
- Automatically updating Golden screenshots during ordinary tests.

## Further Notes

- The current feature baseline is captured by the first repository commit; the pre-commit setup is captured by the following commit.
- The release-hardening task graph is intentionally front-loaded by tracker durability because the local issue files must remain distinct from runtime scratch before implementation status becomes reliable.
- Ticket 07 must remain `ready-for-human` until the Owner provides physical-device evidence.
- The final acceptance report must continue to separate automated checks, live smoke results, LAN checks, and physical-device checks.
