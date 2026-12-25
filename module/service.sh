#!/bin/sh
MODDIR=${0%/*}
PATH="$MODDIR/bin:$PATH"
exec "$MODDIR/bin/kpctl" service "$MODDIR"
