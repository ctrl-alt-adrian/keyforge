# Keyforge

[![Version](https://img.shields.io/badge/version-v0.2.1-blue)](CHANGELOG.md)
[![Release builds](https://github.com/ctrl-alt-adrian/keyforge/actions/workflows/release.yml/badge.svg)](https://github.com/ctrl-alt-adrian/keyforge/actions/workflows/release.yml)

A desktop editor for [ZMK](https://zmk.dev/) keymaps, with local firmware builds.

<img width="1536" height="1095" alt="image" src="https://github.com/user-attachments/assets/5c9d11e7-2b4f-4ea3-a235-3dfd5702b3bd" />

## Motivation

Why does Keyforge exist? I wanted a fast, intuitive, and local way to edit and manage my keyboard layouts.

I wanted a dedicated tool that made configuring my keyboards as straightforward as possible, without having to navigate unnecessarily complicated workflows. I've already taken the time to build my keyboards and create my layouts. I want to make the changes I need and move on with my life.

While Keyforge initially focuses on ZMK-powered keyboards, the long-term vision is to create a unified configuration experience for mechanical keyboards across different firmware ecosystems, built around a workflow that makes sense regardless of the keyboard being used.

## Quick Start

### 1. Download Keyforge

Download the latest version from [GitHub Releases](https://github.com/ctrl-alt-adrian/keyforge/releases/latest).

| Platform | Available packages |
|---|---|
| Linux (x86-64) | AppImage, `.deb`, `.rpm`, portable `.tar.gz` |
| Windows (x86-64) | `.zip` |
| macOS (Apple Silicon and Intel) | `.zip` |

Install the package or extract the archive for your platform and launch Keyforge. On Linux, see [Installation notes](#installation-notes) for system requirements and package commands.

You do not need Rust, Docker, Podman, or a GitHub account to edit an existing local keymap using a release build.

### 2. Open your configuration

Open an existing local `.keymap` file or a folder containing one keymap. Alternatively, use **Connect GitHub** to open a configuration from a repository after installing and authenticating with the [GitHub CLI](https://cli.github.com/). See [Open a GitHub configuration](#open-a-github-configuration).

### 3. Edit your keymap

Select a layer, click a key, and choose its behavior and parameters. You can also edit combos, macros, and custom behaviors.

### 4. Save and build

Choose **Save file** to save locally without building. For a configuration opened from GitHub, use **Save copy…** or **Save to GitHub**.

To build firmware locally, install [Docker](https://www.docker.com/) or [Podman](https://podman.io/) and ensure it is available to your user. Your ZMK configuration must include `build.yaml` and either `config/west.yml` or a root `west.yml`.

Choose **Save and build**. Once the build succeeds, export the firmware from **Artifacts** and flash it to your keyboard manually.

**Compatibility:** Corne 42 is currently the only supported keyboard layout. Windows and macOS release packages are available, but see [Supported keyboards and current limits](#supported-keyboards-and-current-limits) for runtime verification status.

## Features

### Editing

- Edit keys and layers on a keyboard layout.
- Search ZMK behaviors and keycodes, including names and descriptions.
- Edit separate hold/tap parameters and combine left/right modifiers.
- Assign custom behaviors and macros from your configuration, or edit a binding expression directly.
- Add and edit combos and macros.
- Create hold-tap, tap-dance and mod-morph behaviors.
- Edit conditional layers and existing encoder bindings.
- Undo changes and check for errors before saving.

### Files and builds

- Open local keymaps or load a configuration from GitHub.
- Save a local copy of a GitHub configuration.
- Build firmware with Docker or Podman.
- View compiler output, errors and warnings in the app.
- Save changes back to GitHub explicitly.
- Reopen the last saved keymap when the app starts.
- Check for application updates and install signed releases from within Keyforge.

## Installation notes

Linux release packages target x86-64 GNU/Linux with glibc 2.35 or newer, a working Vulkan driver, and the desktop's XKB library. A package format alone does not guarantee compatibility with every distribution or version.

Download the appropriate package from [GitHub Releases](https://github.com/ctrl-alt-adrian/keyforge/releases/latest).

| Format | Install or run |
|---|---|
| Debian/Ubuntu | `sudo apt install ./Keyforge_X.Y.Z_amd64.deb` |
| Fedora | `sudo dnf install ./Keyforge-X.Y.Z-1.x86_64.rpm` |
| AppImage | Make `Keyforge_X.Y.Z_amd64.AppImage` executable, then launch it. |
| Portable Linux archive | Extract the `.tar.gz` archive and launch the executable. |

Replace `X.Y.Z` with the downloaded release version. AppImage supports in-app updates; Debian and RPM installations remain managed by the system package manager. See [Linux packaging and installation](docs/linux-packaging.md) for packaging details.

Windows and macOS releases are distributed as ZIP archives. Extract the archive before launching the application. Windows Authenticode signing and Apple notarization are not currently configured.

## Usage

### Open a local keymap

Open a `.keymap` file or a folder containing one keymap. When running from source, you can also pass the file when starting Keyforge:

```sh
cargo app --release -- --open /path/to/zmk-config/config/corne.keymap
```

### Open a GitHub configuration

Install the [GitHub CLI](https://cli.github.com/) and sign in:

```sh
gh auth login --web
```

Choose **Connect GitHub**, select your configuration repository, branch and keymap, then click **Open keymap**.

### Edit your keymap

Select a layer, click a key and choose its behavior. Expand an action to search its keycode or layer. Modifiers appear for the keycode being edited. Valid changes stage immediately and participate in undo/redo.

Custom behaviors defined in the loaded keymap appear alongside the built-in behaviors. Expand **Binding expression** to inspect, copy or edit ZMK directly. Invalid drafts stay in the editor until corrected or explicitly discarded. Features such as mouse movement or lighting also need support enabled in your firmware configuration.

Combos, macros, behaviors, conditional layers and encoders reuse the same contextual editing controls. Shared behavior definitions own their timing and child behaviors; each key assignment owns its arguments.

### Save your changes

Use **Save file** under **Open configuration** to save without building.

For a configuration opened from GitHub, **Save copy…** creates a local copy. Use **Save to GitHub** if you want to write changes back to the repository.

Set **Preferences → Local keymap save directory** to choose where local configuration copies are saved. Changing the directory takes effect on the next local save.

### Build firmware

Install Docker or Podman and make sure your user can run it. Your configuration needs a `build.yaml` and either `config/west.yml` or a root `west.yml`.

Click **Save and build**. If you opened the configuration from GitHub, Keyforge offers to make a local copy first. It also asks before downloading a missing build image.

Compiler output appears under **Output**, with errors and warnings under **Problems**. Successful firmware appears under **Artifacts**, grouped by build and target, with export and folder controls. Previous successes remain distinguishable from the latest build. Later builds reuse cached dependencies and build files.

### Update Keyforge

Release builds check GitHub Releases at startup and every 12 hours. In-app installation is intended for supported writable installations; Debian and RPM packages are managed by the system package manager. When a newer
stable version is available, a modal offers **Install**, **Skip this version**
or **Install later**. You can also check under **Preferences → Application updates**.

Installation verifies the signed package and its application version before
replacing the app and restarting. Save your edits or explicitly discard them
when prompted; running firmware builds must finish or be cancelled first.
Updates need a writable installation folder. Development builds support manual
checks but do not replace themselves.

## Supported keyboards and current limits

Keyforge is still in development.

- Corne 42 is the only supported keyboard layout.
- Linux with Wayland has been exercised. Release packages are also available for macOS and Windows, but runtime compatibility on those platforms has not been confirmed in the current project documentation.
- Keymaps that need C preprocessing or expansion across multiple files aren't supported yet.
- Flashing firmware isn't included.

## Building from source

Install [Rust](https://rustup.rs/) and the native build dependencies for your system. On Linux, you'll need a C/C++ toolchain, pkg-config, Wayland/X11, xkbcommon, Fontconfig/FreeType, OpenSSL and Vulkan support.

```sh
git clone https://github.com/ctrl-alt-adrian/keyforge.git
cd keyforge
cargo app --release
```

The first run takes longer because Cargo has to compile the app and its dependencies.

### Development builds

Build a development executable without launching it:

```sh
cargo build-local
```

The executable is `frontends/gpui/target/debug/keyforge-gpui` (`.exe` on Windows).
Use `cargo app` to run it. For an optimized build, use `cargo build-app`, then
`cargo app --release` to run it. Both build commands use the checked-in lockfile.

### Release and deployment

See the [build and release instructions](docs/releasing.md) for native
prerequisites, packaging and the release checklist. Pushing a matching `vX.Y.Z`
tag for a reviewed commit on `main` triggers Linux, macOS and Windows builds.
The workflow publishes checksummed archives to GitHub Releases after every
platform succeeds. Branch pushes and pull requests do not trigger deployment.

## Contributing

Contributions are welcome. Keyforge is still in development, and feedback from people who use mechanical keyboards and ZMK is useful in shaping the project.

- **Bug reports:** Open an [issue](https://github.com/ctrl-alt-adrian/keyforge/issues) with your Keyforge version, operating system, keyboard, steps to reproduce, expected behavior, and relevant error output. Include a minimal configuration if it helps reproduce the problem, but remove sensitive information.
- **Feature requests:** Describe the problem you are trying to solve and your current workflow. Open an issue before starting substantial changes so we can discuss scope and direction.
- **Pull requests:** Keep changes focused, follow the existing architecture and design conventions, and read [AGENTS.md](AGENTS.md) before making changes. Run the relevant formatting, lint, build, and test checks for code changes, and include verification details and known limitations in the PR description.

By contributing, please respect the project's [license](LICENSE). Keyforge is source-available, not MIT-licensed.

## Inspiration

Keyforge was inspired by [Keymap Editor](https://github.com/nickcoutsos/keymap-editor), created by [Nick Coutsos](https://github.com/nickcoutsos).

## License

Keyforge is free for personal, professional and commercial use under the
[Keyforge Source-Available License 1.0](LICENSE). You may modify and share
free copies, but selling Keyforge or modified versions, charging for access
to them, or bundling them with paid products requires prior written permission.

Copyright (c) 2026 Adrian Thomas.

Previously MIT-licensed versions remain available under their original terms.
Third-party dependencies and vendored code retain their upstream licenses.
Fonts, icons and ZMK keycode data keep their upstream licenses and credits in
[assets](assets/).
