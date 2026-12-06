# 18: Add WebUI password configuration to the Operations App Services page

**What to build:** Move WebUI Owner-password setup, current-password echo, and change onto the Operations App Services page. The Supervisor performs a bounded loopback password-admin operation against the Gateway database, never stores the password in Operations state, and revokes all WebUI sessions after a successful change.

**Blocked by:** none

**Type:** implementation

**Status:** resolved

- [x] Add a Supervisor-only `GET/PUT /v1/gateway/password` contract that returns only `configured` state.
- [x] Add a Gateway password-admin child process that accepts one new password over stdin and revokes all sessions on success.
- [x] Add the “网页登录密码” card to the Services page with one password field, local validation, an eye control, and no confirmation field.
- [x] Replace the WebUI setup form with guidance to use GPT Remote Operations.
- [x] Keep passwords and hashes out of Operations configuration, Audit Entries, errors, and logs.
- [x] Add protocol, Gateway, Supervisor, Flutter widget/controller, web, and golden coverage.
- [x] Build and run the updated Windows Operations App for Owner verification.

## Comments

- 2026-11-28: Implemented the Supervisor-only password boundary and moved the normal setup/change workflow to the Services page. WebUI setup remains available only as a compatibility API, not a rendered password form.

## Answer

Implemented the normal WebUI password workflow in the local Operations App and removed password setup/change forms from the rendered WebUI.

- `GET/PUT /v1/gateway/password` are Supervisor-only loopback endpoints. Responses contain only `configured`; plaintext passwords and hashes are never returned.
- The Supervisor invokes `gateway/dist/cli/password-admin.js` with one new password over stdin. Initial setup and later changes write the same password to an AES-256-GCM-encrypted local record using a user-local key; the authenticated local status operation returns it for prefill and eye-button reveal. The legacy `currentPassword` request member is accepted but ignored for local-client compatibility.
- Successful changes revoke every WebUI session, clear the bootstrap token, and leave the Operations App's Supervisor session untouched.
- The Services page now includes the compact `网页登录密码` card. One password field serves initial setup and later changes; there is no current-password or confirmation field, and the action is labeled `保存`. The reversible current password is prefilled on later visits. Legacy hash-only rows cannot be recovered, so they receive a generated 24-character replacement that takes effect after one save; later visits echo the saved value.
- `/setup` now explains that the password must be configured in GPT Remote Operations. The compatibility `/api/setup` API remains available for recovery.
- Operations configuration, Supervisor SQLite, Audit Entries, events, and errors contain no password values. The password is encrypted at rest only in the Gateway-owned local record and is returned solely through the bearer-authenticated Supervisor loopback endpoint.

### Verification evidence

- `pnpm --filter @gpt-remote/gateway test`: 6 files, 30 tests passed, including AES-GCM round-trip and wrong-key failure coverage.
- `pnpm operations:protocol:test`: 18 contract tests passed; generated Rust/Dart artifacts checked.
- `pnpm operations:analyze`: no issues found.
- `pnpm operations:format`: 42 files checked, 0 changed.
- `flutter test --no-pub`: 120 tests passed, including current-password echo, legacy replacement, single-field setup/change, eye control, controller, client, and light/dark golden coverage.
- `pnpm --filter @gpt-remote/web test`: 8 tests passed.
- `pnpm --dir apps/web test:e2e`: 7 Chromium tests passed.
- `cargo test --manifest-path apps/service-supervisor/Cargo.toml`: full suite passed; two interactive Windows notification smokes remained ignored as designed.
- `cargo clippy --manifest-path apps/service-supervisor/Cargo.toml --all-targets -- -D warnings`: passed.
- `flutter build windows --release --no-pub` and the release Supervisor build passed.
- The legacy hash-only row migrated with no recoverable value. A generated 44-character replacement was written through the authenticated local endpoint; subsequent loopback GET returned `configured=true` with the password echoed, and Gateway, Host Agent, and Codex app-server were observed `running` / `healthy`.
- Launched `D:\code\gpt-remote\apps\operations-app\build\windows\x64\runner\Release\gpt_remote_operations.exe` for Owner verification.

The same-version installer correctly refused to overwrite active `0.1.0`; no installed files or Gateway data were changed. The updated release is running directly for Owner verification.
