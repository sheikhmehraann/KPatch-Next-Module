#!/system/bin/sh
MODPATH=${0%/*}
PATH="$MODPATH:$MODPATH/../bin:$PATH"
exec kpctl boot-extract "${1:-false}"
