# 06: Add LAN readiness preflight

**What to build:** The Owner can run a LAN preflight command that proves the Gateway is reachable through the intended private-LAN address, or reports the exact missing network or firewall condition with a remediation path.

**Blocked by:** 01 (Make the local tracker durable)

**Type:** implementation

**Status:** resolved

- [x] The check verifies the Gateway listener and local health endpoint.
- [x] The check verifies the private-LAN health endpoint from the Gateway host.
- [x] The check reports whether the required Private-profile firewall rule exists.
- [x] The check reports whether the current shell has administrator privileges.
- [x] Failure returns a non-zero exit code with a concise remediation command.
- [x] The check does not expose the Gateway directly to the public internet.

## Answer

`scripts/Test-LanReadiness.ps1` now performs a read-only LAN readiness preflight for an explicit RFC1918 IPv4 target. It rejects public, loopback, CGNAT, and other non-RFC1918 addresses before collecting facts or making health requests. The target must be `Preferred` on an `Up` adapter whose network category is `Private`.

The preflight reports the administrator state, listener binding, local and private-LAN `/api/health` responses, and the exact managed firewall rule. Success requires one enabled inbound Allow rule for TCP on the requested port, the numeric `Private` profile mask only, and `Any` local/remote address, remote port, program, service, interface type, and interface alias scope. The rule must also use `EdgeTraversalPolicy=Block` and `OverrideBlockRules=False`, with `LocalOnlyMapping=False` and `LooseSourceMapping=False`. `scripts/configure-firewall.ps1` uses the same rule validator and repair decision, requires elevation for mutation, creates the safe properties explicitly, and repairs missing, invalid, or duplicate managed rules instead of accepting a display-name match. `-PlanOnly` exposes the same keep/repair decision without changing firewall state.

The preflight also inspects the effective firewall `ActiveStore`, not just the persistent default store. Any enabled inbound Allow rule that could apply TCP on the requested port to a target-matching local address fails readiness when it includes `Public` or `Any` in its profile mask, enables edge traversal, overrides block rules, or enables loose source mapping. This audit includes differently named rules, GPO-backed rules, `Any` protocols or local ports, port ranges, and missing filter metadata; inspection failures also fail closed. The output identifies the rule name and policy source so the Owner can review or remove the conflicting rule/GPO.

`scripts/lan-network.psm1` owns RFC1918/address/adapter, listener, administrator, and health facts. `scripts/lan-firewall.psm1` owns managed-rule validation, effective ActiveStore conflict detection, firewall snapshots, and repair planning. `scripts/lan-readiness.psm1` is a thin orchestrator that composes those facts without changing command behavior, fail-closed policy, or `-FactsPath` injection. The tests cover READY/exit 0, missing local and LAN health, missing/wrong/duplicate managed rules, unsafe edge traversal and block-rule overrides, Public/Any active-store conflicts, GPO source reporting, port ranges, non-admin, invalid targets, non-Private adapters, listener scope, configure keep/repair decisions, and an explicit actionable `Next:` line for every failure class under Windows PowerShell 5.1 and PowerShell 7.

The root alias is `pnpm lan:preflight`. `pnpm test:lan` runs the same command-boundary suite under both `powershell.exe` and `pwsh.exe`, and `pnpm verify` includes that runner in the authoritative full gate while `pnpm verify:precommit` omits it.

Verification:

- `pnpm test:lan`: 23 tests passed under Windows PowerShell 5.1 and 23 passed under PowerShell 7.
- Parser checks passed for every root `.ps1` and `.psm1` operator file.
- `pnpm verify`: the full merged gate passed with the LAN layer included.
- A read-only live invocation against `192.168.110.101` returned exit 1 and correctly reported non-admin, no TCP 8787 listener, no local/LAN health, no managed firewall rule, and denied ActiveStore inspection; no host configuration was changed.

Residual risk: a green live result still requires an elevated shell, a running Gateway, the intended physical adapter, and an operator to confirm phone reachability. This ticket proves the preflight contract, not a currently ready host.
