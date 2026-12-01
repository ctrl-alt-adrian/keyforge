# Linux distribution packages

The canonical [Linux packaging guide](</home/adrian/Dropbox/keyforge/docs/process/linux-packaging.md>)
documents the Ubuntu 22.04 build baseline, dependencies, Debian/RPM/AppImage
commands, installation, update ownership and verification limits.

From an Ubuntu 22.04 build environment with the documented tools installed:

```sh
cargo build-app
python scripts/package_linux.py --binary frontends/gpui/target/release/keyforge-gpui
```

This creates x86-64 `.deb`, `.rpm`, `.AppImage`, a signed-update archive input
and their SHA-256 sidecars under ignored `dist/`. Signing remains an explicit
step through `scripts/release.py sign`; this command does not publish anything.
The published v0.2.0 artifacts are unchanged; these additions are unreleased.
