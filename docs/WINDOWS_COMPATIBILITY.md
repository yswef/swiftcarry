# Windows compatibility and verification status

SwiftCarry has not been runtime-tested on Windows 7. Do not treat the CI build as proof that it runs there.

| Environment | Current evidence | Status |
|---|---|---|
| Windows 10/11, x64 | Native tests and release build on hosted Windows Server runners; these are not the same as testing every desktop release | Intended desktop baseline; client runtime verification remains incomplete |
| Windows x86 | `cargo check` for `i686-pc-windows-msvc` | Compile-checked only; no distributable binary |
| Windows ARM64 | `cargo check` for `aarch64-pc-windows-msvc` | Compile-checked only; no runtime certification or distributable binary |
| Windows 7 x64 | Experimental executable linked with PE subsystem version 6.1; CI verifies that marker only | **Unverified and unsupported until tested on an actual Windows 7 VM/device** |
| Windows 8/8.1 | No dedicated runtime test | Not guaranteed |

The Windows 7 candidate is named `SwiftCarry-win7-experimental-<runner>` in the Windows checks workflow artifacts. It is not a release asset. Lowering the PE subsystem version does not remove APIs introduced in later Windows versions, prove driver compatibility, or test GPU/windowing behavior.

A real Windows 7 validation requires an isolated Windows 7 VM or physical machine. Test launch, target enumeration, a small ordinary file copy, replacement/resume, compression, and package UI separately. Do not test against important data or a production phone. If the process fails to launch, inspect the missing DLL/entry point and imported API before considering compatibility changes; do not work around it by copying system DLLs from another Windows installation.
