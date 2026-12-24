use crate::{engine::Shared, ps};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Component, Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
};
use walkdir::WalkDir;

const TEXT: &[&str] = &["ini", "cfg", "conf", "config", "json", "xml", "txt", "lua", "yaml", "yml", "properties", "bat", "cmd", "reg"];
const ROOTS: &[&str] = &["LOCALAPPDATA", "APPDATA", "DOCUMENTS", "SAVEDGAMES"];
const FORMAT: &str = "swiftcarry-app-v1";

#[derive(Clone, Serialize, Deserialize)]
pub struct DataDir {
    pub root: String,
    pub rel: String,
}

#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub name: String,
    pub original_dir: String,
    pub exe_rel: String,
    pub args: String,
    pub work_rel: String,
    pub patch_files: Vec<String>,
    pub data: Vec<DataDir>,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct Plan {
    pub name: String,
    pub dir: PathBuf,
    pub exe: PathBuf,
    pub args: String,
    pub work: PathBuf,
    pub data: Vec<DataDir>,
    pub size: u64,
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn reject_symlink_components(base: &Path, relative: &Path) -> io::Result<()> {
    let mut current = base.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(name) => current.push(name),
            _ => return Err(io::Error::other("unsafe save-data destination path")),
        }
        match fs::symlink_metadata(&current) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err(io::Error::other(format!("save-data destination traverses a symbolic link: {}", current.display())));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => break,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn copy_new_files(source: &Path, target: &Path) -> io::Result<()> {
    for entry in WalkDir::new(source) {
        let entry = entry.map_err(io::Error::other)?;
        if !entry.file_type().is_file() { continue; }
        let relative = entry.path().strip_prefix(source).map_err(io::Error::other)?;
        let destination = target.join(relative);
        if let Some(parent) = destination.parent() { fs::create_dir_all(parent)?; }
        let mut input = File::open(entry.path())?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(&destination)?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
    }
    Ok(())
}

fn root(key: &str) -> PathBuf {
    let env = |k: &str| PathBuf::from(std::env::var_os(k).unwrap_or_default());
    let home = env("USERPROFILE");
    match key {
        "LOCALAPPDATA" => env("LOCALAPPDATA"),
        "APPDATA" => env("APPDATA"),
        "DOCUMENTS" => home.join("Documents"),
        _ => home.join("Saved Games"),
    }
}

fn norm(s: &str) -> String {
    s.to_lowercase().replace([' ', '_', '-'], "")
}

fn safe(p: &Path) -> bool {
    p.components().all(|c| matches!(c, Component::Normal(_)))
}

fn single_name(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none()
}

fn rel_str(f: &Path, base: &Path) -> String {
    f.strip_prefix(base).unwrap_or(f).to_string_lossy().replace('\\', "/")
}

fn dir_size(d: &Path) -> u64 {
    WalkDir::new(d)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().map_or(0, |m| m.len()))
        .sum::<u64>()
}

fn read_lnk(p: &Path) -> io::Result<(PathBuf, String, PathBuf)> {
    let s = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');ConvertTo-Json -Compress @{{t=$s.TargetPath;a=$s.Arguments;w=$s.WorkingDirectory}}",
        p.display().to_string().replace('\'', "''")
    );
    let v: serde_json::Value = serde_json::from_str(&ps::run(&s)?)?;
    let g = |k: &str| v[k].as_str().unwrap_or("").to_string();
    Ok((PathBuf::from(g("t")), g("a"), PathBuf::from(g("w"))))
}

fn install_dir(exe: &Path) -> PathBuf {
    const BOX: &[&str] = &["program files", "program files (x86)", "games", "common", "steamlibrary", "epic games", "gog games"];
    let start = exe.parent().unwrap_or(exe);
    let mut d = start;
    while let Some(p) = d.parent() {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if BOX.contains(&n.as_str()) {
            return d.to_path_buf();
        }
        d = p;
    }
    start.to_path_buf()
}

pub fn plan(lnk: &Path, with_data: bool) -> io::Result<Plan> {
    let (exe, args, work) = read_lnk(lnk)?;
    if !exe.is_file() {
        return Err(io::Error::other("shortcut target not found (Steam and URL shortcuts are not supported)"));
    }
    let dir = install_dir(&exe);
    let name = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "app".into());
    let stem = exe.file_stem().map(|n| norm(&n.to_string_lossy())).unwrap_or_default();
    let mut size = dir_size(&dir);
    let mut data = Vec::new();
    if with_data {
        for &key in ROOTS {
            for sub in ["", "My Games"] {
                if !sub.is_empty() && key != "DOCUMENTS" {
                    continue;
                }
                let Ok(rd) = fs::read_dir(root(key).join(sub)) else { continue };
                for e in rd.flatten() {
                    let n = norm(&e.file_name().to_string_lossy());
                    if e.path().is_dir() && (n == norm(&name) || n == stem) {
                        data.push(DataDir { root: key.into(), rel: Path::new(sub).join(e.file_name()).to_string_lossy().to_string() });
                        size += dir_size(&e.path());
                    }
                }
            }
        }
    }
    Ok(Plan { name, dir, exe, args, work, data, size })
}

