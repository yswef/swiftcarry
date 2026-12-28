use crate::{filter::is_junk, mtp::Mtp, pkg};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    thread,
};
use walkdir::WalkDir;

const BUF: usize = 4 << 20;
const SYNC_EVERY: u64 = 64 << 20;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub enum Policy {
    Ask,
    Replace,
    Skip,
    Rename,
    Resume,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Cfg {
    pub policy: Policy,
    pub filter: bool,
    pub organize: bool,
    pub compress: bool,
    pub phone: bool,
    pub pkg_data: bool,
    pub threads: usize,
    pub include_extensions: String,
    pub exclude_extensions: String,
    pub min_size_bytes: u64,
    pub max_size_bytes: u64,
    pub dark_mode: bool,
    pub high_contrast: bool,
    pub compact_mode: bool,
    pub font_scale: f32,
}

impl Default for Cfg {
    fn default() -> Self {
        Self {
            policy: Policy::Ask,
            filter: true,
            organize: true,
            compress: false,
            phone: false,
            pkg_data: true,
            threads: 3,
            include_extensions: String::new(),
            exclude_extensions: String::new(),
            min_size_bytes: 0,
            max_size_bytes: 0,
            dark_mode: true,
            high_contrast: false,
            compact_mode: false,
            font_scale: 1.0,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Queued,
    Copying,
    Done,
    Skipped,
    Canceled,
    Removed,
    Failed(String),
}

pub struct Item {
    pub src: PathBuf,
    pub rel: PathBuf,
    pub size: u64,
    pub archive: bool,
    pub pkg: Option<pkg::Plan>,
    pub state: State,
}

#[derive(Default)]
pub struct Shared {
    pub items: Mutex<Vec<Item>>,
    queue: Mutex<VecDeque<usize>>,
    pub done: AtomicU64,
    pub total: AtomicU64,
    running: AtomicUsize,
    pub paused: AtomicBool,
    pub cancelled: AtomicBool,
    gate: Mutex<()>,
    pub pending: Mutex<Option<String>>,
    pub reply: Mutex<Option<(Policy, bool)>>,
    pub cv: Condvar,
    pub all: Mutex<Option<Policy>>,
}

#[derive(Default)]
pub struct Engine {
    pub sh: Arc<Shared>,
}

fn matches_extension_list(extension: &str, list: &str) -> bool {
    list.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|s| s.trim_start_matches('.').eq_ignore_ascii_case(extension))
}

fn file_allowed(path: &Path, size: u64, c: &Cfg) -> bool {
    if (c.min_size_bytes > 0 && size < c.min_size_bytes)
        || (c.max_size_bytes > 0 && size > c.max_size_bytes)
    {
        return false;
    }
    if c.filter && is_junk(path) {
        return false;
    }
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !c.include_extensions.trim().is_empty()
        && !matches_extension_list(extension, &c.include_extensions)
    {
        return false;
    }
    !matches_extension_list(extension, &c.exclude_extensions)
}

fn files(dir: &Path, c: &Cfg) -> io::Result<Vec<(PathBuf, u64)>> {
    let mut result = Vec::new();
    for entry in WalkDir::new(dir) {
        let entry = entry.map_err(io::Error::other)?;
        if !entry.file_type().is_file() {
            continue;
        }
        let size = entry.metadata()?.len();
        let path = entry.into_path();
        if file_allowed(&path, size, c) {
            result.push((path, size));
        }
    }
    Ok(result)
}

impl Engine {
    pub fn is_running(&self) -> bool {
        self.sh.running.load(Relaxed) > 0
    }

    fn push(&self, src: PathBuf, rel: PathBuf, size: u64, archive: bool, pkg: Option<pkg::Plan>) {
        let mut items = self.sh.items.lock().unwrap();
        let candidate = rel.to_string_lossy();
        if items.iter().any(|item| {
            item.state != State::Removed
                && item.rel.to_string_lossy().eq_ignore_ascii_case(candidate.as_ref())
        }) {
            items.push(Item {
                src,
                rel,
                size: 0,
                archive,
                pkg,
                state: State::Failed("another queue entry maps to the same destination path".into()),
            });
            return;
        }
        self.sh.queue.lock().unwrap().push_back(items.len());
        self.sh.total.fetch_add(size, Relaxed);
        items.push(Item { src, rel, size, archive, pkg, state: State::Queued });
    }

    fn fail(&self, p: &Path, msg: String) {
        let rel = p.file_name().map(PathBuf::from).unwrap_or_default();
        self.sh.items.lock().unwrap().push(Item {
            src: p.to_path_buf(),
            rel,
            size: 0,
            archive: false,
            pkg: None,
            state: State::Failed(msg),
        });
    }

    pub fn add(&self, paths: &[PathBuf], c: &Cfg) {
        for p in paths {
            let Some(name) = p.file_name() else { continue };
            if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                match pkg::plan(p, c.pkg_data) {
                    Ok(pl) => {
                        let rel = PathBuf::from(format!("{}.scpkg", pl.name));
                        let size = pl.size;
                        self.push(p.clone(), rel, size, false, Some(pl));
                    }
                    Err(e) => self.fail(p, e.to_string()),
                }
                continue;
            }
            if p.is_file() {
                let size = match fs::metadata(p) {
                    Ok(metadata) => metadata.len(),
                    Err(error) => {
                        self.fail(p, format!("Could not read source metadata: {error}"));
                        continue;
                    }
                };
                if !file_allowed(p, size, c) {
                    continue;
                }
                let rel = match p.parent().and_then(|d| d.file_name()) {
                    Some(parent) if c.organize => Path::new(parent).join(name),
                    _ => PathBuf::from(name),
                };
                self.push(p.clone(), rel, size, false, None);
            } else if p.is_dir() {
                let list = match files(p, c) {
                    Ok(list) => list,
                    Err(error) => {
                        self.fail(p, format!("Could not scan folder: {error}"));
                        continue;
                    }
                };
                if c.compress {
                    let size = list.iter().map(|f| f.1).sum();
                    let rel = PathBuf::from(format!("{}.tar.zst", name.to_string_lossy()));
                    self.push(p.clone(), rel, size, true, None);
                } else {
                    for (f, size) in list {
                        let rel = Path::new(name).join(f.strip_prefix(p).unwrap());
                        self.push(f, rel, size, false, None);
                    }
                }
            }
        }
    }

    pub fn skip_folder(&self, first: &std::ffi::OsStr) {
        for it in self.sh.items.lock().unwrap().iter_mut() {
            if it.state == State::Queued && it.rel.components().next().map(|c| c.as_os_str()) == Some(first) {
                it.state = State::Skipped;
                self.sh.done.fetch_add(it.size, Relaxed);
            }
        }
    }

    pub fn remove_queued(&self, index: usize) -> bool {
        let mut items = self.sh.items.lock().unwrap();
        let Some(item) = items.get_mut(index) else { return false };
        if item.state != State::Queued {
            return false;
        }
        item.state = State::Removed;
        self.sh.done.fetch_add(item.size, Relaxed);
        true
    }

    pub fn cancel_queued(&self) {
        for it in self.sh.items.lock().unwrap().iter_mut() {
            if it.state == State::Queued {
                it.state = State::Canceled;
                self.sh.done.fetch_add(it.size, Relaxed);
            }
        }
    }

    pub fn cancel_all(&self) {
        self.sh.cancelled.store(true, Relaxed);
        self.cancel_queued();
        self.sh.cv.notify_all();
    }

    pub fn clear_finished(&self) -> bool {
        if self.is_running() {
            return false;
        }
        let mut items = self.sh.items.lock().unwrap();
        if items.iter().any(|item| item.state == State::Queued || item.state == State::Copying) {
            return false;
        }
        items.retain(|item| !matches!(&item.state, State::Done | State::Skipped | State::Canceled | State::Removed));
        self.sh.queue.lock().unwrap().clear();
        self.sh.done.store(0, Relaxed);
        self.sh.total.store(items.iter().map(|item| item.size).sum(), Relaxed);
        true
    }

    pub fn retry_incomplete(&self) -> usize {
        if self.is_running() {
            return 0;
        }
        let mut items = self.sh.items.lock().unwrap();
        if items.iter().any(|item| item.state == State::Copying) {
            return 0;
        }
        let mut queue = self.sh.queue.lock().unwrap();
        queue.clear();
        let mut completed = 0u64;
        let mut remaining = 0u64;
        for (index, item) in items.iter_mut().enumerate() {
            match item.state.clone() {
                State::Done | State::Skipped | State::Removed => completed = completed.saturating_add(item.size),
                State::Queued | State::Failed(_) | State::Canceled => {
                    item.state = State::Queued;
                    remaining = remaining.saturating_add(item.size);
                    queue.push_back(index);
                }
                State::Copying => {},
            }
        }
        self.sh.done.store(completed, Relaxed);
        self.sh.total.store(completed.saturating_add(remaining), Relaxed);
        self.sh.cancelled.store(false, Relaxed);
        queue.len()
    }

    pub fn pump(&self, dest: &Path, c: &Cfg) {
        let mtp = dest.to_string_lossy().starts_with("mtp:");
        let n = if c.phone || mtp { 1 } else { c.threads.max(1) };
        while self.sh.running.load(Relaxed) < n && !self.sh.queue.lock().unwrap().is_empty() {
            self.sh.running.fetch_add(1, Relaxed);
            let (sh, d, c) = (self.sh.clone(), dest.to_path_buf(), c.clone());
            thread::spawn(move || worker(sh, d, c));
        }
    }
}

fn worker(sh: Arc<Shared>, dest: PathBuf, c: Cfg) {
    let dev = dest.to_string_lossy().strip_prefix("mtp:").map(str::to_string);
    let mut mtp: Option<Mtp> = None;
    loop {
        while sh.paused.load(Relaxed) && !sh.cancelled.load(Relaxed) {
            thread::sleep(std::time::Duration::from_millis(200));
        }
        if sh.cancelled.load(Relaxed) {
            break;
        }
        let Some(i) = sh.queue.lock().unwrap().pop_front() else { break };
        let (src, rel, size, archive, plan) = {
            let mut items = sh.items.lock().unwrap();
            if items[i].state != State::Queued {
                continue;
            }
            items[i].state = State::Copying;
            let x = &items[i];
            (x.src.clone(), x.rel.clone(), x.size, x.archive, x.pkg.clone())
        };
        let r = match &dev {
            None => run(&src, &dest.join(&rel), size, archive, &plan, &c, &sh),
            Some(d) => send(d, &mut mtp, &src, &rel, size, archive, &plan, &c, &sh),
        };
        if r.is_err() {
            mtp = None;
        }
        sh.items.lock().unwrap()[i].state = match r {
            Ok(true) => State::Done,
            Ok(false) => State::Skipped,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => State::Canceled,
            Err(e) => State::Failed(explain_io_error(&e)),
        };
    }
    sh.running.fetch_sub(1, Relaxed);
}

/// Add actionable context to Windows storage errors without attempting a repair.
/// In particular, ERROR_VOLUME_DIRTY (6851 / HRESULT 0x80071AC3) requires a
/// filesystem check; silently retrying or formatting could put user data at risk.
fn explain_io_error(error: &io::Error) -> String {
    match error.raw_os_error() {
        Some(6851) => format!(
            "{} (Windows 0x80071AC3: the volume is marked dirty). Stop writes, safely eject and reconnect it, back up readable files, then run `chkdsk X: /f` from an elevated Command Prompt, replacing X with the drive letter. Check the USB port/drive if it returns.",
            error
        ),
        Some(21 | 1167) => format!(
            "{} (the drive is not ready or was disconnected). Reconnect it, try another port/cable, refresh targets, and retry.",
            error
        ),
        Some(112) => format!("{} (not enough free space on the destination).", error),
        Some(19) => format!("{} (the destination is write-protected; check the drive's lock switch or Windows permissions).", error),
        Some(code) => format!("{} (Windows error 0x{:X}).", error, code as u32),
        None => error.to_string(),
    }
}

fn run(src: &Path, target: &Path, size: u64, archive: bool, plan: &Option<pkg::Plan>, c: &Cfg, sh: &Shared) -> io::Result<bool> {
    if archive {
        let source_root = fs::canonicalize(src)?;
        let mut parent = target.parent().unwrap_or_else(|| Path::new("."));
        while !parent.exists() {
            parent = parent.parent().ok_or_else(|| io::Error::other("destination parent does not exist"))?;
        }
        let destination_parent = fs::canonicalize(parent)?;
        if destination_parent.starts_with(&source_root) {
            return Err(io::Error::other("destination is inside the source folder; choose a separate target"));
        }
    }
    if archive || plan.is_some() {
        let manifest = archive.then(|| target.with_extension("manifest.json"));
        let conflict = target.exists() || manifest.as_ref().is_some_and(|p| p.exists());
        let policy = if conflict && c.policy == Policy::Ask {
            ask(sh, target.display().to_string())?
        } else {
            c.policy
        };
        if conflict {
            match policy {
                Policy::Skip => {
                    sh.done.fetch_add(size, Relaxed);
                    return Ok(false);
                }
                Policy::Resume if target.exists() && (plan.is_some() || manifest.as_ref().is_some_and(|p| p.exists())) => {
                    sh.done.fetch_add(size, Relaxed);
                    return Ok(false);
                }
                Policy::Rename => {
                    let renamed = unique(target);
                    return match plan {
                        Some(p) => pkg::create(p, &renamed, sh).map(|_| true),
                        None => pack(src, &renamed, sh, c),
                    };
                }
                _ => {}
            }
        }
        return match plan {
            Some(p) => pkg::create(p, target, sh).map(|_| true),
            None => pack(src, target, sh, c),
        };
    }
    copy(src, target, size, c.policy, sh)
}

#[allow(clippy::too_many_arguments)]
fn send(dev: &str, mtp: &mut Option<Mtp>, src: &Path, rel: &Path, size: u64, archive: bool, plan: &Option<pkg::Plan>, c: &Cfg, sh: &Shared) -> io::Result<bool> {
    if mtp.is_none() {
        *mtp = Some(Mtp::open(dev)?);
    }
    let m = mtp.as_mut().unwrap();
    if archive || plan.is_some() {
        let tmp = std::env::temp_dir().join("swiftcarry_stage").join(rel);
        run(src, &tmp, size, archive, plan, c, sh)?;
        let mut files = vec![tmp];
        if archive {
            files.push(files[0].with_extension("manifest.json"));
        }
        let mut res = Ok(true);
        for f in &files {
            if res.is_ok() {
                res = m.put(f, "");
            }
            let _ = fs::remove_file(f);
        }
        res
    } else {
        let dir = rel.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        let ok = m.put(src, &dir)?;
        sh.done.fetch_add(size, Relaxed);
        Ok(ok)
    }
}

fn unique(p: &Path) -> PathBuf {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (1..)
        .map(|n| p.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|c| !c.exists())
        .unwrap()
}

fn ask(sh: &Shared, name: String) -> io::Result<Policy> {
    let _gate = sh.gate.lock().unwrap();
    if sh.cancelled.load(Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
    }
    if let Some(p) = *sh.all.lock().unwrap() {
        return Ok(p);
    }
    *sh.pending.lock().unwrap() = Some(name);
    let mut reply = sh.reply.lock().unwrap();
    while reply.is_none() {
        if sh.cancelled.load(Relaxed) {
            *sh.pending.lock().unwrap() = None;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
        }
        let waited = sh.cv.wait_timeout(reply, std::time::Duration::from_millis(200)).unwrap();
        reply = waited.0;
    }
    let (policy, all) = reply.take().unwrap();
    *sh.pending.lock().unwrap() = None;
    if all {
        *sh.all.lock().unwrap() = Some(policy);
    }
    Ok(policy)
}

fn copy(src: &Path, target: &Path, size: u64, policy: Policy, sh: &Shared) -> io::Result<bool> {
    if let Some(p) = target.parent() {
        fs::create_dir_all(p)?;
    }
    // Never replace the source when it is also the selected destination.
    if target.exists() && fs::canonicalize(src)? == fs::canonicalize(target)? {
        return Err(io::Error::other("source and destination are the same file"));
    }
    let mut target = target.to_path_buf();
    let policy = if policy == Policy::Ask && target.exists() { ask(sh, target.display().to_string())? } else { policy };
    if target.exists() {
        match policy {
            Policy::Skip => {
                sh.done.fetch_add(size, Relaxed);
                return Ok(false);
            }
            Policy::Resume if fs::metadata(&target)?.len() == size => {
                sh.done.fetch_add(size, Relaxed);
                return Ok(false);
            }
            Policy::Rename => target = unique(&target),
            _ => {}
        }
    }
    let mut part = target.clone().into_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    if part.exists() && fs::canonicalize(src)? == fs::canonicalize(&part)? {
        return Err(io::Error::other("source is the destination partial file"));
    }
    // A leftover part may belong to an older or entirely different source.
    // Only reuse it after checking every byte of the retained prefix.
    let candidate = fs::metadata(&part).map(|m| m.len()).unwrap_or(0).min(size).saturating_sub(BUF as u64);
    let off = if candidate > 0 && matching_prefix(src, &part, candidate)? { candidate } else { 0 };
    let mut r = File::open(src)?;
    r.seek(SeekFrom::Start(off))?;
    let mut w = OpenOptions::new().create(true).write(true).truncate(false).open(&part)?;
    w.set_len(off)?;
    w.seek(SeekFrom::Start(off))?;
    sh.done.fetch_add(off, Relaxed);
    let (mut buf, mut since) = (vec![0u8; BUF], 0u64);
    loop {
        if sh.cancelled.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
        }
        while sh.paused.load(Relaxed) {
            thread::sleep(std::time::Duration::from_millis(200));
            if sh.cancelled.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
            }
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        sh.done.fetch_add(n as u64, Relaxed);
        since += n as u64;
        if since >= SYNC_EVERY {
            w.sync_data()?;
            since = 0;
        }
    }
    w.sync_all()?;
    drop(w);
    if sh.cancelled.load(Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
    }
    // Commit the completed copy. std::fs::rename cannot replace an existing
    // destination on Windows, so use the native replace-existing operation when
    // needed. Unlike remove-then-rename, a failed commit never deletes the old
    // destination first.
    replace_completed_file(&part, &target)?;
    Ok(true)
}

