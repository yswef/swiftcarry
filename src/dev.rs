use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    time::Instant,
};

pub fn speed(dir: &Path) -> io::Result<(f64, f64)> {
    let f = dir.join(".sc_bench");
    let chunk = vec![0xA5u8; 1 << 20];
    let t = Instant::now();
    {
        let mut w = File::create(&f)?;
        for _ in 0..64 {
            w.write_all(&chunk)?;
        }
        w.sync_all()?;
    }
    let write = 64.0 / t.elapsed().as_secs_f64();
    let t = Instant::now();
    let mut r = File::open(&f)?;
    let mut b = vec![0u8; 1 << 20];
    while r.read(&mut b)? > 0 {}
    let read = 64.0 / t.elapsed().as_secs_f64();
    fs::remove_file(&f)?;
    Ok((write, read))
}

fn small_files_ms(dir: &Path) -> io::Result<f64> {
    let d = dir.join(".sc_small");
    fs::create_dir_all(&d)?;
    let t = Instant::now();
    for i in 0..200 {
        fs::write(d.join(i.to_string()), [0u8; 4096])?;
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / 200.0;
    fs::remove_dir_all(&d)?;
    Ok(ms)
}

pub fn report(dir: &Path) -> String {
    let (w, r) = speed(dir).unwrap_or((0.0, 0.0));
    let ms = small_files_ms(dir).unwrap_or(0.0);
    let port = if w >= 100.0 { "USB 3.x or fast disk" } else if w >= 15.0 { "likely USB 2.0" } else { "slow flash or bad port" };
    let unc = dir.to_string_lossy().starts_with("\\\\");
    let mut tips = Vec::new();
    if w < 40.0 {
        tips.push("Write speed is low: try another USB port (blue = 3.0) or a faster flash drive.");
    }
    if ms > 15.0 {
        tips.push("Small-file latency is high: real-time antivirus scanning or slow flash metadata. Prefer compressed mode.");
    }
    if unc {
        tips.push("Target is a network path: SMB latency dominates, keep thread count low.");
    }
    let v = serde_json::json!({
        "target": dir.to_string_lossy(),
        "computer": std::env::var("COMPUTERNAME").unwrap_or_default(),
        "cpu_threads": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
        "write_mb_s": (w * 10.0).round() / 10.0,
        "read_mb_s_cached": (r * 10.0).round() / 10.0,
        "small_file_ms": (ms * 10.0).round() / 10.0,
        "port_class": port,
        "network_target": unc,
        "recommendations": tips,
    });
    let s = serde_json::to_string_pretty(&v).unwrap();
    if let Some(p) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("report.json"))) {
        let _ = fs::write(p, &s);
    }
    s
}
