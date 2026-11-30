use std::{io, os::windows::process::CommandExt, process::Command};

pub fn run(script: &str) -> io::Result<String> {
    let full = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8;{script}");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &full])
        .creation_flags(0x0800_0000)
        .output()?;
    if !out.status.success() {
        return Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
