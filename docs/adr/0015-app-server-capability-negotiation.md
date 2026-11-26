# Negotiate app-server capabilities and fail closed

The current Protocol baseline is Codex CLI 0.172.0, but initialization negotiates the methods, notifications, and fields the Gateway requires rather than trusting a version string. A Host with missing required capabilities is shown as incompatible and cannot execute Turns. Unknown methods are never attempted as best effort. We rejected strict exact-version pinning because harmless updates would break the integration, and rejected permissive fallback because it could silently lose approvals or streamed output.
