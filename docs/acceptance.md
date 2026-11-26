# Acceptance Gates

## Interface

- Automated Playwright coverage runs at a 1440x900 desktop viewport and a 390x844 phone viewport.
- Golden screenshots are committed and compared. A mismatch fails the gate; baselines are never updated automatically to hide a regression.
- At least one physical phone accesses the service on the same LAN. If an iPhone and an Android phone are available, both are tested; otherwise the unavailable platform is covered by Chromium device emulation and the gap is reported explicitly.

## Release rule

- API-only tests, mocked screenshots, or build success do not count as completion of the Web Control Plane.
- The final acceptance report must separate automated checks, physical-device checks, and unverified items.
