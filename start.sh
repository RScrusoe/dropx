#!/bin/sh
# Shares a folder with the dropx phone app. Usage: ./start.sh [folder] [extra copyparty flags]
dir=${1:-$HOME/Downloads/dropx}
[ $# -gt 0 ] && shift
mkdir -p "$dir" || exit 1
exec python3 "$(dirname "$0")/third_party/copyparty/copyparty-sfx.py" \
    -p 3923 -v "$dir::rw" -e2dsa -z --name dropx "$@"
