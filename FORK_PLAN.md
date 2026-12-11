# Fork plan: revision-aware, classified review on Diffity

Status: draft for review, 2026-12-11. Base: `nilbuild/diffity` at `c2ba719`.
Nothing here is implemented yet.

## 0. Baseline (checked 2026-12-11 on Apple silicon, rustc 1.100.1, node 26, git 2.54)

| Check (as `.github/workflows/ci.yml` runs it) | Result |
|---|---|
| `pnpm typecheck` | pass |
| `pnpm test` (vitest) | 432 tests in 57 files, all pass |
| `cargo test --all-features` | 306 pass, 2 ignored (the `live` / `pi_live` tests need real agents) |
| `cargo clippy --all-features --all-targets -D warnings` | clean |
| `cargo clippy --no-default-features --features mcp,cli` (sidecars) | clean |

Nothing failed. The Linux job was not run (no Linux machine here); CI on the fork will cover it.

## 1. How Diffity models a review today

**The view is a ref string.** `core/diff.rs::plan` turns it into `git diff` arguments. Accepted forms:
- `work` / `.` / `staged` / `unstaged`;
- a commit sha;
- `a..b` and `a...b` ranges;
- a bare branch (`main`, meaning everything since the split plus uncommitted changes);
- `origin/main...refs/diffity/pr/N` for a pull request. The PR head is fetched into the user's repo under `refs/diffity/pr/N`, and the review happens in a "review copy" folder.

**Sessions** (`review_sessions`) are keyed by `(repo_path, ref, scope)`:
- `scope` is the checked-out branch (or `detached@sha`), but only for HEAD-relative views and uncommitted changes. It is empty for fixed refs (`store.rs::session_scope`).
- `main` and `main...HEAD` share one session (`shared_session_ref`).
- So a session follows *the branch*, not a commit. Amending HEAD keeps the same session, which is the property requirement 4 needs.

**Threads** and comments belong to a session:
- each thread remembers `view_ref` and `start_line`/`end_line`/`side`;
- `anchor_content` holds the text of the anchored lines, used to re-anchor the thread;
- GitHub ids are stored for synced threads.

**Viewed files** (`viewed_files`) are keyed by `(session_id, file_path)`, with `content_hash` and `blob_id`:
- `blob_id` is a snapshot of the new side, written into the repo's object database (`diff.rs::snapshot_blob`);
- `changes_since_blob` diffs that blob against the current new side. The UI shows this as "changed since viewed" (`components/diff/since-viewed.tsx`).
- Marks are per file and whole-file only. After a rebase, base changes leak into the result, because the comparison is new side against new side with no base awareness.

**Tasks** (`core/task.rs`, `tasks`/`task_rounds`) are agent work in a worktree, done in rounds:
- each round is one commit;
- "Since round N" is `git diff <reviewed_head>`, a plain diff of the two tips (`ref-menu.tsx`, `view-picker.tsx`);
- this is correct only because rounds only ever merge, never rewrite.
- PR tasks: `catch_up_pr` only fast-forwards and silently ignores a force-pushed tip. Review copies (`github/service.rs:~690`) report `diverged` and `reset --hard` on request.

**Agent surface.** The MCP sidecar (`bin/diffity-mcp`) is a thin stdio↔Unix-socket bridge:
- tool schemas are in `bin/diffity-mcp/tools.rs`;
- dispatch happens in the app, in `agents/tools.rs::call`, against the `ReviewBackend` trait (`agents/backend.rs`);
- `open_in_diffity` is a `diffity://open?path=&ref=` deep link (`open_link.rs`);
- `set_guide` stores one guide per session (`guides` table). Its chapters have `attention` and inline `notes` (path, line, side, text). That is the closest existing thing to annotations.

**Classification today** is one function, `agents/tools.rs::is_generated`: about 10 lockfile names plus `dist/`, `.min.js`, `.map` and `.snap`. It only tags `[generated]` in the agent manifest. `.diffityignore` (`core/diffignore.rs`, gitignore syntax, plus a local list in `.git/info/diffityignore`) hides files entirely.

