# Issue tracker: Local Markdown

Specs, maps, and issues for this repo are durable Markdown files under `docs/features/`. Ignored `.scratch/` directories are reserved for Host Agent test state, logs, traces, screenshots, and other runtime artifacts.

## Layout

- One feature per directory: `docs/features/<feature-slug>/`
- The spec is `docs/features/<feature-slug>/spec.md`
- An optional wayfinding map is `docs/features/<feature-slug>/map.md`
- Implementation issues are one file per ticket at `docs/features/<feature-slug>/issues/<NN>-<slug>.md`, numbered from `01`, never a single combined tickets file
- Triage state is recorded as a `Status:` line near the top of each issue file (see `triage-labels.md` for the role strings)
- Comments and conversation history append to the bottom of the file under a `## Comments` heading
- Tracker files must be committed with the work. Do not place retained tracker records under `.scratch/`

## Normal implementation ticket schema

Implementation tickets are execution records, not wayfinding questions. Every implementation ticket must contain exactly one `**Type:** implementation` line and exactly one `**Status:**` line near the top.

Implementation statuses are:

- The five canonical triage labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`
- `resolved` for work that is complete and has its evidence recorded under `## Answer`

`ready-for-human` is an open status for acceptance or implementation that still requires the Owner; it never means closed. Use `resolved` only after every agent-completable checkbox is checked and the remaining evidence is recorded. `wontfix` closes without acceptance evidence and must explain why. `claimed` is reserved for wayfinding and is invalid on an implementation ticket.

## Wayfinding ticket schema

Wayfinding tickets remain separate from normal implementation tickets. Their `**Type:**` is one of `research`, `prototype`, `grilling`, or `task`, and their `**Status:**` is `claimed` or `resolved`. A wayfinding ticket resolves by appending `## Answer` and adding its decision pointer to the map.

`pnpm test:tracker` rejects missing, duplicated, unknown, or cross-schema Type/Status combinations. `pnpm check:tracker` applies the same schema to the durable tracker.

## Runtime artifacts

`.scratch/` is ignored and is not a tracker location. Use it for disposable or sensitive runtime outputs such as Host Agent test state, databases, logs, traces, screenshots, and browser captures. These files must never be required to recover engineering history.

Run `pnpm check:tracker` to verify that all files under `docs/features/` are tracked and that representative `.scratch/` runtime paths remain ignored. Run `pnpm test:tracker` to test the checker itself.

## When a skill says "publish to the issue tracker"

Create the feature directory and Markdown file under `docs/features/<feature-slug>/`, then track and commit both.

## When a skill says "fetch the relevant ticket"

Read the file at the referenced durable path. The user will normally pass the path or the issue number directly.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a file with one **child** file per ticket.

- **Map**: `docs/features/<effort>/map.md` (the Notes / Decisions-so-far / Fog body).
- **Child ticket**: `docs/features/<effort>/issues/NN-<slug>.md`, numbered from `01`, with the question in the body. It follows the wayfinding ticket schema above; normal implementation work uses `Type: implementation` instead.
- **Blocking**: a `Blocked by: NN, NN` line near the top. A ticket is unblocked when every file it lists is `resolved`.
- **Frontier**: scan `docs/features/<effort>/issues/` for files that are open, unblocked, and unclaimed; first by number wins.
- **Claim**: set `Status: claimed` and save before any work.
- **Resolve**: append the answer under an `## Answer` heading, set `Status: resolved`, then append a context pointer (gist + link) to the map's Decisions-so-far in `map.md`.
