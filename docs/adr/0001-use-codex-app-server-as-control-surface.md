# Use the Codex app-server as the execution authority

The Web Control Plane connects to a Codex Host's app-server and treats its projects, Threads, turns, approvals, and tool events as authoritative. We rejected remote desktop streaming, an independent chat client, and direct model-API orchestration because each would either fail to preserve the Host's local environment or duplicate Codex behavior. The first implementation targets a self-hosted, single-Owner deployment and does not replace OpenAI account authentication or the official cloud relay.
