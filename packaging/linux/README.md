# Linux packaging resources

The desktop entry uses the application's existing `dev.keyforge.Keyforge`
window ID. The SVG uses the K mark and colors already shown in Keyforge's toolbar.
AppRun starts the embedded executable using linuxdeploy's relative ELF library
paths; it does not rewrite the user's library-search environment.

`AppImage-runtime-LICENSE.txt` is copied unchanged from
https://github.com/AppImage/type2-runtime/blob/20251108/LICENSE and accompanies
the pinned runtime embedded in each AppImage. It includes the runtime's
third-party attributions. Packaging tool/runtime versions and SHA-256 values
are pinned in `scripts/package_linux.py`.
