#!/bin/sh
# First-time setup for the dropx desktop app: check the toolchain, prepare the
# pinned Rune checkout, then build the release binary.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

usage() {
    cat <<'EOF'
Usage: scripts/bootstrap.sh

Checks rustc, cargo and python3, prepares desktop/rune with
scripts/prepare-rune.sh, then builds the release binary at
desktop/target/release/dropx.

The first build compiles Rune and takes several minutes.
EOF
}

case "${1:-}" in
    -h|--help)
        usage
        exit 0
        ;;
esac

missing=0
for tool in rustc cargo python3; do
    if command -v "$tool" >/dev/null 2>&1; then
        printf 'ok      %-8s %s\n' "$tool" "$(command -v "$tool")"
    else
        printf 'missing %-8s\n' "$tool"
        missing=1
    fi
done
if [ "$missing" -ne 0 ]; then
    printf '\nerror: install the missing tools first:\n' >&2
    printf '  rustc/cargo  https://rustup.rs (Rust 1.85 or newer)\n' >&2
    printf '  python3      Xcode command line tools: xcode-select --install\n' >&2
    exit 1
fi

sh "$root/scripts/prepare-rune.sh"

printf '\nBuilding dropx (release) in %s ...\n' "$root"
cd "$root"
cargo build --release

printf '\nBuilt: %s\n' "$root/target/release/dropx"
printf 'Run it with: %s/scripts/run.sh --release\n' "$root"
