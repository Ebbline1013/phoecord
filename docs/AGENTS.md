# Rules for AI agents (Claude Code, Cursor) and people: the PhoeCord repository

The single source of truth for how work is done here. [`CONTRIBUTING.md`](../CONTRIBUTING.md) repeats only the git steps for humans; which document to read for which task is in [`docs/README.md`](README.md).

## First

1. Read this file, [`CONTRIBUTING.md`](../CONTRIBUTING.md) and [`SECURITY.md`](../SECURITY.md).
2. Working on a task: read [`docs/phase-3/AGENTS.md`](phase-3/AGENTS.md) (it holds for Phase 4 too), and the last 30 lines of the ledger of the plan the task is in: [Phase 4](phase-4/README.md), where new tasks are made, or [Phase 3](phase-3/README.md). The other plans are closed; Phases 1, 2, 2-plugins and 5 are history (the plugin system, the proxy, Electron support and the Android version were removed from this fork).
3. Looking for a file: [`docs/CODE_MAP.md`](CODE_MAP.md). Looking for how something works: [`ARCHITECTURE.md`](ARCHITECTURE.md).

## Living docs: always update

A change that leaves these documents wrong is not done. Update them in the same commit:

| You changed | Update |
|:---|:---|
| Added, renamed, moved or removed a crate, module, file, config key or env variable | [`docs/CODE_MAP.md`](CODE_MAP.md) |
| Anything users notice | [`docs/CHANGELOG.md`](CHANGELOG.md), "Unreleased" |
| Merged the code of a plan task | its status in the plan's `README.md` task table (the only place progress is tracked), closed in the same PR, with the counts above the table and in [`ROADMAP.md`](ROADMAP.md). **Code merged = task closed** (owner's ruling, 2026-12-25): a live check or a missing tester never keeps a task open |
| How we reach Phoenix | [`ARCHITECTURE.md`](ARCHITECTURE.md) |
| A new secret, key or place where one is stored | the secrets table in [`docs/GOVERNANCE.md`](GOVERNANCE.md) (never the value) |
| A new kind of breakage or a new diagnostic | [`docs/RUNBOOK.md`](RUNBOOK.md) |
| A decision by the owner | a `Ruling:` line in the plan's `ai/ledger.md`, then `python scripts/gen_decisions.py` |

`docs/DECISIONS.md` is generated: never edit it by hand. `scripts/check.sh` fails if it is stale.

A large document starts with a line `Checked against code: <sha>, <date>.` Whoever re-checks it against the code updates that line.

## How to work

- Branch from a fresh `origin/main` with a prefix: `feat/`, `fix/`, `refactor/`, `chore/`, `docs/`. Commits follow Conventional Commits, scope = crate name without `phoecord-`.
- **Commit as you go, not once at the end** (owner's ruling, 2026-12-07). A task is many small commits on its branch, made through the middle of the work and pushed as you go: each finished step (a locator, a hook, its tests, its strings, the docs) is its own commit, so the branch shows the work as it moves and nothing is lost if a session stops. Wrong: one task, one commit at the end. Right: one task, ~15 commits (middle, middle, …, end). Each commit is still one logical change in Conventional Commits, and builds where it can (they all land in `main`: rebase-merge keeps every commit).
- One task per PR, and the whole task: a part of a task gets its own PR only when it unblocks another task (Phase 2 ruling, 2026-12-01). The PR template's checklist is part of the work, not decoration.
- A new plan copies the shape of [`docs/phase-1/`](phase-1/): `README.md` (with the task table), `AGENTS.md`, `ai/spec.md`, `ai/plan.md`, `ai/ledger.md`.
- An owner decision is never changed silently: a new `Ruling:` line plus the edit in the same commit. Format: [`docs/_template/ruling.md`](_template/ruling.md).
- Language: all docs, comments, commit messages and PRs are **English**. User-facing strings of the app are localized (English source; Russian, Polish, Spanish, Turkish, Indonesian, Arabic and Japanese all complete — `scripts/check_i18n.py` fails on any gap; ARCHITECTURE.md, "Localization").

## Never

- Commit Discord tokens, traffic dumps, `.env` files, Discord client binaries or disassembly of them.
- Remove or edit [`LICENSE`](../LICENSE), [`NOTICE`](../NOTICE) or the notices in [`LICENSES/`](../LICENSES/).
- Use `unsafe` outside the loader (`crates/phoecord-loader`) when there is a safe way, or without a `// SAFETY:` comment.
- Write tests that touch the network or need a Discord token.
- Merge into `main` yourself. Only the repository owner merges.

## Checks before merging

```bash
bash scripts/check.sh            # Windows: powershell -File scripts/check.ps1
```

It runs, in order and stopping at the first failure: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `python scripts/gen_decisions.py --check`, `python scripts/check_code_map.py`, `python scripts/check_i18n.py`. GitHub Actions runs the same on Linux, Windows and macOS. Put the result in the PR's "Checks" section or link the green CI run.
