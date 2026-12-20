#!/bin/sh
# Same as `./dropx start --foreground`. Usage: ./start.sh [folder] [options]
exec "$(dirname "$0")/dropx" start --foreground "$@"
