use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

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
