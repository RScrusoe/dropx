#!/bin/sh
# Prepare the pinned Rune UI framework checkout at desktop/rune.
#
# Rune is prepared, not vendored: desktop/vendor/ only holds Cargo.toml shims
# that point into desktop/rune/. Safe to rerun.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
rune="$root/rune"
rev=f73f72cdc563534e4f7de9f5a79bed007ac42384
url=https://github.com/anomalyco/rune.git

if [ -d "$rune/.git" ]; then
    current=$(git -C "$rune" rev-parse HEAD)
    if [ "$current" = "$rev" ]; then
        printf 'Rune is already at the pinned revision %s in %s.\n' "$rev" "$rune"
        exit 0
    fi
    printf 'Switching Rune from %s to %s ...\n' "$current" "$rev"
    git -C "$rune" fetch -q origin || true
    git -C "$rune" checkout -q "$rev"
    printf 'Rune is ready at %s (pinned %s).\n' "$rune" "$rev"
    exit 0
fi

if [ -d "$rune" ]; then
    if [ -f "$rune/crates/rune/src/lib.rs" ]; then
        printf 'Rune is already present at %s; leaving it as is.\n' "$rune"
        printf '(It is not a git checkout, so the pinned revision cannot be checked.)\n'
        exit 0
    fi
    printf 'error: %s exists but is not a Rune checkout.\n' "$rune" >&2
    printf 'Remove it and rerun this script.\n' >&2
    exit 1
fi

printf 'Cloning Rune into %s ...\n' "$rune"
git clone -q "$url" "$rune"
git -C "$rune" checkout -q "$rev"
printf 'Rune is ready at %s (pinned %s).\n' "$rune" "$rev"