**Store migrations** use one linear `PRAGMA user_version` (now 14), with `if version < N` steps in `Store::migrate`.

### Seams for each requirement

| Requirement | Hook point (upstream file, size of edit) |
|---|---|
| All | `lib.rs` `generate_handler![…]`: one contiguous fork block at the end. `Store::init`: one line, `fork_store::migrate(&conn)?`, after upstream's migrate. `src/lib/api.ts` + `mock-api.ts`: append-only. |
| 5 Classify | New command `get_file_classes(repo, ref, fingerprint)`, so `DiffResult` is untouched. Front end: `components/tree/file-tree-item.tsx` (badge), `components/layout/sidebar.tsx` (filter/order menu), the file order in `diff-page.tsx`. `agents/tools.rs::is_generated` callers switch to the classifier (about 5 lines). |
| 4 Revisions | `viewed_files` stays as it is. The fork records revisions and hunk marks in its own tables, and the Viewed toggle also calls the fork's `mark_reviewed`. Hunk-level control goes in `components/diff/hunk-header.tsx`. View mode joins the `view-picker.tsx` / `ref-menu.tsx` options. PR heads come from `review_copy`'s `refs/diffity/pr/N` after each fetch. |
| 3 Claude view | `agents/tools.rs::call`: a fallback arm `_ => fork::mcp::call(...)`. `bin/diffity-mcp/tools.rs::all()`: `tools.extend(fork_tools())`. `open_link.rs`: accept `files`, `focus` and `scope` query params. `ReviewBackend`: new methods with default bodies, so upstream impls keep compiling. |

## 2. Requirement 4: revision-aware review

### The problem
After an amend, rebase or force-push, show only what changed in *the change* since I reviewed it:
- **not** new upstream code that arrived through a rebase;
- **never** something marked reviewed that I did not see.

This must work for a local worktree (an agent amends while I review) and for a PR (the author force-pushes).

### Options compared

| | (a) Depend on / vendor `review-core` | (b) Own layer: `git range-diff` + reviewed heads + hunk fingerprints | (c) Hybrid: own SQLite layer, port review-core's correspondence rules (recommended) |
|---|---|---|---|
| Build friction | Edition 2024 and let-chains (rustc ≥ 1.88). Not on crates.io (`publish = false`), so a git or path dependency. Hard dependency on tree-sitter + 7 grammars, with no feature gate. Needs romnn's patched `tree-sitter` copied into our `[patch.crates-io]` (patches don't travel), and `links = "tree-sitter"` blocks any other tree-sitter version. Adds about 45k lines of `src`, and rayon. | None. The git CLI, as Diffity already uses. | None. The git CLI only (`diff --histogram -U0`, `diff-tree -M`, `cat-file --batch`). No new crates. |
| Correctness, amend | Excellent. | Good for whole files, but range-diff pairs *commits*, not hunks. Content fingerprints alone carry marks onto duplicated code, which review-core explicitly forbids. | Good. Same cumulative-diff model as (a). |
| Correctness, rebase onto a new base | Excellent. Links go through merge-bases on both sides; a hunk whose base moved reopens as `TargetMoved`. | Weak. range-diff tolerates base moves at commit level, but squash or split confuses it, and it gives no answer per hunk. | Same as (a) for the cases we port: base-side footprint mapping and reopen-on-doubt. |
| Correctness, force-push of a PR | Good, but it only knows heads it saw. It keeps its own archive repo and data directory. | Needs the reviewed head pinned, or GC loses it. | Pins every reviewed head under `refs/diffity/rev/…` in the user's repo, as upstream already does with `refs/diffity/pr/N` and snapshot blobs. |
| Local worktree vs PR | Both, but its `ReviewKey` (clone-bound) and its store duplicate Diffity's sessions, so two sources of truth. | Both. | Both, keyed by Diffity's `review_sessions.id`, which already follows a branch or a PR across rewrites. |
| Upstream-merge cost | Low conflicts, high maintenance: format bumps (it had breaking changes in v0.3.0, at five weeks old, single author), the tree-sitter patch, and the MSRV floor. | Lowest. | Low: new modules plus the seams above. About 3k lines of Rust that we own. |

