#!/system/bin/sh
MODDIR=${0%/*}
SERVICE_D="/data/adb/service.d"
mkdir -p "$SERVICE_D"
cp "$MODDIR/status.sh" "$SERVICE_D/kp-next.sh"
chmod 755 "$SERVICE_D/kp-next.sh"
