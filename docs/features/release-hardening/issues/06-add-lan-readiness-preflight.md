# 06: Add LAN readiness preflight

**What to build:** The Owner can run a LAN preflight command that proves the Gateway is reachable through the intended private-LAN address, or reports the exact missing network or firewall condition with a remediation path.

**Blocked by:** 01 (Make the local tracker durable)

**Status:** ready-for-agent

- [ ] The check verifies the Gateway listener and local health endpoint.
- [ ] The check verifies the private-LAN health endpoint from the Gateway host.
- [ ] The check reports whether the required Private-profile firewall rule exists.
- [ ] The check reports whether the current shell has administrator privileges.
- [ ] Failure returns a non-zero exit code with a concise remediation command.
- [ ] The check does not expose the Gateway directly to the public internet.
