# Co-locate the first Gateway with the primary Host

For the first LAN deployment, the Gateway runs on the same Windows machine as the primary Codex Host while remaining a separate process from the Host Agent and app-server. We rejected introducing a dedicated always-on device before the control plane is proven. The deployment remains portable: Host Agents already connect outbound, so moving the Gateway to another LAN machine or a later remote host does not change the protocol.
