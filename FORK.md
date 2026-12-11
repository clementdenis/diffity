# This fork

A long-lived fork of [nilbuild/diffity](https://github.com/nilbuild/diffity) that adds classified review,
Claude-driven views and revision-aware review. The design and milestones are in [FORK_PLAN.md](FORK_PLAN.md).
This file says how to build the fork, how to keep it mergeable with upstream, and which upstream files it edits.

## Build and run

The fork ships as upstream's **Diffity Dev** channel. That channel already has its own identity, so the fork runs
next to an upstream Diffity install without sharing anything:

- bundle id `com.diffity.app.dev` and its own data directory;
- deep-link scheme `diffity-dev://`;
- CLI and MCP server installed as `diffity-dev`;
- task worktrees in `~/.diffity-dev`;
- no self-update. The updater is off for this channel, so a fork build never replaces itself with upstream's release.

```bash
DIFFITY_CHANNEL=dev pnpm tauri dev --config src-tauri/tauri.dev.conf.json
```

```bash
DIFFITY_CHANNEL=dev pnpm tauri build --config src-tauri/tauri.dev.conf.json
```

Do **not** use `make patch`, `make release` or `.github/workflows/release.yml`. They tag and publish upstream's
release channel.

CI (`.github/workflows/ci.yml`) runs on pushes and PRs to `main`, so fork work gets CI from a PR from `fork` into the
fork's own `main`, which is never merged. GitHub disables Actions on new forks, so turn them on once under the fork's
Actions tab.

## Branches and syncing with upstream

Version control is [jj](https://jj-vcs.github.io/jj/), colocated with git (`jj git init --colocate`), so plain git
and Diffity itself still see a normal repo. `origin` is this fork and `upstream` is `nilbuild/diffity`.

- `main` is an exact copy of upstream's `main`. Never commit to it.
- `fork` holds all fork work. Reviewing `fork` against `main` shows exactly what the fork changes.

Merge upstream into `fork`, never rebase onto it: rebasing a published fork rewrites its history at every sync and
replays conflicts one commit at a time.

About weekly, and at each upstream tag:

```bash
jj git fetch --all-remotes && jj bookmark set main -r main@upstream && jj new fork main -m "Merge upstream/main"
```

Fix any conflicts (`jj resolve`), then move `fork` to the merge and push both:

```bash
jj bookmark set fork -r @ && jj git push --bookmark fork --bookmark main
```

jj keeps conflicts in commits and remembers resolutions, so git's `rerere` isn't needed.

Then run the checks below before pushing. A conflict in a file that is **not** in the seam ledger means fork code has
leaked into upstream code: move it behind a seam rather than resolving it in place.

## Where fork code lives

- Rust: `src-tauri/src/classify/` (file classes), `src-tauri/src/annotations/` (markers and the view agents ask
  for), `src-tauri/src/fork/` (schema counter, MCP dispatch), and later `revisions/`. Tauri commands in
  `src-tauri/src/commands/{classify,annotations}.rs`. Sidecar tool schemas in `src-tauri/src/bin/diffity-mcp/fork_tools.rs`.
- Front end: `src/features/classify/`, `src/features/annotations/`, and later `src/features/revisions/`.
- Tests: `src-tauri/tests/classify.rs`, `tests/file-classes.test.ts`, `tests/annotations.test.ts`, the fork part of
  `src-tauri/tests/bridge_round_trip.rs`, plus unit tests next to the code.

### Database

Upstream versions its schema with SQLite's `user_version`. The fork must not touch it: if the fork took version 15 and
upstream later shipped its own 15, upstream's migration would be skipped on the fork's databases.

- Fork tables are named `fork_*`.
- Their migrations go in `MIGRATIONS` in `src-tauri/src/fork/store.rs`. Append only, never edit a shipped one.
- The fork's version lives in the `fork_schema` table. `fork::store::migrate` runs right after upstream's migrations,
  from `Store::init`.

## Seam ledger

Every upstream file the fork edits, and why. Keep each edit to a few lines that call into fork modules.

| File | Edit |
|---|---|
| `src-tauri/src/lib.rs` | `pub mod annotations;`, `pub mod classify;`, `pub mod fork;`, and the fork commands at the end of `generate_handler!`. |
| `src-tauri/src/commands/mod.rs` | `pub mod annotations;`, `pub mod classify;` |
| `src-tauri/src/core/store.rs` | `Store::init` calls `fork::store::migrate`. The `migrates_in_memory` test skips `fork_*` tables. |
| `src-tauri/src/agents/tools.rs` | `is_generated` and the manifest's `[class]` tag ask the classifier. Unknown tools fall through to `fork::mcp::call`, which also gets the backend. `is_mutating` also counts `fork::mcp::changes_view`, so the view tools refresh the view. The manifest test expects `[lockfile]`. |
| `src-tauri/src/agents/policy.rs` | `get_file_classes` and the view tools (`open_view`, `focus`, `annotate`, `clear_annotations`, `list_annotations`) are read tools, so Ask mode may use them. The Ask-mode test lists them. |
| `src-tauri/src/agents/backend.rs` | `ReviewBackend::fork_store`, with a default body returning `None`. |
| `src-tauri/src/agents/core_backend.rs` | `fork_store` returns the store. |
| `src-tauri/src/bin/diffity-mcp/main.rs` | `mod fork_tools;`. `render` is `pub(crate)` and in-app answers go through `fork_tools::render`. A terminal `open_view` or `focus` opens the app on the view the answer names. |
| `src-tauri/src/bin/diffity-mcp/tools.rs` | `tool()` is `pub(crate)`. `all()` appends `fork_tools::all()`. The contract test lists the fork tools. |
| `src-tauri/tests/bridge_round_trip.rs` | Expects the fork tools in both tool lists, calls `get_file_classes` through the bridge, and drives the view tools from an Ask run. |
| `src/components/diff/diff-page.tsx` | File order and filtering come from `useArrangedFiles`, narrowed by `useScopedFiles`. Default collapse adds skim files (`useCollapsedByDefault`). `DiffView` sits inside `ClaudeViewLayer`. |
| `src/components/tree/file-tree.tsx` | The tree is grouped by review group in review order (`useGroupedTree`). The class badge on list rows. |
| `src/components/tree/file-tree-item.tsx` | The class badge on tree rows. No path menu on group folders. |
| `src/components/layout/sidebar.tsx` | `ClassMenuItems` in the sidebar's "…" menu. |
| `src/features/claude/tool-label.ts` | Activity labels for the fork tools. |
| `src/lib/mock-api.ts` | Browser-dev stand-ins for the fork commands, and `__diffityMock.agentView(…)` to set markers, scope and focus by hand. |

## File classes

Every changed file gets one class: source, test, migration, ci, build, config, manifest, docs, lockfile, generated,
vendored or binary. A file can also be flagged mechanical: whitespace only, reformat, pure rename, or mode change.
The first matching step decides, and the badge tooltip names it:

1. the override files `.git/info/diffityclasses` (local, checked first), then `.diffity/classes` (committed);
2. `.gitattributes`: `linguist-generated`, `linguist-vendored`, `linguist-documentation`, read from the viewed commit;
3. path rules (`src-tauri/src/classify/rules.rs`);
4. content: generated markers, source maps, minified lines, binary data;
5. otherwise source.

Override files use gitignore patterns under a `[class]` header. Within a file, the last matching section wins:

```
[generated]
src/gen/**
[source]
src/gen/handwritten.ts
```

`.diffityignore` still hides files from the diff as before. Classes only label, order and collapse what is shown.

## Claude-driven view

Agents (in-app runs and terminal agents alike) get five tools. None of them changes code or the review, so Ask runs
have them too:

- `open_view`: show only some files, line ranges (the hunks they overlap) and/or classes, with an optional `focus`.
  A banner names the scope until the reviewer clicks "Show all files". No arguments shows the whole diff again.
- `focus`: scroll to a line or block and outline it. The view jumps once per request, and only within 30 seconds of it.
- `annotate`, `clear_annotations`, `list_annotations`: markers in named sets, shown inline under their last line and
  stepped through with `n` and `p` (or the bar's arrows). Markers never leave the app.

Scope, focus and markers are stored per review session (`fork_view_state`, `fork_annotations`). Each tool call ends
with upstream's `threads-changed` event for the session, and the view reloads them. A terminal agent's `open_view` or
`focus` also opens Diffity on that repository and view through the usual `open` link, so links needed no new
parameters.

## Licensing

The fork stays MIT, like upstream. No GPL code is allowed in the tree. In particular, nothing is copied from or derived
from the GPL crates of romnn/code-review (`review-cli`, `review-tui`, `review-ui`, `review-gui`).

Third-party material keeps its notices:

- `src-tauri/src/classify/roles.json` is git-pkgs/roles' rule corpus, copied verbatim.
- `src-tauri/src/classify/rules.rs` and `pairing.rs` port rules and logic from git-pkgs/manifests and git-pkgs/review.
- `src-tauri/src/classify/NOTICE` carries their notices: MIT, Copyright (c) 2025-2026 Andrew Nesbitt; Linguist,
  MIT, Copyright (c) 2017 GitHub, Inc.; github/gitignore, CC0. It also records the commit each port was taken from.

Any later port adds its own `NOTICE` next to the code.

## Checks before pushing

```bash
pnpm typecheck && pnpm test
```

```bash
cd src-tauri && cargo test --all-features && cargo clippy --all-features --all-targets -- -D warnings
```

```bash
cd src-tauri && cargo clippy --no-default-features --features mcp,cli --bin diffity-mcp --bin diffity-cli -- -D warnings
```
