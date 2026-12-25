# Changelog

## v0.13.9
- Rewrite userspace supercall client (`kpatch`) and module lifecycle/boot-patching runner (`kpctl`) in Rust (`aarch64-unknown-linux-musl`).
- Keep KernelSU root-UID `0xd09` `kpimg` and `XPRCTL.kpm`.
- Remove legacy shell-heavy scripts and unused driver blobs.