**Recommendation: (c).**
- review-core's model (cumulative merge-base→head diff, zero-context chunks, links typed by position then confirmed by content, reopen on any doubt) is the right algorithm. It is MIT OR Apache-2.0, so porting its logic, with attribution in `src-tauri/src/revisions/NOTICE`, is fine.
- Its packaging (filesystem store with no trait, patched tree-sitter, its own key space) is not.
- **Pushback on (b):** `git range-diff` does not decide hunk identity. We use the cumulative diff, so squash or split of commits doesn't matter. range-diff is only useful for an optional "which commits were rewritten" list, which I'd leave out until asked for.

### Design for (c)

**Revision**
- One revision = `(base, head)` for a session: `base` = merge-base(target, head), `head` = a commit.
- A worktree head is a synthetic commit: temporary `GIT_INDEX_FILE`, `add -A`, `write-tree`, `commit-tree`.
- Revisions are recorded **when I mark something**, not on every agent save (review-core ADR 4). The current state is always computed live.

**Pinning.** `refs/diffity/rev/<session-id>/<n>` points at the head, and at the base when base is not an ancestor of a ref the user keeps. The refs are deleted when their session is cleared.

**Unit**
- A unit is a zero-context chunk of `git diff --histogram -U0 base head` (one per file for mode, rename or binary changes).
- `evidence` = sha256 of: path(s), modes, the blob ids of both sides, and both sides' text.

**Correspondence**, reviewed revision R → current C, per file:
1. Map renames with `diff-tree -M` on head→head and base→base. A tie counts as ambiguous.
2. Build line maps from `git diff --histogram -U0` of R.head:path→C.head:path and of R.base:path→C.base:path.
3. A C unit is linked to the R unit whose head footprint (added lines) or base footprint (removed lines, insertion point) maps onto it.
4. Link kinds are `Unchanged`, `Changed`, `Untrusted` and `Ambiguous`. `Unchanged` needs all of these:
   - one-to-one;
   - byte-equal text;
   - the same base entry, or uniquely anchored base lines;
   - distinguishable from duplicates.
5. **A unit is reviewed only if the chain back to its mark is all `Unchanged`.** Merged or split units count as `Ambiguous` and reopen.

**Since my last review**
- Unreviewed units in C, labelled:
  - `new`;
  - `changed` (an interdiff of reviewed text → current text, rendered as a mini-diff inside the hunk);
  - `reopened: base moved` (the whole hunk).
- Units that disappeared are listed as "removed since your review".

**Store** (fork migrations, §6). `fork_revisions` and `fork_unit_marks` are the tables in full; no event log and no analysis cache in v1.
- `fork_revisions(session_id, n, base_sha, head_sha, ref_name, created_at)`;
- `fork_unit_marks(session_id, revision_n, path, unit_key, evidence, verdict, created_at)`, where verdict is `seen` | `flagged`.

**Relationship to upstream**
- Marking a file Viewed = marking all its units `seen` at the current revision.
- Upstream's `changes_since_blob` stays as the fallback for sessions with no revisions.
- Task rounds keep working. Their "Since round N" can switch to our view once it exists, without changing `task.rs`.

**PRs.** Same engine. The head comes from `refs/diffity/pr/N` after each fetch; the target is `origin/<baseRefName>`.
- Fork-scoped upstream fix: `catch_up_pr` should reset to a force-pushed tip when the task has no local rounds. I'd offer that one upstream as a PR.

**Agent invariant.** Agents can *read* review state (`get_since_review`) but can never mark units.

## 3. Requirement 5: file classification

