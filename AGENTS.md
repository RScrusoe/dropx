# Agent instructions

To set dropx up for a user, follow "Setup runbook (for AI agents)" in [README.md](README.md).

When changing code:
- The server is copyparty, started by `start.sh`. Do not edit anything in `third_party/`.
- `android/` is plain Java with no libraries. Check with `./gradlew :app:assembleRelease :app:lintRelease --no-daemon`.
- The app uses copyparty's up2k upload protocol, `?ls` listings, `Range` downloads and the `PW` header. Test changes against the bundled server; an emulator reaches the Mac at `10.0.2.2:3923`.
