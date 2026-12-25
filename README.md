# KPatch-Next-Module

Standalone KernelPatch (`0xd09`) KPM loader and boot image patcher for KernelSU, rewritten in Rust by `sheikhmehraann`.

## Structure

- `rust/`: Static `aarch64-unknown-linux-musl` Rust workspace providing:
  - `kpatch`: Direct `__NR_truncate` (`45`) supercall client (`hello`, `kpver`, `kver`, `kpm`, `rehook`, `rehook_status`, `exclude_set`, `exclude_get`).
  - `kpctl`: Module boot service, status reporter, WebUI launcher, and boot image patch/unpatch runner.
- `module/`: KernelSU/Magisk module tree containing thin shell entrypoints, `bin/kpimg` (KernelSU root-UID `0xd09`), and `banner.png`.
- `webui/`: Vite/Material WebUI built into `module/webroot/`.

## Build

All binaries and module archives are built via GitHub Actions (`.github/workflows/build.yaml`).

## Credits

- `bmax121` — [KernelPatch](https://github.com/bmax121/KernelPatch)
- `rifsxd` — [KPatch-Next](https://github.com/KernelSU-Next/KPatch-Next)
- `KOWX712` — [KPatch-Next-Module](https://github.com/KernelSU-Next/KPatch-Next-Module) WebUI
- `topjohnwu` — [Magisk](https://github.com/topjohnwu/Magisk) (`magiskboot`)
