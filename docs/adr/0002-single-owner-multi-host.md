# Keep the deployment single-Owner and multi-Host

The service is designed for one Owner who may pair multiple Codex Hosts and Devices. We rejected multi-tenant hosting and a hard single-Host limit because they would either add unnecessary isolation complexity or make host switching a later breaking change. Every Host and Device belongs to the same Owner; team sharing and per-tenant authorization are out of scope.
