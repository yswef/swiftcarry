# SwiftCarry

Ultra-light portable Windows file copier for LAN and internet cafes. Single `.exe`, no installer, no admin rights.

## Repository settings

| Field | Value |
|---|---|
| Name | `swiftcarry` |
| Description | Ultra-light portable Windows file copier for LAN/internet cafes: resumable USB and phone (MTP) transfers, compressed mode, game packages. Rust + egui. |
| Topics | `rust` `egui` `windows` `file-copy` `usb` `mtp` `zstd` `portable` |
| Visibility | Public |
| Initialize with | Nothing: no README, no .gitignore, no license (the deploy script pushes the first commit) |

## Features
- Queue with dynamic adds, skip-folder, pause, resume and cancel.
- Safe resume through `.part` files; conflict dialog with apply-to-all.
- USB flash targets with parallel copies; phone targets (`mtp:Device`) as a single queue.
- Compressed mode: `folder.tar.zst` plus a manifest for the phone app.
- Series-aware organizing and junk filtering (`.ico .jpg .png desktop.ini thumbs.db`).
- Game packages: drop a game shortcut (`.lnk`) to produce a `.scpkg` holding the install folder, saves and a relocation manifest. "Restore game package" reinstalls it into any folder, rewrites old paths in config files and recreates the desktop shortcut.
- Session timer that warns when the copy will not finish before your paid time ends.
- Developer mode (PIN `2580`, change it in `settings.json`): port benchmark and environment report.

## Release
```
git tag v0.5.0 && git push origin v0.5.0
```
GitHub Actions builds `SwiftCarry-<tag>-x64.exe` with a SHA-256 file and publishes it.

## Limits
- Phone transfer and game shortcuts use the Windows shell through PowerShell; if the cafe blocks PowerShell they are unavailable.
- Phone progress is per file. Existing files on the phone are skipped.
- Steam and URL shortcuts, registry entries and DRM are not handled by game packages.
