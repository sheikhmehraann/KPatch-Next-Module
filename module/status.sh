#!/bin/sh
MODDIR="/data/adb/modules/KPatch-Next"
PATH="$MODDIR/bin:$PATH"
exec "$MODDIR/bin/kpctl" status "$MODDIR"
