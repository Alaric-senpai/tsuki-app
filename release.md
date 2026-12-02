# Merge and release procedure (after tests pass)

This file dictates how a verified development branch becomes a release of Tsuki. It assumes
`test.md` has already been followed: the gates ran on GitHub Actions on the dev branch, and
**All checks** is green. Nothing in this file may be used to skip those gates.

Two facts drive the whole procedure:

- **`main` is the only branch that can release.** `.github/workflows/release.yml` triggers from a
  successful **Tests** run on `main`, never from a `1.1.*` branch and never from a pushed tag.
- **A release is an artifact of a merged, CI-verified commit.** The tag is created by CI on the
  commit it built, not by hand.

## 1. Preconditions

Do not start merging until all of these are true:

- [ ] The dev branch (`1.1.*`) has a green **Tests** run for the exact commit you intend to ship.
- [ ] `CHANGELOG.md` has an entry at the top for the version you are releasing, dated, with
      `Added` / `Fixed` / `Changed` / `Notes` as applicable. It is published verbatim as the
      release body, so it is user-facing prose.
- [ ] The version is bumped in **all three** places and they agree:
      - `dstauri/package.json` → `"version"` (this is the value CI reads to derive the tag),
      - `dstauri/src-tauri/Cargo.toml` → workspace `version`,
      - `dstauri/src-tauri/tauri.conf.json` → `"version"`.
- [ ] Any decision record for the change is in `dstauri/docs/decisions/`.
- [ ] `docs/PROGRESS.md` is updated: what shipped, what is next, open questions.
- [ ] The tree is clean apart from intended changes; `git diff --check` reports nothing.

If a gate could not run, stop. Ask, or say explicitly that the release is unverified — never
merge on an assumption.

## 2. Version bump commit

Keep the bump separate from feature work:

1. Edit the three version fields, add the `CHANGELOG.md` entry, update `docs/PROGRESS.md`.
2. Commit on the dev branch: `chore(release): prepare vX.Y.Z`.
3. `git push origin <dev-branch>`.
4. Confirm **Tests** is green on that commit:
   ```
   gh run list --workflow Tests --branch <dev-branch> --limit 1
   gh run watch <run-id> --exit-status --interval 15
   ```

A version bump is a code change: it gets the same gate treatment as everything else.

## 3. Merge into `main`

`main` is protected: a pull request, one approving review, and the **All checks** status context
are required, with the branch up to date (`strict: true`). Force pushes and deletion are disabled.

1. Open the PR from the dev branch into `main`:
   ```
   gh pr create --base main --head <dev-branch> \
     --title "release: vX.Y.Z" \
     --body "Gates: Tests run <run-id> green. See CHANGELOG.md for the release notes."
   ```
2. Wait for **Tests** to run on the PR and for **All checks** to report success.
3. Get the approving review. Stale reviews are not dismissed, but the required check is.
4. Merge. Conventional style commits only; do not squash away the PR history unless the branch is
   a single concern.
5. Do **not** push a tag from the dev branch. It does not trigger a release, and it can block one:
   the version job skips publishing when the tag already exists.

## 4. What CI does after the merge

Once the merge commit lands on `main`:

1. `Tests` runs on `main` (push trigger). It must reach **All checks** = success.
2. `release.yml` starts through `workflow_run` and, in order:
   - **version** — reads `dstauri/package.json`, computes `tag = v<version>` (unless a manual
     `tag` input overrides it), and checks whether that tag already exists. If it does, the run
     **purposely does nothing** and reports success with `skip=true`. The tag is created on the
     tested SHA.
   - **verify-ci** — for `workflow_run` it is satisfied by the successful `Tests` run; for manual
     dispatch it re-checks that **All checks** passed for that exact commit (`skip_ci_check`
     bypasses this only in an emergency).
   - **publish-tauri** — builds and publishes:
     - **Linux** (`ubuntu-22.04`): `appimage`, `deb`, `rpm`;
     - **Windows** (`windows-latest`): `nsis` installer plus a portable `.exe`
       (needs the Microsoft Edge WebView2 Runtime at runtime);
     - macOS is intentionally skipped.
   - `beforeBuildCommand` (`bun run sidecars && bun run cli-sidecar && bun run build`) runs inside
     the build, so `yt-dlp`, `ffmpeg` and the `tsuki-cli` sidecar are produced per platform — they
     must not be committed.
3. The release is published **non-draft, non-prerelease**, with `CHANGELOG.md` as its body.
   Updater JSON is not uploaded by this workflow.

## 5. Verify the release

Do not announce anything until these pass:

```
gh run list --workflow Release --limit 3
gh release view vX.Y.Z                       # tag, assets, notes
git ls-remote --tags origin 'vX.Y.Z'         # tag points at the tested commit
```

- [ ] Release exists for `vX.Y.Z`, non-draft, notes render correctly.
- [ ] Linux assets present: AppImage, `.deb`, `.rpm`.
- [ ] Windows assets present: NSIS installer and `-portable.exe`.
- [ ] The tag's SHA equals the tested merge commit on `main`.
- [ ] Download one artifact and confirm the version reported by the app matches the tag.

If the version job skipped because the tag already existed, that is the duplicate guard working.
Either bump the version and re-merge, or pass an explicit `tag` input for a hotfix (below).

## 6. Hotfix releases (same version)

When a fix must ship without moving the version (e.g. `v1.1.4-hotfix.2`):

1. Merge the fix through the same PR path into `main`; `Tests` must be green.
2. Run Release manually with the explicit tag, because `package.json` still says `1.1.4`:
   ```
   gh workflow run Release --ref main -f tag=v1.1.4-hotfix.2 -f skip_ci_check=false
   ```
3. The manual path re-verifies **All checks** for the commit under test. Keep
   `skip_ci_check=false`; the override exists only for a broken runner, and using it must be stated
   plainly as an unverified release.
4. Verify as in step 5.

## 7. If something is wrong after publishing

- **Broken build, correct code:** fix forward on a new dev branch and release the next version.
  Never move or force-push an existing release tag.
- **Wrong notes only:** edit the release body with `gh release edit vX.Y.Z --notes-file CHANGELOG.md`.
- **Missing asset:** re-run the failed `publish-tauri` job for that platform; it re-uploads with
  `--clobber` for the portable binary and `tauri-action` retries twice.
- **Never** delete a published release or tag to "start over". The duplicate-tag guard means a
  re-used tag silently produces no release, which looks like a CI flake and hides the real state.

## 8. Hard rules

- Releases only from `main`, only after **Tests** is green on the merged commit.
- No tag creation by hand from a dev branch; CI owns the tag.
- No skipped CI checks unless it is an emergency and the release is labelled as unverified.
- The version must agree in `package.json`, the workspace `Cargo.toml` and `tauri.conf.json`.
- `CHANGELOG.md` is the release body: write it for users, not for the diff.
- Keep `main` linear and reviewable; one concern per PR, one release per version.
