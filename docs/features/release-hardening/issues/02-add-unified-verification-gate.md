# 02: Add the unified verification gate

**What to build:** The Owner can run one repeatable verification command from a clean checkout and prove that the Gateway, Web Control Plane, shared protocol, Host Agent, and operator scripts satisfy their build, type, lint, and test gates.

**Blocked by:** 01 (Make the local tracker durable)

**Status:** ready-for-agent

- [ ] One command runs all TypeScript build, typecheck, lint, and test checks.
- [ ] The same gate runs Rust formatting, Clippy, and tests for the Host Agent.
- [ ] Operator PowerShell scripts are syntax-checked.
- [ ] Any failed gate returns a non-zero exit code and identifies the failing layer.
- [ ] The pre-commit hook uses a fast subset while the complete gate remains available on demand.
- [ ] The verification gate does not rewrite generated files or produce unrelated diffs.
