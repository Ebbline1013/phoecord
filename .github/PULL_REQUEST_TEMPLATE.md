## What

<!-- Briefly: what changed and why. PR title as type(scope): description, e.g. feat(loader): theme schedule. If it closes a plan task, name it. -->

## How to test

<!-- Steps for the reviewer: commands, Discord client (Phoenix Stable / Canary), what should happen. -->

## Checks

<!-- The output summary of scripts/check.sh, or a link to the green CI run. -->

## Checklist

- [ ] Branch prefixed `feat/` `fix/` `refactor/` `chore/` `docs/`, commits in Conventional Commits format
- [ ] Rebased on a fresh `main` (`git rebase origin/main`)
- [ ] `scripts/check.sh` (or `check.ps1`) passes: fmt, clippy `-D warnings`, tests, `gen_decisions.py --check`, `check_i18n.py`
- [ ] Tests do not touch the network and need no Discord token
- [ ] New `unsafe` only in the loader or for a system call that has no safe way, with a `// SAFETY:` comment
- [ ] Living docs from the `AGENTS.md` table updated in this PR: `docs/CODE_MAP.md`, `docs/CHANGELOG.md` ("Unreleased"), task status in the plan's README
- [ ] New user-facing strings are in every `.ftl` file (`check_i18n.py` requires the same keys in all languages)
- [ ] Touches the loader, the theme fetch, the updater or the Phoenix download: owners requested as reviewers (`SECURITY.md`)
- [ ] No tokens, traffic dumps or client binaries

<!-- Review and merging into main are done by the owners. -->
