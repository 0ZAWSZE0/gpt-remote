# 01: Operations Session Tracer

**What to build:** The Owner can launch the Flutter Operations App, discover the running Rust Service Supervisor through its current-user session descriptor, complete an authenticated loopback handshake, and see compatible version and connection status. This establishes the end-to-end operations contract and toolchain before service management is added.

**Blocked by:** None (can start immediately)

**Type:** implementation

**Status:** ready-for-agent

- [ ] New Rust Supervisor, Flutter Operations App, and versioned operations-protocol artifacts are represented in the repository toolchain.
- [ ] The Supervisor enforces a single instance, selects a random loopback port, generates a session bearer token, and writes the session descriptor with current-user-only access.
- [ ] The Operations App reads the descriptor, requires a valid token, rejects a protocol-major mismatch, and renders connected/disconnected states with retry and remediation.
- [ ] The root verification command checks the Supervisor, protocol contract, Flutter formatter/analyzer/tests, and Windows app build through a pinned Flutter `3.50.0` wrapper.
- [ ] Unauthorized, LAN, and stale-session access tests fail closed.
