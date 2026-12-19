use crate::ps;
use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

const SCRIPT: &str = r#"[Console]::InputEncoding = New-Object Text.UTF8Encoding $false
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$sh = New-Object -ComObject Shell.Application
$dev = $sh.NameSpace(17).Items() | ?{ $_.Name -eq $env:SC_DEV } | select -First 1
$root = ($dev.GetFolder.Items() | select -First 1).GetFolder
$cache = @{}
function FindItem($d, $name) {
  $d.Items() | ?{ $_.Name -eq $name -or $_.Name -eq [IO.Path]::GetFileNameWithoutExtension($name) } | select -First 1
}
function GoDir($rel) {
  $cur = $root; $key = ''
  foreach ($p in ($rel -split '\\' | ?{ $_ })) {
    $key += '\' + $p
    if (-not $cache.ContainsKey($key)) {
      $it = $cur.Items() | ?{ $_.Name -eq $p } | select -First 1
      if (-not $it) { $cur.NewFolder($p); $it = $cur.Items() | ?{ $_.Name -eq $p } | select -First 1 }
      $cache[$key] = $it.GetFolder
    }
    $cur = $cache[$key]
  }
  $cur
}
while (($l = [Console]::In.ReadLine()) -ne $null) {
  $f = $l.Split("`t")
  try {
    $src = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($f[0]))
    $rel = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($f[1]))
    $d = GoDir $rel
    $name = [IO.Path]::GetFileName($src); $len = (Get-Item -LiteralPath $src).Length
    if (FindItem $d $name) { 'SKIP'; continue }
    $d.CopyHere($src, 20)
    $max = 5 * (30 + [int]($len / 2MB)); $n = 0
    while ($n -lt $max) {
      $it = FindItem $d $name
      if ($it -and $it.Size -eq $len) { break }
      Start-Sleep -Milliseconds 200; $n++
    }
    if ($n -ge $max) { 'ERR timeout' } else { 'OK' }
  } catch { 'ERR ' + $_.Exception.Message }
}
"#;

pub fn devices() -> Vec<String> {
    ps::run("(New-Object -ComObject Shell.Application).NameSpace(17).Items()|?{-not $_.IsFileSystem}|%{$_.Name}")
        .map(|s| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
        .unwrap_or_default()
}

pub struct Mtp {
    child: Child,
    w: ChildStdin,
    r: BufReader<ChildStdout>,
}

impl Mtp {
    pub fn open(dev: &str) -> io::Result<Self> {
        let f = std::env::temp_dir().join("swiftcarry_mtp.ps1");
        fs::write(&f, SCRIPT)?;
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&f)
            .env("SC_DEV", dev)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()?;
        let w = child.stdin.take().ok_or_else(|| io::Error::other("no stdin"))?;
        let r = BufReader::new(child.stdout.take().ok_or_else(|| io::Error::other("no stdout"))?);
        Ok(Self { child, w, r })
    }

    pub fn put(&mut self, src: &Path, dir: &str) -> io::Result<bool> {
        let src = src.to_string_lossy();
        let encode = |s: &str| {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
        };
        writeln!(self.w, "{}\t{}", encode(&src), encode(dir))?;
        self.w.flush()?;
        let mut l = String::new();
        if self.r.read_line(&mut l)? == 0 {
            return Err(io::Error::other("phone helper closed"));
        }
        match l.trim() {
            "OK" => Ok(true),
            "SKIP" => Ok(false),
            e => Err(io::Error::other(e.to_string())),
        }
    }
}

impl Drop for Mtp {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}