### Classes
| Class | Group in the UI | Default |
|---|---|---|
| `source` | Read | shown |
| `test` (`fixture`, `benchmark` folded in) | Read | shown, paired with its subject |
| `migration` | Read | shown |
| `ci` | Build & config | shown |
| `build` | Build & config | shown |
| `config` | Build & config | shown |
| `manifest` (dependency manifest) | Dependencies | shown |
| `docs` | Docs | shown |
| `lockfile` | Skim | collapsed |
| `generated` | Skim | collapsed |
| `vendored` | Skim | collapsed |
| `binary` | Skim | collapsed |

`mechanical` is a **modifier, not a class**: a whitespace-only edit to a source file is still `source`, but it is grouped and collapsed under "Mechanical". Its kinds:
- `whitespace`;
- `reformat` (equal once all whitespace is removed; indentation-sensitive languages only trim line ends);
- `rename` (100% similarity);
- `mode` (mode change only).

### Rule order (first decisive rule wins, each step is explainable in a tooltip)
1. **Explicit config.**
   - File: `.diffity/classes` at the repo root, plus a local `.git/info/diffityclasses`. The local file wins, as with `.diffityignore`.
   - Format: gitignore-syntax patterns under `[class]` headers, built with the `ignore` crate we already use.
2. **`.gitattributes`.**
   - Attributes read: `linguist-generated`, `linguist-vendored`, `linguist-documentation`, and `-diff`/`binary`.
   - Read with one batched `git check-attr --stdin -z --source <head>`. Git older than 2.40 (Ubuntu 22.04 ships 2.34) has no `--source`, so it falls back to the worktree's attributes.
3. **Path rules.**
   - Port `git-pkgs/roles` `corpus/rules.json` (297 rules, data rather than code: copied with its NOTICE, MIT + Linguist MIT + CC0) and the lockfile and manifest names from `git-pkgs/manifests`.
   - Explicit priorities in Rust. No reliance on registration order.
   - Our additions: migrations (`migrations/`, `db/migrate/`, `alembic/versions/`, `*.sql` under them, `flyway`/`liquibase` dirs), common config files (`tsconfig*.json`, `.eslintrc*`, `.prettierrc*`, `.editorconfig`, `.env.example`), and lockfiles `bun.lockb` and `.terraform.lock.hcl`.
   - Generated: `__snapshots__`, `*.snap`, `*.g.dart`, `*.freezed.dart`, `*_generated.*`.
   - Tests: `*.test.tsx/.jsx`, `*Test.java`, `*Tests.cs`, `*_spec.rb`, `*_test.dart`, `*_test.exs`.
   - Fixed on purpose: `.npmrc`, `pip.conf`, `.cargo/config.toml` and `.yarnrc.yml` are `config` and **never** skimmed (git-pkgs/review hides them; they can change registries). Over-broad manifests patterns (`*-test.xml`, `sources.json`, `*.spec`, `metadata.json`) are not ported.
4. **Content sniffing**, on the first 8 KiB of the new side (the old side for deletions), via `git cat-file --batch`. Only for files not yet decided by steps 1–3.
   - A NUL byte means `binary`.
   - `@generated`, `Code generated … DO NOT EDIT.` or `DO NOT EDIT`, in the leading comment block only, means `generated`.
   - A `sourceMappingURL` comment, or a minified line (≥ 1000 code bytes with fewer than 1 space per 10 bytes), means `generated`.
5. **Mechanical detection.**
   - Whitespace: one `git diff --numstat -w --ignore-blank-lines` over the view, where 0/0 means whitespace-only. Indentation-sensitive extensions use `--ignore-space-at-eol` instead.
   - Reformat: compare both sides with all whitespace removed, for files under 1 MiB.
   - Rename and mode come from `--name-status`/`--summary`.

**Default**: `source` when nothing matched, like git-pkgs. The UI says "(default)", so it is clear there was no positive evidence.

