# dropx feature checklist

The single list of what the product must do, down to the small stuff. Every item is verified
against a rendered PNG of the screen or a test before it is checked off.

Legend: **[x]** done and verified · **[~]** done, not verified on a real phone · **[ ]** to do · **[!]** known bug

## Mac app: window and shell

- [x] Opens a native window; min size 820×540; standard titled window (no traffic-light overlap)
- [x] Window title follows the server (`dropx · 192.168.0.7:3923`)
- [x] Dark and light appearance (⌘D), readable contrast in both, both checked as PNGs
- [x] No redraw loop when idle (poll only runs while sharing or a toast is up)
- [x] Header: brand, status pill (Sharing / Not sharing), address, Copy, QR, Open, Stop/Share
- [x] Sidebar: Files, History, Clipboard, Settings; shared-folder list; server card with idle countdown
- [x] Footer: folder count, toast, shortcut hints
- [x] Toast is dismissible and fades after a few seconds
- [x] Empty states for every list
- [x] A `?` sheet lists every bound shortcut
- [x] Focus rings are drawn in the app accent, and Tab order was checked by scripted keys
- [ ] Full keyboard navigation (Tab order, focus rings) checked end to end
- [x] Accessibility labels on icon-only controls
- [ ] Window remembers size/position (the framework exposes no window events)

## Mac app: sharing

- [x] Start and stop the bundled copyparty from the header or the server card
- [x] Address shown is the LAN address, not a VPN one
- [x] Copy address to the clipboard
- [x] QR sheet: full URL with scheme and trailing slash, dark-on-light, contiguous modules, quiet zone
- [x] QR sheet closes on Escape and on a click outside it
- [x] Password mode (`-a me:PASSWORD`), anonymous clients see nothing and cannot upload or download
- [x] Idle shutdown after N minutes; transfers keep it alive; app polling does not
- [x] Idle countdown in the sidebar; warns under a minute
- [x] Slow uploads are not killed by the idle timer
- [x] Port setting, with a clear error when the port is taken
- [x] Opening the web UI in the browser
- [ ] Share-once (server stops as soon as the queue is empty)
- [ ] Show connected clients and let the user disconnect them
- [ ] mDNS announcement checked on a phone (copyparty `-z`)

## Mac app: shared folders

- [x] Share one or many folders (copyparty mounts each as a top-level name)
- [x] Add a folder with the native picker
- [x] Switch the browser between shared folders
- [x] Remove a folder (× on the chip, and Settings → Shared folders → Remove)
- [x] Keep at least one folder; say so when the last one is removed
- [x] Restart the running server after adding/removing a folder (copyparty reads volumes at startup)
- [x] Changes are saved to `config.json`
- [x] The folder path is visible in the app
- [x] A folder that disappears or has no permission shows an inline error and Try again
- [ ] Mount names on the phone are readable and stable after a restart

## Mac app: files

- [x] List a folder: dirs first, then files, hidden dotfiles skipped
- [x] Navigate into a folder (double-click), go up
- [x] Search, sort (newest / name / largest)
- [x] Search across every shared folder (bounded to 500 matches, 12 levels)
- [x] Multi-select mode, select all, none
- [x] Copy selected paths, move selection to Trash
- [x] Open / reveal a single item
- [x] Drag files in from Finder; they land in the shared folder
- [x] Drag rows out to Finder
- [x] Human sizes and relative times
- [x] Toast when a file arrives from the phone
- [x] Right-click menu on a row (Open, Reveal, Copy path, Trash, Select)
- [x] Text preview from the right-click menu; images open in the system viewer
- [ ] Long file names truncate instead of pushing the row
- [x] Thousands of files stay smooth (the list is built row by row, only what is on screen)

## Mac app: history

- [x] Records sent and received transfers, newest first
- [x] Direction badge, size, time
- [x] Open / reveal from history
- [x] Clear history
- [x] Deduplicates when syncing the server log
- [x] Empty state
- [x] Right-click menu (Open, Reveal)
- [x] Filter by direction (All / Received / Sent)