pub fn create(p: &Plan, target: &Path, sh: &Shared) -> io::Result<()> {
    if let Some(d) = target.parent() {
        fs::create_dir_all(d)?;
    }
    let orig = p.dir.to_string_lossy().to_string();
    let lo = orig.to_lowercase();
    let list: Vec<PathBuf> = WalkDir::new(&p.dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .collect();
    let patch: Vec<String> = list
        .iter()
        .filter(|f| {
            f.extension().and_then(|e| e.to_str()).is_some_and(|e| TEXT.contains(&e.to_lowercase().as_str()))
                && fs::metadata(f).is_ok_and(|m| m.len() < (2u64 << 20))
                && fs::read_to_string(f).is_ok_and(|s| s.to_lowercase().contains(&lo))
        })
        .map(|f| rel_str(f, &p.dir))
        .collect();
    let m = Manifest {
        format: FORMAT.into(),
        name: p.name.clone(),
        original_dir: orig,
        exe_rel: rel_str(&p.exe, &p.dir),
        args: p.args.clone(),
        work_rel: p.work.strip_prefix(&p.dir).map(|w| w.to_string_lossy().to_string()).unwrap_or_default(),
        patch_files: patch,
        data: p.data.clone(),
        bytes: p.size,
    };
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (part, output) = loop {
        let mut part_name = target.as_os_str().to_os_string();
        part_name.push(format!(".{}.{}.part", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        let candidate = PathBuf::from(part_name);
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let _cleanup = TempFile(part.clone());
    let mut enc = zstd::Encoder::new(output, 1)?;
    enc.multithread(std::thread::available_parallelism().map_or(2, |n| n.get() as u32))?;
    let mut tb = tar::Builder::new(enc.auto_finish());
    let js = serde_json::to_vec_pretty(&m)?;
    let mut h = tar::Header::new_gnu();
    h.set_size(js.len() as u64);
    h.set_mode(0o644);
    tb.append_data(&mut h, "manifest.json", &js[..])?;
    for f in &list {
        if sh.cancelled.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
        }
        tb.append_path_with_name(f, Path::new("app").join(f.strip_prefix(&p.dir).unwrap_or(f)))?;
        sh.done.fetch_add(fs::metadata(f).map_or(0, |m| m.len()), Relaxed);
    }
    for (i, d) in p.data.iter().enumerate() {
        let base = root(&d.root).join(&d.rel);
        for e in WalkDir::new(&base).into_iter().filter_map(Result::ok).filter(|e| e.file_type().is_file()) {
            if sh.cancelled.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
            }
            let name = Path::new("data").join(i.to_string()).join(e.path().strip_prefix(&base).unwrap_or(e.path()));
            tb.append_path_with_name(e.path(), name)?;
            sh.done.fetch_add(e.metadata().map_or(0, |m| m.len()), Relaxed);
        }
    }
    if sh.cancelled.load(Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
    }
    tb.finish()?;
    drop(tb);
    if sh.cancelled.load(Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};
        let from: Vec<u16> = part.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
        let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
        if ok == 0 { return Err(io::Error::last_os_error()); }
    }
    #[cfg(not(windows))]
    fs::rename(&part, target)?;
    Ok(())
}

pub fn restore(pkg: &Path, parent: &Path) -> io::Result<PathBuf> {
    let open = || -> io::Result<_> { Ok(tar::Archive::new(zstd::Decoder::new(File::open(pkg)?)?)) };
    let m: Manifest = {
        let mut a = open()?;
        let mut e = a.entries()?.next().ok_or_else(|| io::Error::other("empty package"))??;
        let mut s = String::new();
        e.read_to_string(&mut s)?;
        serde_json::from_str(&s)?
    };
    if m.format != FORMAT || !single_name(&m.name)
        || !safe(Path::new(&m.exe_rel)) || m.exe_rel.is_empty()
        || (!m.work_rel.is_empty() && !safe(Path::new(&m.work_rel)))
        || m.data.iter().any(|d| !ROOTS.contains(&d.root.as_str()) || !safe(Path::new(&d.rel)) || d.rel.is_empty())
        || m.patch_files.iter().any(|f| f.is_empty() || !safe(Path::new(f)))
    {
        return Err(io::Error::other("unsupported package"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut executable_found = false;
    {
        let mut archive = open()?;
        for entry in archive.entries()? {
            let entry = entry?;
            if !entry.header().entry_type().is_file() {
                return Err(io::Error::other("package contains a non-file entry"));
            }
            let path = entry.path()?.into_owned();
            if !safe(&path) {
                return Err(io::Error::other("unsafe package path"));
            }
            let key = path.to_string_lossy().to_lowercase();
            if !seen.insert(key) {
                return Err(io::Error::other("package contains duplicate paths"));
            }
            let mut components = path.components();
            let top_level = components.next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
            match top_level.as_str() {
                "manifest.json" if components.next().is_none() => {}
                "app" => {
                    let rest: PathBuf = components.map(|c| c.as_os_str()).collect();
                    if rest.as_os_str().is_empty() || !safe(&rest) {
                        return Err(io::Error::other("invalid app file path"));
                    }
                    if rest == Path::new(&m.exe_rel) { executable_found = true; }
                }
                "data" => {
                    let index: usize = components.next().and_then(|c| c.as_os_str().to_string_lossy().parse().ok()).ok_or_else(|| io::Error::other("invalid data index"))?;
                    let rest: PathBuf = components.map(|c| c.as_os_str()).collect();
                    if m.data.get(index).is_none() || rest.as_os_str().is_empty() || !safe(&rest) {
                        return Err(io::Error::other("invalid save-data path"));
                    }
                    let data = &m.data[index];
                    let data_root = root(&data.root);
                    let relative = Path::new(&data.rel).join(&rest);
                    reject_symlink_components(&data_root, &relative)?;
                    let target = data_root.join(&relative);
                    if target.exists() {
                        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("save-data file already exists: {}", target.display())));
                    }
                }
                _ => return Err(io::Error::other("package contains an undeclared path")),
            }
        }
    }
    if !executable_found {
        return Err(io::Error::other("package does not contain its declared executable"));
    }
    let new_dir = parent.join(&m.name);
    if new_dir.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("restore destination already exists: {}", new_dir.display())));
    }
    static NEXT_RESTORE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let stage = parent.join(format!(".swiftcarry-restore-{}-{}", std::process::id(), NEXT_RESTORE.fetch_add(1, Relaxed)));
    fs::create_dir(&stage)?;
    let _cleanup = TempDir(stage.clone());
    let app_stage = stage.join("app");
    fs::create_dir(&app_stage)?;

    let mut a = open()?;
    for e in a.entries()? {
        let mut e = e?;
        let path = e.path()?.into_owned();
        let mut it = path.components().map(|x| x.as_os_str().to_string_lossy().to_string());
        let dest = match it.next().unwrap_or_default().as_str() {
            "manifest.json" => None,
            "app" => {
                let rest: PathBuf = it.collect();
                Some(app_stage.join(rest))
            }
            "data" => {
                let i: usize = it.next().and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
                let rest: PathBuf = it.collect();
                Some(stage.join("data").join(i.to_string()).join(rest))
            }
            _ => unreachable!("archive paths were validated before extraction"),
        };
        if let Some(d) = dest {
            if let Some(pp) = d.parent() { fs::create_dir_all(pp)?; }
            e.unpack(&d)?;
        }
    }
    let exe_stage = app_stage.join(&m.exe_rel);
    if !exe_stage.is_file() {
        return Err(io::Error::other("staged package is missing its executable"));
    }
    let new = new_dir.to_string_lossy().to_string();
    let old = m.original_dir.clone();
    for f in &m.patch_files {
        let p = app_stage.join(f);
        if let Ok(s) = fs::read_to_string(&p) {
            let t = s
                .replace(&old.replace('\\', "\\\\"), &new.replace('\\', "\\\\"))
                .replace(&old, &new)
                .replace(&old.replace('\\', "/"), &new.replace('\\', "/"));
            if t != s { fs::write(&p, t)?; }
        }
    }
    // Commit the application directory in one rename so failures during archive
    // extraction never leave a half-installed game tree behind.
    fs::rename(&app_stage, &new_dir)?;
    for (index, data) in m.data.iter().enumerate() {
        let staged = stage.join("data").join(index.to_string());
        if !staged.exists() { continue; }
        let target = root(&data.root).join(&data.rel);
        copy_new_files(&staged, &target).map_err(|error| {
            io::Error::other(format!("application installed to {}, but save-data restore failed: {error}", new_dir.display()))
        })?;
    }
    let q = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$d=[Environment]::GetFolderPath('Desktop');$s=(New-Object -ComObject WScript.Shell).CreateShortcut($d+'\\{}.lnk');$s.TargetPath='{}';$s.Arguments='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Save()",
        q(&m.name),
        q(&new_dir.join(&m.exe_rel).display().to_string()),
        q(&m.args),
        q(&new_dir.join(&m.work_rel).display().to_string()),
        q(&new_dir.join(&m.exe_rel).display().to_string()),
    );
    ps::run(&script).map_err(|error| io::Error::other(format!("game files restored to {}, but desktop shortcut creation failed: {error}", new_dir.display())))?;
    Ok(new_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn save_restore_refuses_to_overwrite_existing_user_files() {
        let dir = std::env::temp_dir().join(format!("swiftcarry-save-conflict-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let source = dir.join("staged");
        let target = dir.join("user-data");
        fs::create_dir_all(&source).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(source.join("save.dat"), b"new save").unwrap();
        fs::write(target.join("save.dat"), b"old save").unwrap();
        assert!(copy_new_files(&source, &target).is_err());
        assert_eq!(fs::read(target.join("save.dat")).unwrap(), b"old save");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_unsafe_package_paths_and_names() {
        assert!(safe(Path::new("saves/game")));
        assert!(!safe(Path::new("../outside")));
        assert!(single_name("game"));
        assert!(!single_name("../game"));
        assert!(!single_name("game/other"));
        assert!(!single_name(""));
    }
}
