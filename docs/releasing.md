# Releasing

OxideLens ships only stable SemVer releases. Builds run locally on macOS (arm64);
CI pipelines are deferred for now, so the same checks run before each commit and the
release is built and published from the developer machine.

## Rules

- Tags use the strict form `vMAJOR.MINOR.PATCH` (`v0.2.0`). Pre-release and
  build suffixes are rejected.
- A tag is valid only if it points to a commit on `main`.
- The tag version must equal the workspace version in the root `Cargo.toml` and
  the renderer version in `apps/desktop/ui/package.json`.
  `scripts/verify-release-tag.mjs` enforces both rules.

## Cut a release

1. Make sure `main` is clean and the local checks pass (see `AGENTS.md` §8).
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

6. Build the bundles locally:

   ```sh
   cd apps/desktop
   cargo tauri build
   ```

   Artifacts land in the workspace target directory:

   - `target/release/bundle/macos/OxideLens.app` — application bundle;
   - `target/release/bundle/dmg/OxideLens_<version>_aarch64.dmg` — installer image.

7. Zip the application bundle and publish the release:

   ```sh
   cd ../..
   ditto -c -k --keepParent target/release/bundle/macos/OxideLens.app \
     "OxideLens-v0.2.0-aarch64.app.zip"

   gh release create v0.2.0 \
     "target/release/bundle/dmg/OxideLens_0.2.0_aarch64.dmg" \
     "OxideLens-v0.2.0-aarch64.app.zip" \
     --title "OxideLens v0.2.0" --generate-notes
   ```

   Without `gh`, upload the same files from the Releases page.

## Signing

Release builds are currently unsigned and not notarised. Users open the app via
right-click → Open on first launch. Code signing and notarisation will be added
in a dedicated change; the local build already produces the artifacts they
consume.

## Rebuilds

A failed local build publishes nothing: fix the problem, rebuild, and recreate
the tag if it was already pushed (`git tag -f v0.2.0`, then
`git push --force origin v0.2.0`). Never upload artifacts built from a tag that
does not point to a commit on `main`.

[releases]: https://github.com/tox1koman/OxideLens/releases
