#!/bin/sh
# Build the release binary and pack it for distribution:
# dist/dropx-<version>-macos-<arch>.tar.gz with the binary, LICENSE and a
# short README.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
dist="$root/dist"
binary="$root/target/release/dropx"
license="$root/../LICENSE"

usage() {
    cat <<'EOF'
Usage: scripts/package.sh

Builds the release binary and writes
desktop/dist/dropx-<version>-macos-<arch>.tar.gz containing the binary,
LICENSE and a short README. Prints the archive path and its sha256.
EOF
}

case "${1:-}" in
    -h|--help)
        usage
        exit 0
        ;;
esac

version=$(awk '/^\[workspace.package\]/ { section = 1; next }
               section && /^version *=/ { line = $0; sub(/^[^=]*= *"/, "", line); sub(/".*/, "", line); print line; exit }' "$root/Cargo.toml")
[ -n "$version" ] || { printf 'error: could not read the version from %s/Cargo.toml\n' "$root" >&2; exit 1; }

arch=$(uname -m)
name="dropx-$version-macos-$arch"
archive="$dist/$name.tar.gz"

printf 'Building dropx %s (release) ...\n' "$version"
sh "$root/scripts/prepare-rune.sh"
(cd "$root" && cargo build --release)

stage=$(mktemp -d "${TMPDIR:-/tmp}/dropx-package.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/$name"

install -m 755 "$binary" "$stage/$name/dropx"
cp "$license" "$stage/$name/LICENSE"
cat > "$stage/$name/README" <<EOF
dropx for macOS $version ($arch)

The Mac side of dropx: fast file transfer between a Mac and an Android
phone on the same Wi-Fi.

  ./dropx           open the app
  ./dropx start     share a folder in the background
  ./dropx --help    all commands

The file server (copyparty) is embedded in the binary, but it runs on
python3, which must be installed. The Android app is at
https://github.com/RScrusoe/dropx/releases/latest/download/dropx.apk

If macOS blocks the downloaded binary, allow it once with:
  xattr -d com.apple.quarantine dropx
EOF

mkdir -p "$dist"
tar -czf "$archive" -C "$stage" "$name"

if command -v sha256sum >/dev/null 2>&1; then
    checksum=$(sha256sum "$archive" | cut -d' ' -f1)
else
    checksum=$(shasum -a 256 "$archive" | cut -d' ' -f1)
fi

printf '\nPackage: %s\n' "$archive"
printf 'sha256:  %s\n' "$checksum"