**Test pairing**, ported from `git-pkgs/review` `split.go`:
- strip the test affixes from the name, then look for a non-test file with the same stem, scored by shared trailing directories;
- a tie means no pair.
- Used only for review order: each test sits right after its subject.

**fixup! folding:** the brief credits git-pkgs/review with it, but no version has that code. Before 2026-10-06 it assigned files to commits, and that code was deleted. With cumulative per-file classification there is nothing to fold, so this plan has no fixup handling. If you want commit-by-commit review later, fixup folding belongs there.

### Where it runs and what is cached
- `src-tauri/src/classify/` returns one `FileClass` per file: `path`, `class`, `mechanical?`, `reason`, `rule`, `pairs_with?`.
- The command is `get_file_classes(repo, ref, fingerprint)`. It costs about 3 git processes per view whatever the file count, and reuses the diff `fingerprint` as the cache key.
- In-memory LRU: per-file results keyed by `(old_blob, new_blob, path, rules_hash)`. No SQLite table, because recomputing is cheap.
- Front end: `useFileClasses` (TanStack Query, key `[repo, ref, fingerprint]`) in `src/features/classify/`.

### UI
- A class badge in the file tree, with the reason in a tooltip.
- A sidebar menu:
  - **Order**: Path (upstream default) / Review order;
  - **Show**: one checkbox per class;
  - "Collapse skim".
- Review order: Read → Build & config → Dependencies → Docs → Skim → Mechanical. Tests follow their subject. Folders are kept within each group.
- Skim and Mechanical files render collapsed (header only) and count separately in diff stats.

### MCP
- New tool `get_file_classes {files?}`.
- `get_diff` keeps its schema. Its manifest `[generated]` tag becomes `[<class>]`/`[mechanical: whitespace]`, and the patch leaves out everything in Skim, as it does today for "generated".

## 4. Requirement 3: Claude drives the view

### New and extended MCP tools (in-app and terminal variants, like the existing ones)
| Tool | What it does |
|---|---|
| `open_view {path?, ref?, files?, hunks?: [{file, side, start, end}], classes?, since_review?: bool, focus?: {file, line, side}}` | Superset of `open_in_diffity`. Opens or brings forward the view, then applies a **scope**: only those files/hunks/classes. The scope is a dismissible banner ("Scoped by Claude: 3 files, 5 hunks · Clear"). Terminal agents reach it through the deep link (new query params); in-app agents through the bridge. |
| `focus {file, line, side?}` | Scrolls the open view to a line and pulses it. |
| `annotate {set?, markers: [{file, line, end_line?, side?, kind: look \| why \| risk \| question, text}], replace?: bool}` | Adds markers in order. `set` names a walk ("auth-flow"); `replace` swaps out the set. |
| `clear_annotations {set?}` / `list_annotations {set?}` | |
| `get_file_classes {files?}` | §3 |
| `get_since_review {files?}` | Units not reviewed since my last mark: `new` / `changed` (with the interdiff patch) / `reopened`. Read-only (§2 invariant). |

### Annotations vs comment threads
| | Comment thread (upstream) | Annotation (fork) |
|---|---|---|
| Purpose | A conversation, a review finding, something to fix | Pointing at code: "look here, in this order" |
| Lifecycle | open / resolved / dismissed, replies, addressed_by | None. Replaced or cleared as a set. |
| GitHub | Posted with the review | Never leaves the app |
| "Send to Claude to fix" | Yes | No |
| Storage | `threads`/`comments` | `fork_annotations(id, session_id, set_name, ordinal, file_path, side, start_line, end_line, anchor_content, kind, body, agent_name, created_at)` |
| UI | Inline cards | A gutter marker plus a one-line callout (reusing guide-note rendering), a stepper "3 / 7 · n/p" (pattern from `guide-stepper.tsx`), and a sidebar list per set |

**Anchoring.** `anchor_content` re-anchors a marker the way threads are re-anchored today. Once the revision layer exists, markers on units that disappeared show as "outdated".

