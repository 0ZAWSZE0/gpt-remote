# Start with LAN-only access and defer remote tunneling

The first release runs the Gateway on the Owner's internal network. Remote access through a tunnel will be developed after the LAN deployment and its security properties are validated. We rejected making a VPS or public ingress part of the first acceptance path because it adds exposure, TLS, and operational failure modes before the control plane itself is proven. The implementation must not bake in LAN assumptions: Host Agents already connect outbound, and deployment-specific addressing remains configuration.