## Mac app: clipboard

- [x] Phone → Mac: newest text file, Copy to Mac clipboard, Open link for URLs
- [x] The last eight texts from the phone, each with Copy and Open
- [x] A text file can be sent to the phone clipboard from its menu
- [x] Refresh on demand and while the tab is open
- [x] Files sent by this Mac are not read back as incoming
- [x] Long text is capped in the view
- [x] Mac → phone publishes the text at `/.dropx/clip.txt`; the app copies it to the phone clipboard and offers Open for a link
- [x] Phone → Mac lands in `/.dropx-ctl/clip/` with history, never in a shared folder
- [x] Clipboard traffic is kept out of the transfer history
- [~] The clipboard inbox on a real phone (built, not verified on a device)
- [x] Right-click menu on clipboard items (Copy to Mac, Open link, Check again)

## Mac app: settings

- [x] Port, idle minutes, password for this run, Save
- [x] Restart the server when port/idle changed while running
- [x] Theme switch
- [x] Save the APK, open the web UI
- [!] "Stop the server from the phone" was on the Mac; removed
- [x] "Stop server" hidden when nothing runs
- [x] Labels wrap instead of clipping at narrow widths
- [ ] Show the APK and web links as copyable text

## Quitting and processes

- [x] The GUI's server is owned by its pid; quitting stops copyparty (verified: port closed within ~6 s, no processes left)
- [x] Supervisor signals copyparty's whole process group and escalates to SIGKILL after 5 s
- [x] `dropx stop` also kills a copyparty that ignored SIGTERM
- [ ] Red-button close checked by hand on the installed app

## Phone app (Android)

- [x] Connect automatically, or type address + password
- [x] Header mark is the two-way arrow logo, not a letter
- [x] Adaptive launcher icon (background, foreground, monochrome)
- [x] Left insets are consistent (16dp) and touch targets reach 48dp
- [x] Clipboard from the Mac is a card with history; tapping a row copies it
- [x] Remember recent addresses, disconnect
- [x] Send files, background upload with resume
- [x] Browse the Mac's folders, download files and folders with resume
- [x] Transfer list with progress, cancel, retry
- [x] Share-to-dropx from other apps
- [~] With several shared folders, every mount is listed (the server now restarts on a folder change; needs a phone check)
- [~] Clipboard inbox: text from the Mac is copied to the phone clipboard, with Open for a link (built, not verified on a device)
- [ ] Notification when the Mac sends text
- [ ] QR scan to connect

## CLI and server

- [x] `start`, `serve`, `stop`, `status --json`, `logs -f`, `send`, `clip`, `history`, `qr`, `open`, `web`, `apk`, `install`
- [x] Same binary is the app and the CLI; hidden `_serve` supervisor
- [x] Multiple folders, password, port, idle options
- [x] Standalone binary: copyparty and the APK embedded, only `python3` needed
- [x] Idle supervisor distinguishes transfers from polling
- [x] `history` syncs from the server log
- [x] `-- ARGS` passthrough to copyparty
- [x] Graceful error when the port is taken ("port 4057 is used by another program. Try port 4058.")

## Packaging and docs

- [x] `bootstrap.sh`, `run.sh`, `install.sh --app`, `package.sh`
- [x] Release tarball and raw binary on GitHub, tag `v1`
- [x] Phone APK still served at the stable latest link
- [x] README runbook for people and agents; root README points to it
- [x] 50 tests (39 core + 11 app), clippy clean, fmt clean
- [ ] A fresh-clone build checked on a clean machine
- [x] The app bundle has a real icon (`assets/Dropx.icns`)

## How a screen is checked

```bash
cd desktop
./target/debug/dropx --scene settings --snap /tmp/settings.png --tree /tmp/settings.json
```

Then read the PNG, scan it for clipping, overflow, contrast, spacing and wrong states, and fix
before moving on. Scenes: default Files, `history`, `clipboard`, `settings`, `qr`, `select`, `menu`.
