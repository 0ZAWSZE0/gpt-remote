# Web UX Specification

## Layout

- Desktop at 1024px and wider uses a Codex Desktop-like three-column shell: a left Host/project/Thread navigation pane, a central Thread timeline with sticky Composer, and a collapsible right Activity panel.
- The desktop header shows the Thread title, Host connectivity, and the active model/reasoning selection.
- Phone layouts below 768px use a ChatGPT-like single column: a compact top bar, the Thread timeline, and a sticky Composer above the safe area.
- On phone, Host and Thread navigation opens as a drawer. Attachments, model/reasoning, and Activity details open in bottom sheets. There is no bottom tab bar.
- Visual theme follows the operating-system light/dark preference. Reference captures drive design tokens; no proprietary Codex bundle or asset is copied.

## Thread navigation

- New Thread starts with a Thread Draft: the Owner selects an online Host, one of its saved projects, and optional model/reasoning settings.
- The Thread is created and its first Turn starts only when the first prompt is sent. Empty Threads are not created.
- Arbitrary project paths, new-project creation, and project deletion are outside the Web Control Plane.
- The catalog is grouped by Host and project and supports server-side search. Minimal summaries are cached for stale display while a Host is offline, but an offline Thread cannot be opened.
- Cached summaries refresh when the Host reconnects.

## Composer

- When idle, Send starts a new Turn.
- While a Turn is running, Send from the Thread Driver steers the active Turn.
- The Stop control interrupts independently.
- The first release does not queue messages for automatic sending after a Turn ends.
- A draft is local to the Device and is never auto-sent after reconnect or session restoration.

## Activity and controls

- Desktop uses a right Activity panel; phone uses bottom sheets. Tabs are Changes, Terminal, Tests, and Artifacts.
- Diff views are read-only with a file tree and per-file navigation. Terminal output preserves ANSI presentation. Screenshots support zoom.
- There is no in-browser code editor.
- Model, reasoning effort, and collaboration mode are editable within Host limits.
- Sandbox and Approval Policy are read-only in the Web Control Plane and cannot be weakened from a Device.
- Image attachment controls are disabled with an explanation when the selected model cannot accept images.

## Approvals

- Approvals render as blocking timeline cards with a risk summary and the complete command or patch. The Owner may approve once or deny.
- Web approvals never offer persistent approval or sandbox bypass.

## Attachments

- Images, PDFs, text/code, and common Office files are supported up to 25MB each, four files or 50MB per Turn.
- Gateway streams them to a temporary Host directory and does not persist file content. Uploaded Host copies expire after 24 hours.

## Notifications and failure states

- While the page is open, completion and approval notifications use a toast, title badge, highlighted approval card, and an optional completion sound. There are no background or lock-screen notifications in this release.
- When a Host disconnects, its loaded Thread remains visible read-only, the Composer is disabled but retains its draft, and a connection banner appears.
- Reconnection attempts use bounded exponential backoff. Events are replayed when possible; otherwise the client reloads a Thread snapshot. Drafts are never automatically sent.
- Missing required app-server capabilities or an incompatible Agent show a blocking, actionable error instead of best-effort execution.
