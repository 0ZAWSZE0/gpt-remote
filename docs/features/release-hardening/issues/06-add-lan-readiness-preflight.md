# 06: Add LAN readiness preflight

**What to build:** The Owner can run a LAN preflight command that proves the Gateway is reachable through the intended private-LAN address, or reports the exact missing network or firewall condition with a remediation path.

**Blocked by:** 01 (Make the local tracker durable)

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

`scripts/lan-readiness.psm1` contains the read-only Windows fact collector and shared rule validation. `-FactsPath` injects a complete deterministic snapshot for command-boundary tests; unsafe or incomplete filter metadata fails closed. The tests cover READY/exit 0, missing local and LAN health, missing/wrong/duplicate managed rules, unsafe edge traversal and block-rule overrides, Public/Any active-store conflicts, GPO source reporting, port ranges, non-admin, invalid targets, non-Private adapters, listener scope, and configure keep/repair decisions under Windows PowerShell 5.1 and PowerShell 7.

The root package alias was intentionally not added because ticket 02 owns `package.json`. Suggested integration alias:

```json
"lan:preflight": "powershell -NoProfile -ExecutionPolicy Bypass -File scripts/Test-LanReadiness.ps1"
```

Verification:

- `node --test scripts/lan-readiness.test.mjs`: 22 tests passed under Windows PowerShell 5.1 and PowerShell 7.
- Parser checks passed for the preflight, shared module, and firewall script under both PowerShell engines.
- `pnpm verify`: the full merged gate passed after ticket 02 integration; its PowerShell layer checked all 6 `.ps1`/`.psm1` operator files, including `scripts/lan-readiness.psm1`.
- A read-only live invocation against `192.168.110.101` returned exit 1 and correctly reported non-admin, no TCP 8787 listener, no local/LAN health, and no firewall rule; no host configuration was changed.

Residual risk: a green live result still requires an elevated shell, a running Gateway, the intended physical adapter, and an operator to confirm phone reachability. This ticket proves the preflight contract, not a currently ready host.
