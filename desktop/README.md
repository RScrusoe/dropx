# dropx desktop (macOS, Rust)

The native Mac app and CLI for dropx, written in Rust on the [Rune](https://github.com/anomalyco/rune) UI framework. It shares folders over Wi-Fi with the dropx Android app (or any browser), sends files both ways, and syncs text between the two clipboards.

One binary does both jobs: `dropx` with no arguments opens the app, and `dropx <command>` works in a terminal. copyparty and the Android APK are embedded at compile time, so a built binary needs no repo files at runtime (it still needs `python3`, because copyparty runs on it).

## Quick start

From `desktop/`:

```bash
./scripts/run.sh                    # prepare Rune, build debug, open the app
./scripts/bootstrap.sh              # release build
./scripts/install.sh --app --icon assets/Dropx.icns   # ~/.local/bin/dropx-app + Dropx.app
./scripts/package.sh                # dist/dropx-1.0.0-macos-arm64.tar.gz
```

The first build compiles Rune and takes several minutes; later builds are incremental.

Shared folders start at `~/Downloads/dropx`. Add more in the app with **Add folder**, or pass them to the CLI:

```bash
./target/release/dropx start ~/Movies ~/Documents/scans
./target/release/dropx status --json
```

## Requirements

- macOS 13 or newer (Apple Silicon or Intel)
- Xcode command line tools (`clang`, `python3`)
- Rust 1.85+ ([rustup](https://rustup.rs)) for edition 2024

Rune is not committed. `scripts/prepare-rune.sh` clones it into `desktop/rune/` at the pinned revision `f73f72cdc563534e4f7de9f5a79bed007ac42384` and is safe to rerun; `bootstrap.sh` and `run.sh` call it for you.

## The app

The window is a header (server pill, address, Copy / QR / Open / Stop), a sidebar (Files, History, Clipboard, Settings, shared folders, server card with idle countdown), and a main pane.

- **Share:** one click starts the bundled copyparty. The header shows the address your phone should use; **Copy** puts it on the clipboard and **QR** shows a scannable code.
- **Files:** the shared folders are browsable on the Mac too. Drop files on the zone to put them in the shared folder for the phone. Rows can be opened, revealed in Finder, moved to Trash, multi-selected, searched and sorted. Drag a row out to Finder or another app.
- **History:** every sent and received item, with open/reveal and a clear button. Incoming files are noticed while the server runs.
- **Clipboard:** paste text or a link for the phone, or copy the newest text the phone sent. Links get an **Open link** button, and the last eight texts the phone sent stay listed with **Copy** each.

Clipboard text is an asset, not a file in your shared folders: the Mac publishes entries under `~/.dropx/info/clip/` (`index.json` plus one text file each), served read-only at `/.dropx/clip/`; the phone puts text for the Mac under `~/.dropx/ctl/clip/`, served writable at `/.dropx-ctl/clip/`. Nothing appears in a folder listing.
- **Settings:** port, idle minutes, an optional password for this run, dark/light theme, saving the APK, and opening the web UI.
- **Idle shutdown:** after 10 idle minutes the server stops (0 minutes disables it). The sidebar counts down; transfers extend it.

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| ⌘R | Refresh status, files and history |
| ⌘S | Start or stop sharing |
| ⌘K | Show the QR code |
| ⌘D | Switch dark/light |
| ⌘F | Go to Files and clear the search |
| ⌘A | Select every file in the folder |
| ⌘C | Copy the address, or the selected paths |
| ⌘O | Open the current folder in Finder |
| ⌘, | Settings |
| ⌘Q | Quit |
| Delete | Move the selection to Trash (in select mode) |
| Esc | Close the QR sheet, or leave select mode |

## CLI

`dropx --help` and `dropx <command> --help` describe everything.

| Command | What it does |
|---|---|
| `dropx` | Open the app window. |
| `dropx start [FOLDER...]` | Share folders in the background; prints the address and a QR code. |
| `dropx serve [FOLDER...]` | Same, in the foreground (`Ctrl+C` stops). `_serve` is its hidden form, used by `start`. |
| `dropx stop [--port N]` | Stop sharing. |
| `dropx status [--json]` | Running or not, address, folders. Exit code 1 when not running. |
| `dropx logs [-f] [-n N]` | Server log, including transfer progress. |
| `dropx send FILE...` | Copy files or folders into the shared folder. |
| `dropx clip` | Copy the newest text the phone sent to the Mac clipboard. |
| `dropx history [--clear]` | List or clear transfers. |
| `dropx qr` | Print the address as a terminal QR code. |
| `dropx open` | Open the shared folder in Finder. |
| `dropx web` | Open the server in the browser. |
| `dropx apk [--install]` | Show the embedded APK, or install it over USB with `adb`. |
| `dropx install` | Copy this binary to `~/.local/bin/dropx`. |

Options for `start`/`serve`: `--port N` (default 3923), `--idle MINUTES` (default 10, 0 = never), `--password PASSWORD` (also `DROPX_PASSWORD`). Anything after `--` goes to copyparty unchanged, e.g. `dropx start ~/x -- --no-crt`.

### Phone app

Install the APK over the old one: <https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk>. The phone app finds the Mac on the same Wi-Fi (copyparty announces itself with zeroconf); if not, type the address shown by the app or CLI. Any browser can also open the address and use copyparty's web UI.

## Where data lives

Everything is under `~/.dropx` (override with `DROPX_HOME`), mode 700:

| Path | What it holds |
|---|---|
| `config.json` | Shared folders, port, idle minutes, theme. |
| `server.json` | The running server: pid, port, folders, password flag, start time. |
| `server.log` | copyparty output, including upload progress. |
| `history.jsonl` | Sent/received items (capped at about 2000). |
| `hist/` | copyparty's own index, deliberately outside the shared folder. |
| `runtime/` | copyparty and the APK extracted from the binary. |
| `sent.json` | Clipboard files older versions sent into a shared folder, so they are not read back as incoming. |
| `info/clip/` | Clipboard entries for the phone: `index.json` and one text file each. |
| `ctl/clip/` | Clipboard entries from the phone, newest first. |
| `info/`, `ctl/` | Folder info for the phone and the phone's stop request. |

The shared folders themselves are wherever you point them. Passwords are kept only for the running server and are never written to disk.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `cargo build` fails on a missing path under `../rune` or `../vendor` | Run `scripts/prepare-rune.sh`; if `desktop/rune` is broken, delete it and rerun. |
| First build takes many minutes | Rune is compiled from source. Later builds are incremental. |
| `cargo fmt` touches files in `rune/` | Never format Rune. Use `cargo fmt -p dropx -p dropx-core`. |
| The server does not start | `dropx logs`; make sure `python3` exists and the port is free. |
| Port 3923 is used | `--port 3924`, then type that address in the phone app. |
| Phone cannot connect | Same Wi-Fi? Allow the app and `python3` in System Settings → Network → Firewall. Turn off VPNs. Guest/office networks often isolate devices; type the address instead of relying on discovery. |
| Stopped by itself | The idle shutdown after 10 minutes. Start sharing again, or use `--idle 0`. |
| macOS refuses the downloaded binary | `xattr -d com.apple.quarantine dropx`, or right-click → Open. |
| `dropx` still runs the Python script after install | `~/.local/bin` is not first on `PATH`; check `which -a dropx`. |

## Architecture

```
desktop/
├── Cargo.toml              workspace: app + crates/*, excludes rune and vendor
├── app/                    Rune UI and CLI, binary `dropx`
│   └── src/                main.rs, cli.rs, state.rs, views.rs, theme.rs, e2e.rs
├── crates/dropx-core/      everything without a UI
│   └── src/                config, server, history, clipboard, qr, net, fsops, runtime
├── rune/                   pinned Rune checkout, gitignored (prepared, not vendored)
├── vendor/                 Cargo.toml shims that point into rune/ (do not edit)
└── scripts/                prepare-rune, bootstrap, run, install, package
```

- **Rune is prepared, not vendored.** `scripts/prepare-rune.sh` clones it into `rune/`; `vendor/` only holds manifests that point Cargo at those sources. Never edit either by hand.
- `dropx-core` owns the server lifecycle, `~/.dropx` config and state, transfers and the embedded runtime files. It does not depend on Rune or on `app`.
- `app` depends on `dropx-core`. Views are pure; `state.rs` is the single place actions turn into IO.
- `runtime.rs` embeds copyparty and the APK with `include_bytes!`; `python3` is the only runtime dependency.

## Testing

Run from `desktop/`:

```bash
cargo test                                            # whole workspace
cargo test -p dropx-core                              # core (39 tests, 1 ignored real-server test)
cargo test -p dropx                                   # app: unit + headless e2e (11 tests)
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt -p dropx -p dropx-core -- --check
sh -n scripts/*.sh
```

The app's e2e tests drive the real view headlessly with key presses, clicks and file drops (`app/src/e2e.rs`), in temp directories. Tests never touch the real `~/.dropx` and never bind port 3923. A real-server integration test for the core is `#[ignore]`d by default: `cargo test -p dropx-core -- --ignored`.

Headless snapshots of any screen are useful for checking layout:

```bash
./target/debug/dropx --scene settings --snap /tmp/settings.png --tree /tmp/settings.json
```

Scenes: `history`, `clipboard`, `settings`, `qr`, `select` (plus the default Files screen).
