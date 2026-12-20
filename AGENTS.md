# Agent instructions

To set dropx up for a user, follow "Setup runbook (for AI agents)" in [README.md](README.md).

When changing code:
- The server is copyparty, run by the `dropx` script (Python standard library only) or by the Rust app in `desktop/`. Keep `dropx --help` and the README tables in step with its options. Do not edit anything in `third_party/`.
- Test the CLI with `DROPX_HOME=/tmp/x` and `--port` so a server you already run is left alone.
- The idle shutdown must count slow uploads and long downloads, and must not count the app's polling.
- `android/` is plain Java with no libraries. Check with `./gradlew :app:assembleRelease :app:lintRelease --no-daemon`.
- The app uses copyparty's up2k upload protocol, `?ls` listings, `Range` downloads and the `PW` header. Test changes against the bundled server; an emulator reaches the Mac at `10.0.2.2:3923`.

## desktop/ (Rust app)

- Rune is prepared, not vendored: run `desktop/scripts/prepare-rune.sh`. Never edit `rune/` or `vendor/`; `vendor/` only holds `Cargo.toml` shims that point into `rune/`.
- Build through `desktop/scripts/` (`bootstrap.sh`, `run.sh`, `install.sh`, `package.sh`), not with ad-hoc commands or target dirs.
- Test with cargo from `desktop/`: `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt -p dropx -p dropx-core`. Never format `rune/`.
- The Rust binary and the Python `dropx` at the repo root coexist until parity: keep their flags, defaults and the README tables in step.
- `desktop/README.md` is the runbook for building, running, installing and packaging.
