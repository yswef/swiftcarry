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
A maintainer can also run the Release workflow manually on the desired branch with a version such as `v0.5.0`; it creates the tag at that commit when publishing. GitHub Actions runs Windows tests, builds `SwiftCarry-<tag>-x64.exe` with a SHA-256 file and publishes both to GitHub Releases. A tag alone does not create a release if the build fails. Review the Release workflow logs if assets are missing.

For testing before publishing, push the working branch and open **Actions → Windows checks**. A successful run provides the `SwiftCarry-windows-x64` artifact containing the executable. Branch builds do not publish releases. To publish a fixed version, merge the changes and push a new version tag; existing tags still point to their original commit. Verify the download in PowerShell with `Get-FileHash .\SwiftCarry-<tag>-x64.exe -Algorithm SHA256` and compare it to the `.sha256` file.

Resume verifies the retained `.part` prefix against the source before reusing it. Benchmarks create a temporary directory under the chosen target and need enough free space (about 64 MiB); read speed can be served from cache. Test transfers with disposable copies first, especially MTP and game-package restores.

## Limits
- Phone transfer and game shortcuts use the Windows shell through PowerShell; if the cafe blocks PowerShell they are unavailable.
- Phone progress is per file. Existing files on the phone are skipped.
- Steam and URL shortcuts, registry entries and DRM are not handled by game packages.
