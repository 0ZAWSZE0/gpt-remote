# Route Hosts through a central Gateway and outbound Host Agents

A single Gateway will serve the Owner's Devices while every Codex Host runs a Host Agent that initiates an outbound authenticated WebSocket connection to that Gateway. We rejected per-Host public websites and direct browser-to-app-server connections because they weaken unified identity, multi-Host switching, and network safety. The Gateway is a control-plane dependency and availability boundary; Codex execution and Thread content remain on the Hosts.