**Promote.** "Promote to comment" turns a marker into a draft thread, as "Add to my review" does for agent comments.

The guide is unchanged. A guide's `notes` could later be stored as an annotation set, but that is not needed.

## 5. Milestones

**Pushback on order.** I suggest **Claude-driven view second, revisions third**, rather than last:
- It is small, independent of the revision engine, and builds on the MCP, deep-link and guide code that already exists, so it is usable within days.
- Revision awareness is the largest and riskiest piece. Its local and PR halves share about 90% of the code (the PR half only adds pinning fetched heads and a remote base), so splitting them by source matters less than splitting engine from UI.

Each milestone ships on its own, with tests.

| # | Milestone | Contents | Done when |
|---|---|---|---|
| M0 | Fork hygiene (½ day) | Own bundle identifier, data dir and deep-link scheme, so the fork can run next to upstream Diffity. Updater off or pointed at the fork (see Q1). `FORK.md` with the merge procedure and the seam ledger. `fork_store` migration hook. Module skeletons. CI green on the fork. | Fork app builds, runs next to the upstream app, and CI passes. |
| M1 | Classification | `classify/` with the ported rules (+NOTICE), gitattributes, sniffing, mechanical detection and test pairing. `get_file_classes` command. Badges, filters, review order, collapsed Skim. MCP `get_file_classes` and the manifest tags. Rust table tests per rule source; vitest for ordering and filters. | Opening a real PR shows classes, I can hide lockfiles in one click, and Claude sees classes. |
| M2 | Claude-driven view | `open_view`, `focus`, `annotate`, `clear_annotations`, `list_annotations`. `fork_annotations` table. Scope banner, marker gutter, stepper. Deep-link params. Bridge round-trip test (as `tests/bridge_round_trip.rs`). | From a terminal Claude: "walk me through the auth change" opens a scoped view with stepped markers. |
| M3a | Revision engine (no UI) | `revisions/`: snapshot, pin, units, correspondence, marks. `fork_revisions`/`fork_unit_marks`. Git fixtures: amend, `rebase` onto a moved main, interactive squash/split, force-push to a bare remote, rename and edit, duplicated hunks, hunk merge/split, base-only change under a hunk, worktree edits. | Fixture suite green, with the invariant tested: nothing ever ends up reviewed that wasn't. |
| M3b | Revisions, local worktree UI | "Since my last review" view mode, per-hunk mark/unmark, interdiff rendering for `changed`, a revisions strip, and "next unreviewed" (keyboard). Viewed toggle wired to unit marks. MCP `get_since_review`. | Claude amends while I review, and I see only the delta. |
| M4 | Revisions for PRs | Pin each fetched `refs/diffity/pr/N` head. The PR base is the merge-base of the remote target. Banner after a force-push ("PR rewritten, 3 hunks changed since your review"). `catch_up_pr` fix (upstream PR candidate). | Author force-pushes a rebase, and I see only their edits, not main's. |
| M5 | Polish (optional) | Partial approval inside a changed hunk (ADR 10), annotation outdating via revisions, guide notes as an annotation set, and a commit-by-commit view with fixup folding if wanted. | |

## 6. Staying mergeable with upstream

**Remotes.** `origin` = `clementdenis/diffity` and `upstream` = `nilbuild/diffity` are set up already.

**Merge, don't rebase.**
- `main` is the fork's published branch.
- Upstream is pulled in with `git fetch upstream && git merge upstream/main`, about weekly and at each upstream tag. Upstream has 190 commits in the last 30 days.
- Enable `git rerere`, so a conflict is resolved once.
- Rebasing a published long-lived fork would rewrite its history at every sync, and conflicts would replay commit by commit.

**Seam ledger.** `FORK.md` lists every upstream file the fork edits and why. A merge conflict outside that list means a seam leaked. Target: no more than about 15 upstream files touched, each by a few lines.

