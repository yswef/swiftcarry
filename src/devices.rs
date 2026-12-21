use std::{io, path::Path};
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};

/// List mounted local, removable, and mapped-network drives as potential targets.
/// Fixed disks are included so internal partitions and card readers that Windows
/// classifies as fixed are not silently excluded.
pub fn target_drives() -> Vec<String> {
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;

    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
            let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
            matches!(kind, DRIVE_REMOVABLE | DRIVE_FIXED | DRIVE_REMOTE).then_some(root)
        })
        .collect()
}

/// Only auto-select removable disks; never default file writes to an internal
/// system disk just because it is the first drive Windows enumerates.
pub fn free_bytes(path: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(available) }
}

pub fn writable_folder(path: &Path) -> io::Result<()> {
    use std::fs::OpenOptions;
    use std::io::Write;
    let mut id = 0u32;
    loop {
        let probe = path.join(format!(".swiftcarry-write-check-{}-{id}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(mut file) => {
                let result = file.write_all(b"swiftcarry").and_then(|_| file.sync_all());
                drop(file);
                let cleanup = std::fs::remove_file(probe);
                result?;
                cleanup?;
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => id = id.saturating_add(1),
            Err(error) => return Err(error),
        }
    }
}

pub fn removable_drives() -> Vec<String> {
    const DRIVE_REMOVABLE: u32 = 2;
    target_drives()
        .into_iter()
        .filter(|root| {
            let w: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
            (unsafe { GetDriveTypeW(w.as_ptr()) }) == DRIVE_REMOVABLE
        })
        .collect()
}
