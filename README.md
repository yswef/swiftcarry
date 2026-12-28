# SwiftCarry

Ultra-light portable Windows file copier for LAN and internet cafes. Single `.exe`, no installer, no admin rights.

**Windows compatibility:** the intended desktop baseline is Windows 10 and Windows 11 (x64), but this is not a claim of runtime certification on every Windows release. CI runs tests/builds on Windows Server 2022 and the current hosted Windows runner, and compile-checks x86, x64, and ARM64 MSVC targets. Only x64 currently produces a distributable executable; x86 and ARM64 are build-checked, not runtime-certified. A separate CI-only experimental x64 executable is linked with a Windows 7 (6.1) subsystem version for manual compatibility testing; this checks the PE subsystem marker, not its imported API set or actual runtime behavior. Windows 7/8 and Windows on ARM runtime behavior are therefore still not guaranteed. Windows builds select getrandom's `windows_legacy` backend (`RtlGenRandom`) to avoid importing `ProcessPrng`, which is missing from older Windows 10 installations. Do not copy DLLs from another PC; if a Windows 10 machine still reports a missing system entry point, verify the executable is from the latest workflow and repair Windows system files.

## Repository settings

| Field | Value |
|---|---|
| Name | `swiftcarry` |
| Description | Ultra-light portable Windows file copier for LAN/internet cafes: resumable USB and phone (MTP) transfers, compressed mode, game packages. Rust + egui. |
| Topics | `rust` `egui` `windows` `file-copy` `usb` `mtp` `zstd` `portable` |
| Visibility | Public |
| Initialize with | Nothing: no README, no .gitignore, no license (the deploy script pushes the first commit) |

## Features
- Queue with dynamic adds, explicit start, path search, per-item removal, skip-folder, pause, resume, cancel and retry for failed/canceled items.
- Extension and minimum/maximum size filters, plus case-insensitive duplicate destination detection.
- Queue search includes source paths; entries are naturally sorted and grouped by source folder, with size/status sort options and copyable source/error details.
- High-contrast and compact layouts, adjustable text scale, first-run safety guidance, cancel/destination-change confirmations, and elapsed-time summary.
- Safe resume through `.part` files; conflict dialog with apply-to-all and archive/package conflict policies.
- USB flash targets with parallel copies; phone targets (`mtp:Device`) as a single queue.
- Compressed mode: `folder.tar.zst` plus a manifest for the phone app.
- Series-aware organizing and junk filtering (`.ico .jpg .png desktop.ini thumbs.db`).
- Game packages: drop a game shortcut (`.lnk`) to produce a `.scpkg` holding the install folder, saves and a relocation manifest. Restore validates archive paths, stages the install tree, refuses to overwrite existing save files or install folders, rewrites eligible config paths and recreates the desktop shortcut.
- Session timer that warns when the copy will not finish before your paid time ends.
- Developer mode (PIN `2580`, change it in `settings.json`): port benchmark and environment report.

## Release
```
git tag v0.5.0 && git push origin v0.5.0
```
A maintainer can also run the Release workflow manually on the desired branch with a version such as `v0.5.0`; it creates the tag at that commit when publishing. GitHub Actions runs Windows tests, builds `SwiftCarry-<tag>-x64.exe` with a SHA-256 file and publishes both to GitHub Releases. A tag alone does not create a release if the build fails. Review the Release workflow logs if assets are missing.

For testing before publishing, push the working branch and open **Actions → Windows checks**. A successful run provides the `SwiftCarry-windows-x64` artifact containing the executable. Branch builds do not publish releases. To publish a fixed version, merge the changes and push a new version tag; existing tags still point to their original commit. Verify the download in PowerShell with `Get-FileHash .\SwiftCarry-<tag>-x64.exe -Algorithm SHA256` and compare it to the `.sha256` file.

Resume verifies the retained `.part` prefix against the source before reusing it. Replacing a destination keeps the old file until the verified copy is ready to commit. Mounted removable, fixed, and mapped-network drive letters are available as targets; the editable target field also accepts any writable folder. The app auto-selects only a removable drive (never the internal system disk). Benchmarks create a temporary directory under the chosen target and need enough free space (about 64 MiB); read speed can be served from cache. Test transfers with disposable copies first, especially MTP and game-package restores.

If Windows reports `0x80071AC3` (the volume is dirty), SwiftCarry will preserve the partial copy and show recovery steps; it will not auto-run `chkdsk` or format a device. Stop other writes, safely eject/reconnect, back up readable files, then run `chkdsk X: /f` from an elevated Command Prompt if needed (substitute the actual drive letter). Repeated failures can indicate filesystem damage or a failing flash drive. No application can safely repair every hardware or filesystem failure automatically.

## Limits
- Phone transfer and game shortcuts use the Windows shell through PowerShell; if the cafe blocks PowerShell they are unavailable.
- Phone progress is per file. Existing files on the phone are skipped. Cancel may take effect after the current phone-side shell copy returns.
- Steam and URL shortcuts, registry entries and DRM are not handled by game packages.
