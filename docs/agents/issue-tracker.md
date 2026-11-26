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
- **Child ticket**: `docs/features/<effort>/issues/NN-<slug>.md`, numbered from `01`, with the question in the body. A `Type:` line records the ticket type (`research`/`prototype`/`grilling`/`task`); a `Status:` line records `claimed`/`resolved`.
- **Blocking**: a `Blocked by: NN, NN` line near the top. A ticket is unblocked when every file it lists is `resolved`.
- **Frontier**: scan `docs/features/<effort>/issues/` for files that are open, unblocked, and unclaimed; first by number wins.
- **Claim**: set `Status: claimed` and save before any work.
- **Resolve**: append the answer under an `## Answer` heading, set `Status: resolved`, then append a context pointer (gist + link) to the map's Decisions-so-far in `map.md`.
