#!/system/bin/sh
MODPATH=${0%/*}
PATH="$MODPATH:$MODPATH/../bin:/data/adb/ksu/bin:/data/adb/magisk:$PATH"
exec kpctl boot-patch "$@"
