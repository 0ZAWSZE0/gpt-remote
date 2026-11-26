# 02: Add the unified verification gate

**What to build:** The Owner can run one repeatable verification command from a clean checkout and prove that the Gateway, Web Control Plane, shared protocol, Host Agent, and operator scripts satisfy their build, type, lint, and test gates.

**Blocked by:** 01 (Make the local tracker durable)

**Type:** implementation

**Status:** resolved

- [x] One command runs all TypeScript build, typecheck, lint, and test checks.
- [x] The same gate runs Rust formatting, Clippy, and tests for the Host Agent.
- [x] Operator PowerShell scripts are syntax-checked.
- [x] The full gate includes the real Chromium E2E suite and the both-engine LAN command-boundary suite.
- [x] Any failed gate returns a non-zero exit code and identifies the failing layer, including omitted required release layers.
- [x] The pre-commit hook uses a fast subset that excludes Chromium E2E and LAN command-boundary execution.
- [x] The verification gate does not rewrite generated files or produce unrelated diffs.

## Answer

`pnpm verify` is now the authoritative non-mutating full gate. It runs named TypeScript, Rust, PowerShell, Browser E2E, LAN, Tracker, and Worktree layers; continues through later layers after a failure; reports every failed layer; and exits non-zero if any check fails. A final `git status` comparison fails the `Worktree` layer if a child command creates or changes an unignored file. The gate does not run `lint-staged`, Prettier writes, or any other source formatter.

The TypeScript layer builds, typechecks, lints, and tests the protocol, Gateway, and Web Control Plane packages. The Rust layer runs `cargo fmt --check`, Clippy with warnings denied, and Host Agent tests. The PowerShell layer parses every `scripts/*.ps1` and `scripts/*.psm1` file with Windows PowerShell 5.1. The Browser E2E layer runs the built Web Control Plane in real Chromium against the hermetic fixture. The LAN layer runs the command-boundary suite under both Windows PowerShell 5.1 and PowerShell 7. The Tracker layer runs the tracker checker tests, the durability/schema check, and the verification-gate process tests.

`pnpm verify:precommit` is the fast subset used by `.husky/pre-commit`: protocol build, all package typechecks and unit tests, Rust formatting, PowerShell syntax, and tracker durability. It intentionally does not run Chromium E2E or LAN command-boundary tests.

Process-boundary tests cover successful full verification, aggregate failure layering with later layers still executing, failure on unexpected worktree mutation, the reduced pre-commit command set, omission of either required release layer, failure of either new layer, and inclusion of every PowerShell module file in the syntax checker. The gate contains no recursive `pnpm verify` invocation and no skip path for the new suites.

Verification:

- `pnpm test:verify`: 7 tests passed.
- `pnpm test:tracker`: 8 tests passed.
- `pnpm verify:precommit`: passed.
- `pnpm verify`: passed with Browser E2E and both-engine LAN layers included.
