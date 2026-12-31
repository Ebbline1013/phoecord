# Contributing

We use GitHub Flow: every change is its own branch and Pull Request. The rules (branch prefixes, commits, who merges, checks, living docs) live in [`docs/AGENTS.md`](docs/AGENTS.md), the single source of truth; this page only lists the steps for a human. Which document to read for which task: [`docs/README.md`](docs/README.md).

Branch prefixes: `feat/`, `fix/`, `refactor/`, `chore/`, `docs/` (example: `feat/theme-elements`). Commits follow [Conventional Commits](https://www.conventionalcommits.org/); the scope is the crate name without `phoecord-`: `feat(loader): draw the themes page`, `fix(loader): reject ambiguous AOB matches`.

## Task cycle

1. **Branch from a fresh `main`.** Afterwards `git branch` shows the new prefixed branch.

   ```bash
   git checkout main
   git pull origin main
   git checkout -b feat/my-feature
   ```

2. **Develop in atomic commits, and commit as you go.** One commit is one finished change that builds and passes tests; a task is many of them, made and pushed through the middle of the work, not one at the end (`docs/AGENTS.md`, ruling 2026-12-07).

   ```bash
   git add <files>
   git commit -m "feat(loader): add a Quick CSS editor"
   ```

3. **Sync with `main` before pushing.**

   ```bash
   git fetch origin main
   git rebase origin/main
   ```

   On conflicts: fix the files, `git add <files>`, then `git rebase --continue`. After the rebase the checks must pass again.

4. **Push and open a Pull Request.**

   ```bash
   git push -u origin feat/my-feature
   ```

   On GitHub: **Compare & pull request** → fill in the template. Every PR is assigned to **Nanda070** and requests Nanda070's review automatically (`.github/CODEOWNERS`, `.github/workflows/assign.yml`); nothing is merged without it.

5. **Review and merge are done by the owners.** They read **Files changed**, leave comments and **Approve**, then **Rebase and merge**: every commit of the branch lands in `main` under your name, so keep them clean (one logical change each, Conventional Commits, each one builds where it can). **Every PR keeps all its commits** (owner's ruling, 2026-11-29): a PR with 10 commits puts 10 commits in `main`, never 1; no PR is squash-merged, `wip`, `fix typo` and review-fixup commits included, so tidy them before review if you do not want them in `main`. Squash and merge is turned off in the repository settings (2026-11-29). The branch is deleted.

## Testing

Tests never call Discord and never need a token. What the loader draws needs the real
client; the rest is covered by the workspace tests:

```
cargo test --workspace
```

## Before a Pull Request

CI runs the same checks on Linux, Windows and macOS. Locally, in one command:

```bash
bash scripts/check.sh            # Windows: powershell -File scripts/check.ps1
```

It runs `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, and checks that `docs/DECISIONS.md` is up to date and that every English string has a Russian translation.

## Code rules

- **Crate boundaries.** `phoecord-core` depends on none of our crates and does no I/O. The loader (`phoecord-loader`) runs inside Discord Phoenix; everything else stays outside the client.
- **`unsafe`.** It belongs in the loader (`phoecord-loader`). Elsewhere only for a call into the system that has no safe way (there are a few, in `phoecord-cli` for example). Always with a `// SAFETY:` comment above every block.
- **Tests without network.** Tests never call Discord and never need a token.
- **User-facing text.** Every string a user sees goes through the localization layer (`phoecord-i18n`, Fluent: `crates/phoecord-i18n/i18n/<lang>/main.ftl`). English (`en`) is the source language and every other language (Russian, Polish, Spanish, Turkish, Indonesian, Arabic, Japanese) must be complete: `scripts/check_i18n.py` fails on a missing or extra key, a duplicate id, or a different set of `{ $variables }`. A new English string is not done until all seven translations carry it.
- **License.** PhoeCord is GPL-3.0-or-later ([`LICENSE`](LICENSE), [`NOTICE`](NOTICE)); by contributing you license your work under it. Never remove the notices in [`LICENSES/`](LICENSES/).

## What not to send

- Discord tokens, traffic dumps with personal data, Discord client binaries or disassembled pieces of them.

Problems go into [Issues](https://github.com/Nanda070/phoecord/issues). Leaks of personal data or secrets, and vulnerabilities, go privately, never into an issue: [DM `nandak070` on Discord](https://discord.com/users/1219803151180370021) (user ID `1219803151180370021`), see [`SECURITY.md`](SECURITY.md).
