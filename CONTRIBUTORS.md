# Contributors

Thanks to everyone who has contributed to dockyrs.

- **M Ahmad Mujtaba** — creator and maintainer ([@mahmadmujtaba](https://github.com/mahmadmujtaba))

## How to contribute

1. Fork the repository and create a branch from `main`.
2. Follow the project conventions: **2-space indentation** (see `.editorconfig`
   and `rustfmt.toml`), and keep `cargo fmt`, `cargo clippy` and the test suite
   clean.
3. Run the checks before opening a pull request:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets \
     --features "dock-backends/linux-wayland,dock-ui/ui,dock-plugins/wasm"
   cargo test --workspace --features "dock-backends/linux-wayland,dock-ui/ui"
   ```

4. Add an entry under `## [Unreleased]` in `CHANGELOG.md` for user-visible
   changes, and add yourself to this file.
5. Open a pull request describing the change and how it was verified.

### Reporting issues

- Include your OS and session type (e.g. Wayland wlroots, X11, XWayland),
  the output of `dockyrs --version`, and the relevant `doctor`/`--inspect`
  output when applicable.
