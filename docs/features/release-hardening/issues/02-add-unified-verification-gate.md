# 02: Add the unified verification gate

**What to build:** The Owner can run one repeatable verification command from a clean checkout and prove that the Gateway, Web Control Plane, shared protocol, Host Agent, and operator scripts satisfy their build, type, lint, and test gates.

**Blocked by:** 01 (Make the local tracker durable)

**Status:** resolved

- [x] One command runs all TypeScript build, typecheck, lint, and test checks.
- [x] The same gate runs Rust formatting, Clippy, and tests for the Host Agent.
- [x] Operator PowerShell scripts are syntax-checked.
- [x] Any failed gate returns a non-zero exit code and identifies the failing layer.
- [x] The pre-commit hook uses a fast subset while the complete gate remains available on demand.
- [x] The verification gate does not rewrite generated files or produce unrelated diffs.

## Answer

`pnpm verify` is now the authoritative full gate. It runs named TypeScript, Rust, PowerShell, and tracker layers; continues through later layers after a failure; reports every failed layer; and exits non-zero if any check fails. A final `git status` comparison fails the `Worktree` layer if a child command creates or changes an unignored file. The gate does not run `lint-staged`, Prettier writes, or any other source formatter.

The TypeScript layer builds, typechecks, lints, and tests the protocol, Gateway, and Web Control Plane packages. The Rust layer runs `cargo fmt --check`, Clippy with warnings denied, and Host Agent tests. The PowerShell layer parses every `scripts/*.ps1` and `scripts/*.psm1` file with Windows PowerShell 5.1, the runtime used by the root operator commands. The tracker layer runs the tracker checker tests, the durability check, and the verification-gate process tests.

`pnpm verify:precommit` is the fast subset used by `.husky/pre-commit`: protocol build, all package typechecks and unit tests, Rust formatting, PowerShell syntax, and tracker durability. `lint-staged` runs before it to format staged files without being reused by the release gate.

Process-boundary tests cover successful full verification, aggregate failure layering with later layers still executing, failure on unexpected worktree mutation, the reduced pre-commit command set, and inclusion of PowerShell module files in the syntax checker.

Verification:

- `pnpm test:verify`: 5 tests passed.
- `pnpm test:tracker`: 4 tests passed.
- `pnpm verify:precommit`: passed.
- `pnpm verify`: passed across all four layers and the worktree check.
