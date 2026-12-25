MODDIR="/data/adb/modules/KPatch-Next"

[ "$APATCH" ] && abort "! APatch is unsupported"
[ "$ARCH" != "arm64" ] && abort "! Only arm64 is supported"

set_perm_recursive "$MODPATH/bin" 0 2000 0755 0755
mkdir -p /data/adb/kp-next/kpm

if [ -f "/data/adb/ap/package_config" ] && [ ! -f "/data/adb/kp-next/package_config" ]; then
    cp "/data/adb/ap/package_config" /data/adb/kp-next/package_config
fi

cp "$MODPATH/module.prop" "$MODPATH/module.prop.bak"

if [ -d "$MODPATH/kpm" ]; then
    for kpm_file in "$MODPATH/kpm"/*.kpm; do
        [ -f "$kpm_file" ] || continue
        kpm_name=$(basename "$kpm_file" .kpm)
        mkdir -p "/data/adb/kp-next/kpm/$kpm_name"
        cp -f "$kpm_file" "/data/adb/kp-next/kpm/$kpm_name/$kpm_name.kpm"
    done
fi

if [ -d "$MODDIR" ]; then
    mkdir -p "$MODDIR/webroot" "$MODDIR/bin" "$MODDIR/patch" "$MODDIR/kpm"
    rm -rf "$MODDIR/webroot"/* "$MODDIR/bin"/* "$MODDIR/patch"/*
    cp -Lrf "$MODPATH/webroot"/* "$MODDIR/webroot/"
    cp -Lrf "$MODPATH/bin"/* "$MODDIR/bin/"
    cp -Lrf "$MODPATH/patch"/* "$MODDIR/patch/"
    [ -d "$MODPATH/kpm" ] && cp -Lrf "$MODPATH/kpm"/* "$MODDIR/kpm/"
fi
