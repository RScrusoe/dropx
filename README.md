# dropx

Send files between a Mac and an Android phone on the same Wi-Fi. Uploads keep running when the app is minimized or the screen is off, which mobile Chrome does not do reliably.

- **Mac:** `server/dropx.py`, one Python file, standard library only.
- **Android:** a 32 KB app with no libraries.
- **APK download:** https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk

## Setup runbook (for AI agents)

You are setting this up for a user who has a Mac and an Android phone. Run the Mac steps yourself. The phone steps need the user, so tell them exactly what to do. Do the steps in order and check each result.

### 1. Check the Mac

```bash
python3 --version   # any Python 3.8 or newer
```

If missing, ask the user before installing it (for example `xcode-select --install`). No pip packages are needed.

### 2. Get the code

```bash
git clone https://github.com/RScrusoe/dropx.git ~/dropx
```

If `~/dropx` already exists, run `git -C ~/dropx pull` instead.

### 3. Start the server in the background

```bash
nohup python3 ~/dropx/server/dropx.py > ~/dropx/server.log 2>&1 &
sleep 2 && cat ~/dropx/server.log
```

Expected output:

```
The app finds this Mac automatically. If it does not, type this in the app:
    192.168.1.5:8765
Folder: /Users/<name>/Downloads/dropx
```

Verify with `curl -s http://127.0.0.1:8765/api/ls`, which returns a JSON array.

**Tell the user the address from the log, always**, even though the app normally finds the Mac by itself.

On a shared or public network, add `--key <random secret>` to the command and give the user the secret. Every `curl` call then needs `-H 'X-Key: <secret>'`.

### 4. Install the app (user action)

Tell the user:

> 1. On your phone, open this link: https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk
> 2. Open the downloaded file. If Android asks, allow your browser to install unknown apps. If Play Protect warns about an unknown developer, choose to install anyway.
> 3. Connect the phone to the same Wi-Fi as the Mac, then open **Dropx** and allow notifications.
> 4. Wait a few seconds. The address fills in by itself. If it does not, type the address I gave you and tap **Save**.

Alternative, only if `adb` is installed and the phone has USB debugging on:

```bash
curl -fLO https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk
adb install -r dropx.apk
```

Android 10 or newer is required.

### 5. Confirm it works

Ask the user to share a photo to **Dropx** from their gallery, then check:

```bash
ls -l ~/Downloads/dropx
```

For the other direction, copy any file into `~/Downloads/dropx` and ask the user to tap **Refresh** and then tap the file. It lands in the phone's `Downloads` folder.

### 6. Tell the user how to stop it

```bash
pkill -f dropx.py
```

### Troubleshooting

| Symptom | Fix |
|---|---|
| App says "Mac not found automatically" | Type the address from the log. Office, hotel and guest Wi-Fi often block discovery. |
| App says "offline" after typing the address | Check both devices are on the same Wi-Fi. Allow Python in System Settings → Network → Firewall. Open `http://<address>` in the phone's browser to test. |
| Still unreachable | Turn off the VPN on the phone and Mac. Some Wi-Fi networks isolate devices from each other; use a home network or the phone's hotspot. |
| `Address already in use` | A server is already running. Run `pkill -f dropx.py`, or add `--port 8766` and include the port in the app. |
| HTTP 401 | The key in the app does not match `--key`. |
| Install fails over an older copy | The APK was signed with a different key. Uninstall Dropx, then install again. |

## Manual use

```bash
python3 server/dropx.py                      # serves ~/Downloads/dropx on port 8765
python3 server/dropx.py --dir ~/Desktop/x --key mysecret
```

- **Phone to Mac:** tap **Send files**, or **Share → Dropx** from any app. The notification shows progress and has a Cancel button. Uploads resume after a Wi-Fi drop.
- **Mac to phone:** put files in the served folder, tap **Refresh**, then tap a file.
- **Addresses:** the app finds the Mac through Bonjour each time it opens. You can also type the address, and the last 5 appear as buttons.
- **Browser:** open the address on any device to list and download files.

## Build from source

Needs JDK 17 and the Android SDK (platform 35). Set `ANDROID_HOME`, then:

```bash
cd android
./gradlew :app:assembleRelease --no-daemon --console=plain
# app/build/outputs/apk/release/app-release.apk
```

The release APK is signed with the builder's local debug key, so a self-built APK cannot update the downloaded one without uninstalling first.

## Security

Plain HTTP with no encryption, intended for a trusted home network. Without `--key`, anyone on the network can read and add files in the served folder.

## Credits

dropx is inspired by **[copyparty](https://github.com/9001/copyparty)** by ed (`9001`), a far more capable file server. `server/dropx.py` and the app are a separate, much smaller implementation. An unmodified copy of copyparty (MIT) is bundled in [third_party/copyparty](third_party/copyparty) as an optional browser-based server. The dropx app does not work with it.

## License

[MIT](LICENSE). Bundled third-party files keep their own licenses.
