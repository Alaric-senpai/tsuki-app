# Testing policy — GitHub dev branches, no releases

This file records the instruction for how work in this repo is tested: **all builds and
test runs happen on GitHub Actions against development branches. Development branches never
produce a release.**

## Where tests run

- Tests run in CI, on GitHub, via `.github/workflows/test.yml` (workflow name: **Tests**).
- The dev branches are the version branches matching **`1.1.*`** (for example `1.1.4`, `1.1.5`).
- Writes end up on the current dev branch with `git push origin <branch>`, which triggers **Tests**.
- `workflow_dispatch` is available for a manual run on any branch when needed.
- Do **not** run `cargo build` / `bun run build` locally. The dev machine is low on RAM;
  local builds are intentionally skipped and CI is the source of truth.

## What the dev branch runs (gates)

Workflow **Tests** → these jobs, and nothing else:

**Rust gates** (`dstauri/src-tauri`)

1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`

**Frontend gates** (`dstauri`)

1. `bun run typecheck` (`tsc --noEmit`)
2. `bun run test` (vitest)
3. `bun run lint`
4. `bun run build` (static export must succeed)

**All checks** — an aggregate job that fails unless both gates above succeed. This is the single
required status context for branch protection.

Sidecars and the TUI sidecar are built inside CI before any cargo step (they are gitignored),
so CI is also the check that the sidecar build path still works.

## What a dev branch must never do

- No release. No tag. No published artifacts.
- Release creation lives exclusively in `.github/workflows/release.yml`, which runs from
  **`main`** only, after **Tests** is green on that commit. A `1.1.*` branch can pass every gate
  and still publish nothing.

## How to verify a change

1. Commit small, conventional-style changes (`fix(...)`, `feat(...)`, `docs(...)`).
2. `git push origin <dev-branch>`.
3. Watch the run:
   ```
   gh run list --workflow Tests --branch <dev-branch> --limit 1
   gh run watch <run-id> --exit-status --interval 15
   ```
4. Read the failing job's log from CI, fix, push again. Repeat until **All checks** is green.
5. Report the result honestly: a gate that could not run is reported as not run, never as passed.

## Promotion to a release

Only after the dev branch work is complete and its **Tests** run is green:

1. Merge the dev branch into `main` (PR, one approving review — `main` is protected).
2. **Tests** runs again on `main`; **All checks** must pass.
3. The **Release** workflow then builds Windows and Linux artifacts and publishes the tag
   derived from `dstauri/package.json`. Manual dispatch is available as an emergency path.

Nothing about testing on a dev branch touches the release path.
