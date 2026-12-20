#!/bin/sh
# Build and run the dropx desktop app in the foreground.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)

usage() {
    cat <<'EOF'
Usage: scripts/run.sh [--release] [ARG...]

Builds the app and runs it in the foreground. A debug build is used unless
--release is the first argument. Everything after that is passed to the
binary, e.g.:

  scripts/run.sh                     # open the app (debug build)
  scripts/run.sh --release           # open the app (release build)
  scripts/run.sh serve --port 4000    # run the file server in the foreground
  scripts/run.sh --release --help     # the binary's own help
EOF
}

case "${1:-}" in
    -h|--help)
        usage
        exit 0
        ;;
esac

release=0
if [ "${1:-}" = "--release" ]; then
    release=1
    shift
fi

sh "$root/scripts/prepare-rune.sh"

cd "$root"
if [ "$release" -eq 1 ]; then
    cargo build --release
    binary="$root/target/release/dropx"
else
    cargo build
    binary="$root/target/debug/dropx"
fi

exec "$binary" "$@"