**Database: separate version counter.**
- Upstream's single `user_version` would collide with ours. If we took v15 and upstream later shipped v15, its migration would be skipped on our users' DBs.
- So the fork keeps a `fork_schema(version)` table, with its own `fork_store::migrate` called right after upstream's.
- All fork tables are prefixed `fork_`. Upstream builds ignore them.

**Code placement.**
- Rust: `src-tauri/src/{classify,revisions,annotations,fork}/`.
- Front end: `src/features/{classify,revisions,annotations}/`.
- Fork commands sit in one block at the end of `generate_handler!`.
- New `ReviewBackend` methods have default bodies.

**Licensing.**
- The fork stays MIT. Each ported source keeps its notice: `classify/NOTICE` (git-pkgs roles/manifests/review MIT, Copyright (c) 2025–2026 Andrew Nesbitt; Linguist MIT, Copyright (c) 2017 GitHub, Inc.; github/gitignore CC0) and `revisions/NOTICE` (review-core MIT OR Apache-2.0).
- No code from romnn's GPL crates; none were opened.

**Generic fixes go upstream as PRs**, to shrink the fork: the `catch_up_pr` force-push handling, and maybe `get_file_classes` if upstream wants it.

## 7. Open questions for you

1. **App identity and updates.** As forked, the app uses `com.diffity.app`, the `diffity://` scheme and the upstream updater endpoint. A fork build would *auto-update to upstream's signed release* and lose fork features. My proposal: own identifier and scheme, updater disabled, fork releases built locally. Do you want CI-signed fork releases instead (that needs your own minisign key)?
   - *M0 default, pending your answer:* the fork ships as upstream's existing Diffity Dev channel (`com.diffity.app.dev`, `diffity-dev://`, its own data dir, updater off). No identity seams were needed. See FORK.md.
2. **Viewed checkbox vs per-hunk marks.** I propose "Viewed" = all units of the file seen, with per-hunk marks as an extra control. Or should per-hunk marking replace the file checkbox?
3. **Refs in your repos.** OK to pin reviewed heads under `refs/diffity/rev/...`? Upstream already writes `refs/diffity/pr/N` and blobs there. The alternative is a private archive repo per project, as review-core does: more disk, more code.
4. **Override file.** Is `.diffity/classes` (committed) + `.git/info/diffityclasses` (local) good, or should it be a section in a single `.diffity.toml`?
   - *M1 default, pending your answer:* the two files, as proposed.
5. **Reformat detection.** Is "equal once all whitespace is removed" enough, or do you need language-aware reformat detection (that would pull in tree-sitter)?
6. **Commit-by-commit review.** Should the cumulative "since last review" diff be the only revision view, or do you also want per-commit range-diff views, where fixup folding would live?
7. **Agents marking review state.** I made `get_since_review` read-only, and agents can never mark hunks reviewed. Confirm.

## 8. Risks

- **Upstream churn in the hot UI files** (`diff-page.tsx`, `hunk-header.tsx`, `sidebar.tsx`, `file-tree-item.tsx`). Mitigation: keep the edits to single wrapper components or hooks per file, and use the seam ledger.
- **Correspondence correctness** is subtle (duplicates, renames, merged or split hunks). Mitigation: port review-core's rules and invariants, not a simplified version; use an adversarial fixture suite in M3a; on doubt, reopen.
- **Performance on large PRs.** Per-file `git diff` calls for line maps could reach hundreds of processes. Mitigation: only files whose blobs differ between revisions need maps (identical base and head means unchanged, review-core's shortcut). Use `cat-file --batch`, and run on a background thread as `get_diff_with` does.
- **Linux, git 2.34:** no `check-attr --source`, so the worktree-attributes fallback can misclassify historical views.
- **Pinned refs pile up.** They are cleaned up with their session. Old sessions are never cleared automatically today; I'd add an age-based prune in M5 if it matters.
- **Rules drift from git-pkgs.** It's a snapshot port, refreshed by hand when it matters.
