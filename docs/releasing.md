# Building and releasing Keyforge

Release archives are signed for the in-app updater. The GitHub Actions secret
`KEYFORGE_UPDATE_SIGNING_KEY` must match the committed
[public key](../core/update-public-key.pub); signing and verification must pass
before publication. See the canonical [application update guide](</home/adrian/Dropbox/keyforge/docs/features/application-updates.md>)
for notification, installation and key-management details.

Run these commands from the repository root:

| Command | Result |
|---|---|
| `cargo build-local` | Build the development executable without launching. |
| `cargo app` | Build if needed and launch the development executable. |
| `cargo build-app` | Build the optimized executable used by release runners. |
| `cargo app --release` | Build if needed and launch the optimized executable. |

Executables are under `frontends/gpui/target/debug/` or
`frontends/gpui/target/release/`, named `keyforge-gpui` (`.exe` on Windows).
Explicit `--target` builds add a target-triple directory; `CARGO_TARGET_DIR`
overrides the base directory. Cargo's checked-in aliases use `--locked`.

## Release checklist

Linux builds use Ubuntu 22.04 and additionally generate `.deb`, `.rpm`,
`.AppImage` and an AppImage update tar archive. The existing target-named tar
archive remains for v0.2.0 updater compatibility. See [Linux packaging](linux-packaging.md).
These installer additions are unreleased; they do not replace published v0.2.0 assets.

1. Update both Cargo package versions and lockfiles, the README version badge
   and the matching `CHANGELOG.md` section.
2. Run the checks in the canonical guide, including
   `python scripts/release.py validate --tag vX.Y.Z`. Build with
   `cargo build-app` and exercise the app locally before release approval.
3. After review, merge the release changes into `main`. From a clean checkout
   of that reviewed commit, create and push its matching `vX.Y.Z` tag only when
   the owner authorizes release. Tagging and pushing are deployment actions.
4. Watch **Actions → Release builds**. All four native builds must succeed
   before the workflow publishes the GitHub Release and SHA-256 sidecars.
5. Download the intended platform package and verify its checksum. Linux offers
   native installers, AppImage and portable tar.gz; macOS ARM64/Intel and Windows use zip. Update archives are signed;
   Apple notarization and Windows Authenticode signing are not configured.
   Native system prerequisites still apply.

The canonical [release guide](</home/adrian/Dropbox/keyforge/docs/process/releases.md>)
records native prerequisites, packaging and checksum commands, validation,
explicit tag/push commands and release failure handling.
The [release workflow](../.github/workflows/release.yml) builds Linux, macOS and
Windows artifacts only when a matching `vX.Y.Z` tag is pushed; no branch or PR
build is triggered. The release badge reflects the latest tag build.
