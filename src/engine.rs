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
}

impl Default for Cfg {
    fn default() -> Self {
        Self { policy: Policy::Ask, filter: true, organize: true, compress: false, phone: false, pkg_data: true, threads: 3 }
    }
}

#[derive(Clone, PartialEq)]
pub enum State {
    Queued,
    Copying,
    Done,
    Skipped,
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

fn files(dir: &Path, filter: bool) -> Vec<(PathBuf, u64)> {
    WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && !(filter && is_junk(e.path())))
        .map(|e| (e.path().to_path_buf(), e.metadata().map(|m| m.len()).unwrap_or(0)))
        .collect()
}

impl Engine {
    fn push(&self, src: PathBuf, rel: PathBuf, size: u64, archive: bool, pkg: Option<pkg::Plan>) {
        let mut items = self.sh.items.lock().unwrap();
        self.sh.queue.lock().unwrap().push_back(items.len());
        self.sh.total.fetch_add(size, Relaxed);
        items.push(Item { src, rel, size, archive, pkg, state: State::Queued });
    }

    fn fail(&self, p: &Path, msg: String) {
        let rel = p.file_name().map(PathBuf::from).unwrap_or_default();
        self.sh.items.lock().unwrap().push(Item { src: p.to_path_buf(), rel, size: 0, archive: false, pkg: None, state: State::Failed(msg) });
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
                let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                let rel = match p.parent().and_then(|d| d.file_name()) {
                    Some(parent) if c.organize => Path::new(parent).join(name),
                    _ => PathBuf::from(name),
                };
                self.push(p.clone(), rel, size, false, None);
            } else if p.is_dir() {
                let list = files(p, c.filter);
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

    pub fn cancel_queued(&self) {
        for it in self.sh.items.lock().unwrap().iter_mut() {
            if it.state == State::Queued {
                it.state = State::Skipped;
                self.sh.done.fetch_add(it.size, Relaxed);
            }
        }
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
        while sh.paused.load(Relaxed) {
            thread::sleep(std::time::Duration::from_millis(200));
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
            Err(e) => State::Failed(e.to_string()),
        };
    }
    sh.running.fetch_sub(1, Relaxed);
}

fn run(src: &Path, target: &Path, size: u64, archive: bool, plan: &Option<pkg::Plan>, c: &Cfg, sh: &Shared) -> io::Result<bool> {
    match plan {
        Some(p) => pkg::create(p, target, sh).map(|_| true),
        None if archive => pack(src, target, sh, c.filter),
        None => copy(src, target, size, c.policy, sh),
    }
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

fn ask(sh: &Shared, name: String) -> Policy {
    let _gate = sh.gate.lock().unwrap();
    if let Some(p) = *sh.all.lock().unwrap() {
        return p;
    }
    *sh.pending.lock().unwrap() = Some(name);
    let mut r = sh.reply.lock().unwrap();
    while r.is_none() {
        r = sh.cv.wait(r).unwrap();
    }
    let (p, all) = r.take().unwrap();
    *sh.pending.lock().unwrap() = None;
    if all {
        *sh.all.lock().unwrap() = Some(p);
    }
    p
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
    let policy = if policy == Policy::Ask && target.exists() { ask(sh, target.display().to_string()) } else { policy };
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
        while sh.paused.load(Relaxed) {
            thread::sleep(std::time::Duration::from_millis(200));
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
    if target.exists() {
        fs::remove_file(&target)?;
    }
    fs::rename(&part, &target)?;
    Ok(true)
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

fn pack(src: &Path, target: &Path, sh: &Shared, filter: bool) -> io::Result<bool> {
    if let Some(p) = target.parent() {
        fs::create_dir_all(p)?;
    }
    let enc = zstd::Encoder::new(File::create(target)?, 1)?.auto_finish();
    let mut tb = tar::Builder::new(enc);
    let mut names = Vec::new();
    for (f, size) in files(src, filter) {
        let rel = f.strip_prefix(src).unwrap();
        tb.append_path_with_name(&f, rel)?;
        sh.done.fetch_add(size, Relaxed);
        names.push(rel.to_string_lossy().replace('\\', "/"));
    }
    tb.finish()?;
    let manifest = serde_json::json!({
        "format": "swiftcarry-tar-zst-v1",
        "name": src.file_name().map(|n| n.to_string_lossy().to_string()),
        "files": names,
    });
    fs::write(target.with_extension("manifest.json"), manifest.to_string())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