#[cfg(windows)]
fn replace_completed_file(part: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH};

    let part_w: Vec<u16> = part.as_os_str().encode_wide().chain(Some(0)).collect();
    let target_w: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    let ok = unsafe { MoveFileExW(part_w.as_ptr(), target_w.as_ptr(), flags) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace_completed_file(part: &Path, target: &Path) -> io::Result<()> {
    fs::rename(part, target)
}

fn matching_prefix(src: &Path, part: &Path, mut remaining: u64) -> io::Result<bool> {
    let (mut source, mut partial) = (File::open(src)?, File::open(part)?);
    let (mut a, mut b) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    while remaining > 0 {
        let n = remaining.min(a.len() as u64) as usize;
        source.read_exact(&mut a[..n])?;
        partial.read_exact(&mut b[..n])?;
        if a[..n] != b[..n] { return Ok(false); }
        remaining -= n as u64;
    }
    Ok(true)
}

fn pack(src: &Path, target: &Path, sh: &Shared, c: &Cfg) -> io::Result<bool> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    if let Some(p) = target.parent() {
        fs::create_dir_all(p)?;
    }
    // Build both outputs under private temporary names so failed compression
    // cannot leave a truncated archive that appears to be complete.
    let id = NEXT.fetch_add(1, Relaxed);
    let suffix = format!(".{}.{}.part", std::process::id(), id);
    let mut archive_part = target.as_os_str().to_os_string();
    archive_part.push(&suffix);
    let archive_part = PathBuf::from(archive_part);
    let manifest = target.with_extension("manifest.json");
    let mut manifest_part = manifest.as_os_str().to_os_string();
    manifest_part.push(&suffix);
    let manifest_part = PathBuf::from(manifest_part);
    let result = (|| {
        let enc = zstd::Encoder::new(File::create(&archive_part)?, 1)?.auto_finish();
        let mut tb = tar::Builder::new(enc);
        let mut names = Vec::new();
        for (f, size) in files(src, c)? {
            if sh.cancelled.load(Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
            }
            let rel = f.strip_prefix(src).unwrap();
            tb.append_path_with_name(&f, rel)?;
            sh.done.fetch_add(size, Relaxed);
            names.push(rel.to_string_lossy().replace('\\', "/"));
        }
        tb.finish()?;
        let value = serde_json::json!({
            "format": "swiftcarry-tar-zst-v1",
            "name": src.file_name().map(|n| n.to_string_lossy().to_string()),
            "files": names,
        });
        fs::write(&manifest_part, value.to_string())?;
        if sh.cancelled.load(Relaxed) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "transfer canceled"));
        }
        replace_completed_file(&archive_part, target)?;
        replace_completed_file(&manifest_part, &manifest)?;
        Ok(true)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&archive_part);
        let _ = fs::remove_file(&manifest_part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_destination_entries_are_rejected_case_insensitively() {
        let engine = Engine::default();
        engine.push(PathBuf::from("one"), PathBuf::from("Folder/File.txt"), 10, false, None);
        engine.push(PathBuf::from("two"), PathBuf::from("folder/file.TXT"), 20, false, None);
        let items = engine.sh.items.lock().unwrap();
        assert_eq!(items.len(), 2);
        assert!(matches!(&items[1].state, State::Failed(_)));
        assert_eq!(engine.sh.total.load(Relaxed), 10);
    }

    #[test]
    fn clear_finished_removes_only_terminal_successes_and_resets_progress() {
        let engine = Engine::default();
        engine.push(PathBuf::from("done"), PathBuf::from("done.bin"), 20, false, None);
        engine.push(PathBuf::from("failed"), PathBuf::from("failed.bin"), 10, false, None);
        {
            let mut items = engine.sh.items.lock().unwrap();
            items[0].state = State::Done;
            items[1].state = State::Failed("failed".into());
        }
        engine.sh.done.store(20, Relaxed);
        assert!(engine.clear_finished());
        let items = engine.sh.items.lock().unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].state, State::Failed("failed".into()));
        assert_eq!(engine.sh.done.load(Relaxed), 0);
        assert_eq!(engine.sh.total.load(Relaxed), 10);
    }

    #[test]
    fn cancel_all_marks_queued_items_and_signals_active_workers() {
        let engine = Engine::default();
        engine.push(PathBuf::from("source"), PathBuf::from("file.txt"), 8, false, None);
        engine.cancel_all();
        assert!(engine.sh.cancelled.load(Relaxed));
        assert_eq!(engine.sh.items.lock().unwrap()[0].state, State::Canceled);
        assert_eq!(engine.sh.done.load(Relaxed), 8);
    }

    #[test]
    fn retry_incomplete_requeues_only_failed_work_and_recalculates_progress() {
        let engine = Engine::default();
        engine.push(PathBuf::from("failed"), PathBuf::from("failed.bin"), 10, false, None);
        engine.push(PathBuf::from("done"), PathBuf::from("done.bin"), 20, false, None);
        {
            let mut items = engine.sh.items.lock().unwrap();
            items[0].state = State::Failed("temporary error".into());
            items[1].state = State::Done;
        }
        engine.sh.done.store(4, Relaxed);
        assert_eq!(engine.retry_incomplete(), 1);
        assert_eq!(engine.sh.items.lock().unwrap()[0].state, State::Queued);
        assert_eq!(engine.sh.done.load(Relaxed), 20);
        assert_eq!(engine.sh.total.load(Relaxed), 30);
    }

    #[test]
    fn removing_queued_items_does_not_leave_them_copyable() {
        let engine = Engine::default();
        engine.push(PathBuf::from("source"), PathBuf::from("file.txt"), 8, false, None);
        assert!(engine.remove_queued(0));
        assert!(!engine.remove_queued(0));
        assert_eq!(engine.sh.items.lock().unwrap()[0].state, State::Removed);
        assert_eq!(engine.sh.done.load(Relaxed), 8);
    }

    #[test]
    fn extension_and_size_filters_are_case_insensitive_and_bounded() {
        let cfg = Cfg {
            include_extensions: "mkv, .mp4".into(),
            exclude_extensions: "tmp".into(),
            min_size_bytes: 10,
            max_size_bytes: 100,
            ..Cfg::default()
        };
        assert!(file_allowed(Path::new("EPISODE.MKV"), 10, &cfg));
        assert!(!file_allowed(Path::new("episode.avi"), 20, &cfg));
        assert!(!file_allowed(Path::new("episode.mkv"), 9, &cfg));
        assert!(!file_allowed(Path::new("episode.mkv"), 101, &cfg));
        assert!(!file_allowed(Path::new("episode.tmp"), 20, &cfg));
    }

    #[test]
    fn prefix_comparison_detects_stale_parts() {
        let dir = std::env::temp_dir().join(format!("swiftcarry-prefix-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("source");
        let part = dir.join("partial");
        fs::write(&src, b"abcdef").unwrap();
        fs::write(&part, b"abcxyz").unwrap();
        assert!(matching_prefix(&src, &part, 3).unwrap());
        assert!(!matching_prefix(&src, &part, 6).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn compressed_transfer_writes_archive_and_manifest() {
        let dir = std::env::temp_dir().join(format!("swiftcarry-pack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let source = dir.join("source");
        fs::create_dir_all(source.join("season" )).unwrap();
        fs::write(source.join("season/episode01.mkv"), b"sample-video-bytes").unwrap();
        let archive = dir.join("source.tar.zst");
        let shared = Shared::default();
        assert!(pack(&source, &archive, &shared, &Cfg::default()).unwrap());
        assert!(archive.is_file());
        let manifest: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("source.tar.manifest.json")).unwrap()).unwrap();
        assert_eq!(manifest["format"], "swiftcarry-tar-zst-v1");
        assert_eq!(manifest["files"][0], "season/episode01.mkv");
        assert_eq!(shared.done.load(Relaxed), b"sample-video-bytes".len() as u64);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn compressed_output_cannot_be_written_inside_source_tree() {
        let dir = std::env::temp_dir().join(format!("swiftcarry-recursive-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let source = dir.join("source");
        let destination = source.join("backup");
        fs::create_dir_all(&destination).unwrap();
        let error = run(&source, &destination.join("source.tar.zst"), 0, true, &None, &Cfg::default(), &Shared::default()).unwrap_err();
        assert!(error.to_string().contains("inside the source folder"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn archive_skip_policy_preserves_existing_archive_pair() {
        let dir = std::env::temp_dir().join(format!("swiftcarry-skip-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let source = dir.join("source");
        fs::create_dir_all(&source).unwrap();
        fs::write(source.join("episode.mkv"), b"new").unwrap();
        let target = dir.join("source.tar.zst");
        let manifest = target.with_extension("manifest.json");
        fs::write(&target, b"existing archive").unwrap();
        fs::write(&manifest, b"existing manifest").unwrap();
        let shared = Shared::default();
        let cfg = Cfg { policy: Policy::Skip, ..Cfg::default() };
        assert!(!run(&source, &target, 3, true, &None, &cfg, &shared).unwrap());
        assert_eq!(fs::read(&target).unwrap(), b"existing archive");
        assert_eq!(fs::read(&manifest).unwrap(), b"existing manifest");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn write_protected_error_has_specific_guidance() {
        let message = explain_io_error(&io::Error::from_raw_os_error(19));
        assert!(message.contains("write-protected"));
    }

    #[test]
    fn dirty_volume_error_has_safe_actionable_advice() {
        let error = io::Error::from_raw_os_error(6851);
        let message = explain_io_error(&error);
        assert!(message.contains("0x80071AC3"));
        assert!(message.contains("chkdsk X: /f"));
        assert!(message.contains("back up"));
    }
}
