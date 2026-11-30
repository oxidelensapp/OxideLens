# Releasing

OxideLens ships only stable SemVer releases. Every release is built on macOS
(arm64) by GitHub Actions on the hosted `macos-14` runner and published to the
[Releases][releases] page.

## Rules

- Tags use the strict form `vMAJOR.MINOR.PATCH` (`v0.2.0`). Pre-release and
  build suffixes are rejected.
- A tag is valid only if it points to a commit on `main`.
- The tag version must equal the workspace version in the root `Cargo.toml` and
  the renderer version in `apps/desktop/ui/package.json`. The release workflow
  fails otherwise.

## Cut a release

1. Make sure `main` is green in CI and the working tree is clean.
2. Bump the versions (replace `0.2.0` with the new version):

   ```sh
   # Root workspace version (Cargo.toml -> [workspace.package].version)
   # apps/desktop/ui/package.json and package-lock.json
   npm --prefix apps/desktop/ui version 0.2.0 --no-git-tag-version
   ```

   Edit `Cargo.toml` by hand so that `[workspace.package].version = "0.2.0"`.
3. Verify the release inputs locally:

   ```sh
   GITHUB_REF_NAME=v0.2.0 node scripts/verify-release-tag.mjs
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   npm --prefix apps/desktop/ui run build
   ```

4. Commit through a short-lived branch and merge into `main`:

   ```sh
   git checkout -b chore/release-v0.2.0
   git add Cargo.toml apps/desktop/ui/package.json apps/desktop/ui/package-lock.json
   git commit -m "chore(release): v0.2.0"
   git checkout main
   git merge --no-ff chore/release-v0.2.0 -m "Merge branch 'chore/release-v0.2.0'"
   ```

5. Create an annotated tag and push both `main` and the tag:

   ```sh
   git tag -a v0.2.0 -m "OxideLens v0.2.0"
   git push origin main
   git push origin v0.2.0
   ```

6. The `Release` workflow validates the tag, runs the test suite, builds the
   Tauri bundles, and creates the GitHub Release with:

   - `OxideLens_<version>_aarch64.dmg` — installer image;
   - `OxideLens-v<version>-aarch64.app.zip` — zipped application bundle.

## Signing

Release builds are currently unsigned and not notarised. Users open the app via
right-click → Open on first launch. Code signing, notarisation, and the
corresponding repository secrets will be added in a dedicated change; the
workflow already builds the same artifacts that signing will consume.

## Retries

The workflow runs only for tag pushes. If a release job fails, re-run the failed
jobs from the Actions UI; the tag and release are left untouched until the build
succeeds. A tag that is non-SemVer, off `main`, or out of sync with the versions
fails before any build starts.

[releases]: https://github.com/tox1koman/OxideLens/releases
