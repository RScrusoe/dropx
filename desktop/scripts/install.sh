#!/bin/sh
# Install the built dropx app: the binary into ~/.local/bin and, optionally,
# a minimal Dropx.app bundle into ~/Applications.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
binary="$root/target/release/dropx"
name=dropx-app
make_app=0
icon=
bin_dir="$HOME/.local/bin"
apps_dir="$HOME/Applications"

usage() {
    cat <<'EOF'
Usage: scripts/install.sh [options]

Installs the release binary into ~/.local/bin. Builds it first if needed.

Options:
  --name NAME    command name to install (default: dropx-app; use dropx to
                 put it in place of the Python CLI on PATH)
  --app          also create ~/Applications/Dropx.app
  --icon FILE    .icns icon for Dropx.app (implies --app)
  -h, --help     show this help
EOF
}

die() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 1
}

while [ $# -gt 0 ]; do
    case "$1" in
        --name)
            [ $# -ge 2 ] || die "--name needs a value"
            name=$2
            shift 2
            ;;
        --name=*)
            name=${1#--name=}
            shift
            ;;
        --app)
            make_app=1
            shift
            ;;
        --icon)
            [ $# -ge 2 ] || die "--icon needs a file"
            icon=$2
            make_app=1
            shift 2
            ;;
        --icon=*)
            icon=${1#--icon=}
            make_app=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1 (try --help)"
            ;;
    esac
done

case "$name" in
    ''|*/*) die "invalid command name: $name" ;;
esac

if [ ! -x "$binary" ]; then
    printf 'No release binary at %s; building it first ...\n' "$binary"
    sh "$root/scripts/prepare-rune.sh"
    (cd "$root" && cargo build --release)
fi

installed_app=
if [ "$make_app" -eq 1 ]; then
    if [ -n "$icon" ]; then
        [ -f "$icon" ] || die "no such icon: $icon"
    fi
    app_dir="$apps_dir/Dropx.app"
    contents="$app_dir/Contents"
    version=$(awk '/^\[workspace.package\]/ { section = 1; next }
                  section && /^version *=/ { line = $0; sub(/^[^=]*= *"/, "", line); sub(/".*/, "", line); print line; exit }' "$root/Cargo.toml")
    [ -n "$version" ] || die "could not read the version from $root/Cargo.toml"

    rm -rf "$app_dir"
    mkdir -p "$contents/MacOS" "$contents/Resources"
    install -m 755 "$binary" "$contents/MacOS/dropx"

    plist="$contents/Info.plist"
    cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleExecutable</key>
	<string>dropx</string>
	<key>CFBundleIdentifier</key>
	<string>dev.dropx.app</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>Dropx</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$version</string>
	<key>CFBundleVersion</key>
	<string>$version</string>
	<key>LSMinimumSystemVersion</key>
	<string>13.0</string>
	<key>LSUIElement</key>
	<false/>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSPrincipalClass</key>
	<string>NSApplication</string>
PLIST
    if [ -n "$icon" ]; then
        cp "$icon" "$contents/Resources/AppIcon.icns"
        cat >> "$plist" <<'PLIST'
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
PLIST
    fi
    cat >> "$plist" <<'PLIST'
</dict>
</plist>
PLIST
    installed_app=$app_dir
fi

mkdir -p "$bin_dir"
install -m 755 "$binary" "$bin_dir/$name"

printf '\nInstalled:\n'
printf '  binary  %s\n' "$bin_dir/$name"
if [ -n "$installed_app" ]; then
    printf '  app     %s\n' "$installed_app"
fi

case ":$PATH:" in
    *":$bin_dir:"*) ;;
    *)
        printf '\n%s is not on PATH. Add it with:\n' "$bin_dir"
        printf "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.zshrc\n"
        ;;
esac

printf '\nTo uninstall:\n'
printf "  rm '%s'\n" "$bin_dir/$name"
if [ -n "$installed_app" ]; then
    printf "  rm -rf '%s'\n" "$installed_app"
fi
