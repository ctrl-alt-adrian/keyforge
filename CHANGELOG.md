# Changelog

Changes are recorded here before a release is tagged. Publishing is controlled
by matching `vX.Y.Z` tags.

## [Unreleased]

## [0.2.1]

### Added

- Linux x86-64 Debian/RPM installers and AppImage packages with desktop integration.
- Signed AppImage update archives that replace and restart the outer image.

### Changed

- Build Linux releases on Ubuntu 22.04 and reject executables requiring glibc newer than 2.35.
- Keep the original signed Linux tar archive for existing portable installations.

### Fixed

- Use the host keyboard library to preserve Compose behavior on newer Linux desktops.
- Keep cached packaging tools out of uploaded release artifacts.

## [0.2.0] - 2026-12-01

### Fixed

- Package macOS and Windows ZIP archives when dependency notices have pre-1980 timestamps.

- Preserve edits made while another keymap is loading, and retain invalid drafts
  when reselecting a layer or attempting destructive navigation.
- Share modifier composition between legacy and live editors without duplicating
  modifiers already included in a keycode or alias.
- Insert required ZMK headers for edited combo, macro, behavior and encoder
  bindings while preserving unrelated configuration and imported source.
- Report process-output reader failures instead of silently truncating logs.
- Center single key legends in the inspector, retain compound legends, and show
  mapped media, Bluetooth, modifier, layer and system icons.
- Allow definition previews to expand and collapse, reopen a hidden inspector
  when selecting a key, and retain mounted keyboard focus after navigation.

### Changed

- Consolidate definition staging into one transaction that preserves drafts on
  failure and prepares fallible work before changing staged configuration.
- Prepare build preferences before marking a build active; bound the raw
  compiler-output queue and drain it before joining its reader threads.
- Avoid rebuilding editing controls for pane, appearance and streaming-output
  updates; release controls and subscriptions for removed definition fields.
- Reuse source projections, storage paths and directory-exclusion rules, and
  avoid unnecessary binding and layer clones.

### Added

- Signed in-app application updates from GitHub Releases for Linux, Windows and
  macOS, with automatic/manual checks and guarded installation/restart.
- An update modal with Install, Skip this version and Install later actions;
  skipped versions persist, and deferred offers remain available in Preferences.
- `cargo build-app` for a locked local release build.
- `cargo build-local` for a separate development build without launching.
- Tag-only release builds for Linux x86_64, Windows x86_64, and macOS Apple
  Silicon/Intel, with version/changelog validation and checksummed archives.
- Focused regression coverage for configuration preservation and error recovery.

[Unreleased]: https://github.com/ctrl-alt-adrian/keyforge/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/ctrl-alt-adrian/keyforge/releases/tag/v0.2.0
