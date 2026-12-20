# Agent instructions

To set dropx up for a user, follow "Setup runbook (for AI agents)" in [README.md](README.md).

When changing code:
- The server is copyparty, run by the `dropx` script (Python standard library only). Keep `dropx --help` and the README tables in step with its options. Do not edit anything in `third_party/`.
- Test the CLI with `DROPX_HOME=/tmp/x` and `--port` so a server you already run is left alone.
- The idle shutdown must count slow uploads and long downloads, and must not count the app's polling.
- `android/` is plain Java with no libraries. Check with `./gradlew :app:assembleRelease :app:lintRelease --no-daemon`.
- The app uses copyparty's up2k upload protocol, `?ls` listings, `Range` downloads and the `PW` header. Test changes against the bundled server; an emulator reaches the Mac at `10.0.2.2:3923`.
