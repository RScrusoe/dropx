# dropx

Fast file transfer, both ways, between a Mac and an Android phone on the same Wi-Fi. Transfers keep running when the app is minimized or the screen is off, which mobile Chrome does not do reliably.

- **Mac:** one command, `dropx`, that runs a bundled, unmodified [copyparty](https://github.com/9001/copyparty).
- **Android:** a small app with no libraries that speaks copyparty's own protocol: parallel, chunked, hash-verified and resumable uploads, and parallel resumable downloads.
- **APK download:** https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk

```bash
git clone https://github.com/RScrusoe/dropx.git ~/dropx
~/dropx/dropx start            # shares ~/Downloads/dropx and prints the address
```

Install the APK on the phone, open it, and it finds the Mac.

## Mac desktop app (Rust)

A native macOS app and the same `dropx` command, written in Rust on the Rune UI framework, live in [desktop/](desktop/). copyparty and the APK are embedded in the binary, so it is standalone apart from `python3` (copyparty runs on it).

```bash
cd desktop
./scripts/bootstrap.sh   # first time: checks tools, prepares Rune, builds release
./scripts/run.sh         # build and open the app
./scripts/install.sh     # install to ~/.local/bin (+ --app for Dropx.app)
```

`./target/release/dropx` opens the app, and `dropx start|stop|status|send|clip|qr|history|...` works in a terminal. The Python `dropx` script below still works too; see [desktop/README.md](desktop/README.md) for the full runbook (build, install, package, CLI, troubleshooting).

## Mac commands

`dropx` is a single Python file with no packages to install. `dropx --help` and `dropx <command> --help` describe everything below.

| Command | What it does |
|---|---|
| `dropx start [folder]` | Share a folder, in the background. Restarts the server if one is running. |
| `dropx stop [--port PORT]` | Stop sharing. |
| `dropx status [--json]` | Running or not, address, folder. Exit code 0 if running, 1 if not. |
| `dropx logs [-f] [-n LINES]` | Server log, including upload progress. |
| `dropx send FILE...` | Copy files or folders into the shared folder, for the phone to download. Never overwrites. |
| `dropx send --clipboard` | Put the Mac's clipboard in the shared folder as a text file. |
| `dropx clip` | Copy the newest text the phone sent to the Mac's clipboard. |
| `dropx open` | Open the shared folder in Finder. |
| `dropx apk [--install]` | Show the APK link, or download and install it over USB with `adb`. |
| `dropx install` | Link `dropx` into `~/.local/bin` so it runs from anywhere. |

### Options of `dropx start`

| Option | Default | Meaning |
|---|---|---|
| `folder` | the last one used, else `~/Downloads/dropx` | Folder to share. Created if missing. The app shows its path in the **On Mac** tab. |
| `--password PASSWORD` | none | Require a password to see, add or fetch files. `DROPX_PASSWORD` works too and keeps the password out of the `dropx` command's arguments (copyparty's own process still shows it). |
| `--idle MINUTES` | `10` | Stop the server after this long without a transfer. `0` never stops it. |
| `--port PORT` | `3923` | Port to listen on. The app looks for 3923 when searching. |
| `--foreground` | off | Stay in the terminal and show the log. Ctrl+C stops it. |
| `-- ARGS...` | none | Everything after `--` is passed to copyparty. |

```bash
dropx start ~/Movies --idle 30
DROPX_PASSWORD='choose-one' dropx start
```

`./start.sh [folder]` is the same as `dropx start --foreground [folder]`.

The Mac keeps its settings and log in `~/.dropx` (change with `DROPX_HOME`). The password is not saved.

### Idle shutdown

A running file server is an open door, so it closes itself. After 10 minutes (`--idle`) without an upload or download, the server stops and macOS shows a notification. Having the app open and browsing folders does not keep it alive. A transfer in progress does, however long it takes. While the server runs, the Mac is kept from idle sleep (not with `--idle 0`).

Run `dropx start` again when you need it. Unfinished transfers on the phone resume.

## The app

The top of the screen shows **Connected**, **Not connected** or **Password needed**, with a button to retry, connect or change the Mac.

