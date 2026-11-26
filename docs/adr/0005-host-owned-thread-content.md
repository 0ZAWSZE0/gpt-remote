# Keep Thread content on the Codex Host

Thread messages, source code, terminal output, screenshots, and other execution artifacts remain on the Codex Host. The Gateway stores only Owner, Device, Host, routing, lease, event-cursor, and minimal Thread-summary metadata; execution content is fetched from the Host on demand. We rejected a central conversation mirror because it would duplicate sensitive code and create a second content authority. Reconnect recovery therefore relies on Host state plus a bounded transient event cache, not indefinite Gateway history.
