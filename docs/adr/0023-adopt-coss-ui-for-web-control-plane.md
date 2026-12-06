---
status: accepted
---

# Adopt coss ui for the Web Control Plane UI

The Web Control Plane (`apps/web`) was built with custom CSS (`styles.css`) and raw HTML controls. We will migrate its interface primitives and styling to `coss.com/ui` (Tailwind CSS v4 + Base UI + `@coss/colors-neutral`), vendoring only the used primitives (including `@coss/composer`) under `src/components/ui/` while keeping our domain-specific `Thread` timeline, `ThreadActivityGroup`, and `ApprovalCard` composition rather than adopting `@coss/chat` (and `motion`). Theme polarity continues to follow system `prefers-color-scheme`, `exactOptionalPropertyTypes: true` remains enforced across `apps/web` with minimal type-compatibility fixes in vendored `toast.tsx`, `composer.tsx`, and `composer-editor.ts`, `ApprovalCard` presents `requestUserInput` choices as `RadioGroup` cards, and `e2e/control-plane.spec.ts` plus its golden baselines are updated to match the Chinese Web Control Plane UI. This gives a consistent, accessible design system with full source ownership at the cost of maintaining vendored Base UI wrappers and resetting visual baselines.