- **Connect:** the app finds the Mac by itself. If it cannot, tap **Connect**, then **Find my Mac automatically**, or type the address that `dropx start` printed, and the password if you set one. Recent addresses are remembered.
- **Disconnect:** in the Connect sheet, **Disconnect** stops talking to the Mac until you connect again or send a file; **Disconnect and stop the Mac server** also shuts the server down.
- **Phone to Mac:** tap **Send files** or **Send clipboard**, or use **Share → dropx** in any app (photos, files, links, text).
- **Mac to phone:** open **On Mac** and tap a file. Tap folders to go into them. **Download all** takes the whole folder, subfolders included.
- **Multi-select:** long-press a file or folder, or tap **Select**, then download the selection.
- **Find files:** search the current folder, and sort by newest, name or size.
- **Transfers:** progress, speed and time left for each file, with cancel and retry. Tap a finished download to open it; long-press to share it.
- **Priority:** the oldest file gets most of the connection and the files closest to done share the rest, so adding files does not stall the one already moving. Tap a running or waiting file (or its **⇅**) to change it: **First** goes before everything else, **Last** waits until nothing else needs the connection. A change takes effect within a few seconds, even mid-transfer.
- **Downloads** land in the phone's `Downloads` folder, keeping the Mac's folder structure. A ✓ marks files you already have.
- **Interruptions:** transfers retry and resume after a Wi-Fi drop or a server restart.

Any browser can also open the address, which shows copyparty's web interface.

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

### 3. Start the server

Ask the user which folder to share if they have not said. The default is `~/Downloads/dropx`.

```bash
~/dropx/dropx start                 # or: ~/dropx/dropx start /path/to/folder
~/dropx/dropx status --json
```

`start` returns as soon as the server is listening. `status --json` gives `running`, `address` and `folder`. **Always tell the user the address**, even though the app normally finds the Mac by itself. Also tell them it stops after 10 idle minutes.

On a shared, office or public network, set a password and tell the user what it is:

```bash
DROPX_PASSWORD='choose-one' ~/dropx/dropx start
```

Verify with `curl -s 'http://127.0.0.1:3923/?ls'`, which returns JSON with `dirs` and `files` (add `-H 'PW: <password>'` if you set one).

### 4. Install the app (user action)

Tell the user:

> 1. On your phone, open this link: https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk
> 2. Open the downloaded file. If Android asks, allow your browser to install unknown apps. If Play Protect warns about an unknown developer, choose to install anyway.
> 3. Connect the phone to the same Wi-Fi as the Mac, then open **dropx** and allow notifications.
> 4. Wait a few seconds for the top to say **Connected**. If it does not, tap **Connect**, type the address I gave you (and the password, if any) and tap **Connect**.

If `adb` is installed and the phone has USB debugging on, `~/dropx/dropx apk --install` does steps 1 and 2. Android 10 or newer is required.

### 5. Confirm both directions

Phone to Mac: ask the user to share a photo to **dropx** from their gallery, then list the shared folder (`folder` in `status --json`).

Mac to phone: run `~/dropx/dropx send /path/to/a/file`, then ask the user to open the **On Mac** tab and tap it.

### 6. Tell the user how to stop it

`~/dropx/dropx stop`, or leave it: it stops by itself when idle. Offer `~/dropx/dropx install` so they can type just `dropx`.

## Troubleshooting

| Symptom | Fix |
|---|---|
| App says Not connected | The server may have stopped when idle. Run `dropx status`, then `dropx start`. |
| App keeps looking for the Mac | Tap **Connect** and type the address. Office, hotel and guest Wi-Fi often block discovery. |
| Still unreachable | Same Wi-Fi on both? Allow Python in System Settings → Network → Firewall. Turn off VPNs. Some networks isolate devices; use a home network or the phone's hotspot. |
| `port 3923 is used by another program` | `dropx start --port 3924`, then type the address in the app. |
| Password needed / Wrong password | Tap **Connect** and enter the password given to `dropx start`. |
| Server did not start | `dropx logs` |
| Slow transfers | Use 5 GHz Wi-Fi and stay near the router. |
| Install fails over an older copy | The APK was signed with a different key. Uninstall dropx, then install again. |

## Build from source

Needs JDK 17 and the Android SDK (platform 35). Set `ANDROID_HOME`, then:

```bash
cd android
./gradlew :app:assembleRelease --no-daemon --console=plain
# app/build/outputs/apk/release/app-release.apk
```

The release APK is signed with the builder's local debug key, so a self-built APK cannot update the downloaded one without uninstalling first.

## Security

Plain HTTP with no encryption, meant for a trusted home network. Without a password, anyone on the network can read and add files in the shared folder while the server runs. Use `--password` if that matters, and do not share your home folder. A password is sent unencrypted too, and is visible in the Mac's process list.

## Credits

All the server-side work is done by **[copyparty](https://github.com/9001/copyparty)** by ed (`9001`), MIT licensed. An unmodified copy of v1.20.29 is bundled in [third_party/copyparty](third_party/copyparty) with its license. The app's upload protocol (up2k) is copyparty's design. dropx is not affiliated with the copyparty project.

## License

[MIT](LICENSE). Bundled third-party files keep their own licenses.
