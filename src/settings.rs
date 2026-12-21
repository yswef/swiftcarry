use crate::engine::Cfg;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cfg: Cfg,
    pub pin: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { cfg: Cfg::default(), pin: "2580".into() }
    }
}

fn path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("settings.json")))
        .unwrap_or_else(|| "settings.json".into())
}

impl Settings {
    pub fn load() -> Self {
        let mut settings = std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default();
        settings.cfg.threads = settings.cfg.threads.clamp(1, 8);
        if settings.pin.trim().is_empty() || settings.pin.len() > 64 {
            settings.pin = Self::default().pin;
        }
        settings
    }

    pub fn save(&self) -> std::io::Result<()> {
        let target = path();
        let mut temp = target.as_os_str().to_os_string();
        temp.push(format!(".{}.tmp", std::process::id()));
        let temp = PathBuf::from(temp);
        let serialized = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let result = (|| {
            use std::io::Write;
            let mut file = std::fs::File::create(&temp)?;
            file.write_all(&serialized)?;
            file.sync_all()?;
            #[cfg(windows)]
            {
                use std::os::windows::ffi::OsStrExt;
                use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
                let from: Vec<u16> = temp.as_os_str().encode_wide().chain(Some(0)).collect();
                let to: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
                let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
                if ok == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            }
            #[cfg(not(windows))]
            std::fs::rename(&temp, &target)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temp);
        }
        result
    }
}
