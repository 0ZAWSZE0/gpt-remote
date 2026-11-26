# Authenticate Host Agents with enrolled keys

Each Host Agent creates an Ed25519 keypair and displays a short-lived one-time enrollment QR code. After the authenticated Owner confirms the Host name and fingerprint, the Gateway stores the Host public key and device binding. Every later Agent connection authenticates through a signed challenge. Static reusable bearer tokens were rejected because a leak would grant durable Host access; client certificates were rejected because they add a second PKI and difficult Windows provisioning.
