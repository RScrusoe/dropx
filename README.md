# dropx

Fast file transfer, both ways, between a Mac and an Android phone on the same Wi-Fi. Transfers keep running when the app is minimized or the screen is off, which mobile Chrome does not do reliably.

- **Mac:** [copyparty](https://github.com/9001/copyparty), unmodified, bundled here and started by `start.sh`.
- **Android:** a ~50 KB app with no libraries that speaks copyparty's own protocol: parallel, chunked, hash-verified and resumable uploads, and parallel resumable downloads.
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
nohup ~/dropx/start.sh > ~/dropx/server.log 2>&1 &
sleep 8 && cat ~/dropx/server.log
```

The log lists addresses such as `http://192.168.1.5:3923/`. The one marked `en0` is normally the Wi-Fi one. It serves `~/Downloads/dropx`.

Verify with `curl -s 'http://127.0.0.1:3923/?ls'`, which returns JSON with `dirs` and `files`.

**Tell the user the address from the log, always**, even though the app normally finds the Mac by itself.

To share a different folder: `~/dropx/start.sh /path/to/folder`.

#### On a shared or public network, use a password

Start copyparty directly instead of `start.sh`, and give the user the password:

```bash
mkdir -p ~/Downloads/dropx
nohup python3 ~/dropx/third_party/copyparty/copyparty-sfx.py -p 3923 \
  -a me:CHOOSE-A-PASSWORD -v "$HOME/Downloads/dropx::rw,me" \
  -e2dsa -z --name dropx > ~/dropx/server.log 2>&1 &
```

`curl` calls then need `-H 'PW: <password>'`.

### 4. Install the app (user action)

Tell the user:

> 1. On your phone, open this link: https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk
> 2. Open the downloaded file. If Android asks, allow your browser to install unknown apps. If Play Protect warns about an unknown developer, choose to install anyway.
> 3. Connect the phone to the same Wi-Fi as the Mac, then open **dropx** and allow notifications.
> 4. Wait a few seconds for the line at the top to say **Connected**. If it does not, tap that line, type the address I gave you (and the password, if any) and tap **Connect**.

Alternative, only if `adb` is installed and the phone has USB debugging on:

```bash
curl -fLO https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk
adb install -r dropx.apk
```

Android 10 or newer is required.

### 5. Confirm both directions

Phone to Mac: ask the user to share a photo to **dropx** from their gallery, then check:

```bash
ls -l ~/Downloads/dropx
```

Mac to phone: copy any file into `~/Downloads/dropx`, then ask the user to open the **On Mac** tab and tap the file. It lands in the phone's `Downloads` folder.

### 6. Tell the user how to stop it

```bash
pkill -f copyparty-sfx.py
```

### Troubleshooting

| Symptom | Fix |
|---|---|
| App keeps looking for the Mac | Tap the top line and type the address from the log. Office, hotel and guest Wi-Fi often block discovery. |
| "Can't reach" after typing the address | Check both devices are on the same Wi-Fi. Allow Python in System Settings → Network → Firewall. Open `http://<address>` in the phone's browser to test. |
| Still unreachable | Turn off the VPN on the phone and Mac. Some Wi-Fi networks isolate devices from each other; use a home network or the phone's hotspot. |
| `port 3923 is busy` or `Address already in use` | A server is already running. Run `pkill -f copyparty-sfx.py` and start again. |
| "Wrong password" | The password in the app does not match the one given to `-a me:...`. |
| Slow transfers | Keep the app on screen for a large transfer, use 5 GHz Wi-Fi, and stay near the router. |
| Install fails over an older copy | The APK was signed with a different key. Uninstall dropx, then install again. |

## Manual use

```bash
./start.sh                   # shares ~/Downloads/dropx on port 3923
./start.sh ~/Desktop/share   # shares another folder
```

Extra arguments after the folder are passed to copyparty.

- **Phone to Mac:** tap **Send files**, or **Share → dropx** from any app. Each file shows its progress, speed and state in the **Transfers** tab, and can be cancelled or retried.
- **Mac to phone:** put files in the shared folder, open **On Mac**, then tap a file or **Download all**.
- **Interruptions:** transfers retry and resume after a Wi-Fi drop or a server restart.
- **Addresses:** the app finds the Mac through mDNS. You can also type the address, and recent ones are remembered.
- **Browser:** open the address on any device to use copyparty's web interface.

## Build from source

Needs JDK 17 and the Android SDK (platform 35). Set `ANDROID_HOME`, then:

```bash
cd android
./gradlew :app:assembleRelease --no-daemon --console=plain
# app/build/outputs/apk/release/app-release.apk
```

The release APK is signed with the builder's local debug key, so a self-built APK cannot update the downloaded one without uninstalling first.

## Security

Plain HTTP with no encryption, intended for a trusted home network. With `start.sh`, anyone on the network can read and add files in the shared folder; use a password (above) if that matters.

## Credits

All the server-side work is done by **[copyparty](https://github.com/9001/copyparty)** by ed (`9001`), MIT licensed. An unmodified copy of v1.20.29 is bundled in [third_party/copyparty](third_party/copyparty) with its license. The app's upload protocol (up2k) is copyparty's design. dropx is not affiliated with the copyparty project.

## License

[MIT](LICENSE). Bundled third-party files keep their own licenses.
