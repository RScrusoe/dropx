# Agent instructions

To set dropx up for a user, follow "Setup runbook (for AI agents)" in [README.md](README.md).

When changing code:
- `server/dropx.py` uses the Python standard library only. Test with `bash server/test.sh`.
- `android/` is plain Java with no libraries. Check with `./gradlew :app:assembleRelease :app:lintRelease --no-daemon`.
- Do not edit anything in `third_party/`.
