---
status: accepted
---

# Adopt Forui for the Operations App UI

The Operations App is built from Material components with a custom theme. We will migrate its interface components, theme, and icons to Forui 0.28.0 (pinned exactly) with `forui_lucide`, page by page, while keeping `MaterialApp` as the root so localization, navigation, and text selection keep working. The information architecture from ADR 0020 is unchanged; controllers, session clients, and the Supervisor contract are untouched. Golden baselines are regenerated per migrated page and reviewed by the Owner. This gives a consistent shadcn-style design system at the cost of tracking a pre-1.0 library whose APIs may break between minor versions, and of keeping a transitive Material dependency.
