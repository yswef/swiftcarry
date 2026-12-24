#![windows_subsystem = "windows"]
mod dev;
mod devices;
mod engine;
mod filter;
mod mtp;
mod pkg;
mod ps;
mod settings;

use eframe::egui;
use engine::{Cfg, Engine, Policy, State};
use settings::Settings;
use std::{
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, Arc, Mutex},
    time::{Duration, Instant},
};

fn main() -> eframe::Result {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([780.0, 600.0]).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("SwiftCarry", opts, Box::new(|_| Ok(Box::new(App::new()))))
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{bytes} B") } else { format!("{value:.1} {}", UNITS[unit]) }
}

struct App {
    eng: Engine,
    cfg: Settings,
    dest: String,
    drives: Vec<String>,
    pin: String,
    dev_out: String,
    tick: (Instant, u64),
    speed: f64,
    all: bool,
    mins: String,
    deadline: Option<Instant>,
    mtp: Arc<Mutex<Vec<String>>>,
    status: Arc<Mutex<String>>,
    queue_search: String,
    target_check: String,
    started: bool,
    available_space: Option<u64>,
    checked_target: String,
}

impl App {
    fn new() -> Self {
        let drives = devices::target_drives();
        let mut app = App {
            eng: Engine::default(),
            cfg: Settings::load(),
            dest: devices::removable_drives().first().cloned().unwrap_or_default(),
            drives,
            pin: String::new(),
            dev_out: String::new(),
            tick: (Instant::now(), 0),
            speed: 0.0,
            all: false,
            mins: String::new(),
            deadline: None,
            mtp: Default::default(),
            status: Default::default(),
            queue_search: String::new(),
            target_check: String::new(),
            started: false,
            available_space: None,
            checked_target: String::new(),
        };
        app.refresh_mtp();
        app.add(std::env::args_os().skip(1).map(PathBuf::from).collect());
        app
    }

    fn refresh_mtp(&self) {
        let m = self.mtp.clone();
        std::thread::spawn(move || {
            *m.lock().unwrap() = mtp::devices().into_iter().map(|n| format!("mtp:{n}")).collect();
        });
    }

    fn add(&mut self, paths: Vec<PathBuf>) {
        self.eng.add(&paths, &self.cfg.cfg);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.add(dropped);
        }
        let paste = ctx.input(|i| {
            i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))) || (i.modifiers.ctrl && i.key_pressed(egui::Key::V))
        });
        if paste {
            if let Ok(list) = clipboard_win::get_clipboard::<Vec<String>, _>(clipboard_win::formats::FileList) {
                self.add(list.into_iter().map(PathBuf::from).collect());
            }
        }
        let open_files = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::O));
        if open_files {
            if let Some(paths) = rfd::FileDialog::new().pick_files() { self.add(paths); }
        }
        let refresh_targets = ctx.input(|i| i.key_pressed(egui::Key::F5));
        if refresh_targets {
            self.drives = devices::target_drives();
            self.refresh_mtp();
        }
        let cancel_queued = ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::C));
        if cancel_queued {
            self.eng.cancel_all();
            self.started = false;
            self.eng.sh.paused.store(false, Relaxed);
        }
        if !self.checked_target.is_empty() && self.checked_target != self.dest {
            self.checked_target.clear();
            self.available_space = None;
            self.target_check.clear();
        }
        if self.started && !self.dest.is_empty() {
            self.eng.pump(Path::new(&self.dest), &self.cfg.cfg);
        }

        let sh = self.eng.sh.clone();
        ctx.set_visuals(if self.cfg.cfg.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() });
        let (done, total) = (sh.done.load(Relaxed), sh.total.load(Relaxed));
        let dt = self.tick.0.elapsed().as_secs_f64();
        if dt > 0.5 {
            let inst = done.saturating_sub(self.tick.1) as f64 / dt / 1048576.0;
            self.speed = self.speed * 0.5 + inst * 0.5;
            self.tick = (Instant::now(), done);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SwiftCarry");
            let destination_locked = self.eng.is_running() || sh.items.lock().unwrap().iter().any(|item| item.state == State::Copying);
            ui.horizontal(|ui| {
                ui.label("Target drive / folder");
                if destination_locked {
                    ui.label(&self.dest);
                    ui.label("(locked while a transfer is active)");
                } else {
                    let all: Vec<String> = self.drives.iter().cloned().chain(self.mtp.lock().unwrap().clone()).collect();
                    egui::ComboBox::from_id_salt("drv").selected_text(&self.dest).show_ui(ui, |ui| {
                        for d in all {
                            ui.selectable_value(&mut self.dest, d.clone(), d);
                        }
                    });
                    if ui.button("Refresh").clicked() {
                        self.drives = devices::target_drives();
                        if self.dest.is_empty() {
                            self.dest = devices::removable_drives().first().cloned().unwrap_or_default();
                        }
                        self.refresh_mtp();
                    }
                    if ui.button("Browse…").clicked() {
                        if let Some(folder) = rfd::FileDialog::new().set_title("Choose destination folder").pick_folder() {
                            self.dest = folder.display().to_string();
                        }
                    }
                    ui.text_edit_singleline(&mut self.dest);
                    if ui.button("Check target").clicked() {
                        self.checked_target = self.dest.clone();
                        if self.dest.trim().is_empty() {
                            self.available_space = None;
                            self.target_check = "Choose a destination first.".into();
                        } else if self.dest.starts_with("mtp:") {
                            self.available_space = None;
                            self.target_check = "Phone target selected; filesystem capacity checks are unavailable for MTP.".into();
                        } else {
                            let target = Path::new(&self.dest);
                            match devices::free_bytes(target) {
                                Ok(free) => {
                                    self.available_space = Some(free);
                                    self.target_check = match devices::writable_folder(target) {
                                        Ok(()) => format!("Writable · {} free", format_bytes(free)),
                                        Err(error) => format!("Target check failed: {error}"),
                                    };
                                }
                                Err(error) => {
                                    self.available_space = None;
                                    self.target_check = format!("Target check failed: {error}");
                                }
                            }
                        }
                    }
                }
            });
            if !self.target_check.is_empty() {
                ui.label(&self.target_check);
            }
            egui::CollapsingHeader::new("USB / disk error help").show(ui, |ui| {
                ui.label("A dirty-volume error (0x80071AC3) is reported by Windows; SwiftCarry cannot safely repair a failing drive automatically.");
                ui.label("Stop other file operations, safely eject and reconnect the drive, then back up any readable files.");
                ui.label("If the error remains, open Command Prompt as administrator and run: chkdsk X: /f (replace X with the drive letter). This may require dismounting the volume.");
                ui.label("For repeated errors, try another USB port/cable/computer. Do not format the drive unless you have a verified backup.");
            });
            ui.horizontal(|ui| {
                if ui.button("Add files").clicked() {
                    if let Some(f) = rfd::FileDialog::new().pick_files() {
                        self.add(f);
                    }
                }
                if ui.button("Add folder").clicked() {
                    if let Some(f) = rfd::FileDialog::new().pick_folder() {
                        self.add(vec![f]);
                    }
                }
                if ui.button("Restore game package").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("SwiftCarry package", &["scpkg"]).pick_file() {
                        if let Some(d) = rfd::FileDialog::new().set_title("Install into folder").pick_folder() {
                            let st = self.status.clone();
                            *st.lock().unwrap() = "Restoring...".into();
                            std::thread::spawn(move || {
                                let r = match pkg::restore(&f, &d) {
                                    Ok(p) => format!("Restored to {}", p.display()),
                                    Err(e) => format!("Restore failed: {e}"),
                                };
                                *st.lock().unwrap() = r;
                            });
                        }
                    }
                }
                if !self.started && ui.add_enabled(!self.eng.is_running(), egui::Button::new("Start transfers")).clicked() {
                    sh.cancelled.store(false, Relaxed);
                    self.started = true;
                }
                let retryable = sh.items.lock().unwrap().iter().any(|item| matches!(&item.state, State::Failed(_) | State::Canceled));
                if !self.started && retryable && ui.add_enabled(!self.eng.is_running(), egui::Button::new("Retry incomplete")).clicked() {
                    if self.eng.retry_incomplete() > 0 {
                        sh.paused.store(false, Relaxed);
                        self.started = true;
                    }
                }
                if self.started {
                    let paused = sh.paused.load(Relaxed);
                    if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                        sh.paused.store(!paused, Relaxed);
                    }
                }
                if ui.button("Cancel transfers").clicked() {
                    self.eng.cancel_all();
                    sh.paused.store(false, Relaxed);
                    self.started = false;
                }
                ui.label("Drop files · Ctrl+V paste · Ctrl+O add · F5 refresh · Ctrl+Shift+C cancel");
            });

            let frac = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            ui.add(egui::ProgressBar::new(frac.clamp(0.0, 1.0)).show_percentage());
            if self.available_space.is_some_and(|free| total.saturating_sub(done) > free) {
                ui.colored_label(egui::Color32::from_rgb(230, 70, 60), format!("Warning: queued source data is about {} (uncompressed estimate); target has only {} free.", format_bytes(total.saturating_sub(done)), format_bytes(self.available_space.unwrap_or_default())));
            }
            let (n_done, n_skipped, n_canceled, n_removed, n_queued, n_all, n_failed, n_active) = {
                let it = sh.items.lock().unwrap();
                (
                    it.iter().filter(|i| i.state == State::Done).count(),
                    it.iter().filter(|i| i.state == State::Skipped).count(),
                    it.iter().filter(|i| i.state == State::Canceled).count(),
                    it.iter().filter(|i| i.state == State::Removed).count(),
                    it.iter().filter(|i| i.state == State::Queued).count(),
                    it.len(),
                    it.iter().filter(|i| matches!(i.state, State::Failed(_))).count(),
                    it.iter().filter(|i| i.state == State::Copying).count(),
                )
            };
            let eta = if self.speed > 0.1 { (total.saturating_sub(done) as f64 / 1048576.0 / self.speed) as u64 } else { 0 };
            ui.label(format!("{:.1} MB/s | ETA {}:{:02} | {}/{} done | {} skipped | {} canceled | {} removed | {} queued | {} active | {} failed", self.speed, eta / 60, eta % 60, n_done, n_all, n_skipped, n_canceled, n_removed, n_queued, n_active, n_failed));
            if n_all > 0 && n_queued == 0 && n_active == 0 {
                ui.label(format!("Queue settled: {} completed, {} skipped, {} canceled, {} removed, {} failed.", n_done, n_skipped, n_canceled, n_removed, n_failed));
            }
            if n_done + n_skipped + n_canceled + n_removed > 0 && ui.add_enabled(!self.eng.is_running() && n_queued == 0, egui::Button::new("Clear finished items")).clicked() {
                self.eng.clear_finished();
            }
            if n_all == 0 {
                ui.label("Your queue is empty. Add files or a folder, or drag items into this window.");
                ui.horizontal(|ui| {
                    if ui.button("Add files to queue").clicked() {
                        if let Some(paths) = rfd::FileDialog::new().pick_files() { self.add(paths); }
                    }
                    if ui.button("Add a folder").clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() { self.add(vec![path]); }
                    }
                });
            }
            let status = self.status.lock().unwrap().clone();
            if !status.is_empty() {
                ui.label(status);
            }
            ui.horizontal(|ui| {
                ui.label("Session minutes left");
                ui.add(egui::TextEdit::singleline(&mut self.mins).desired_width(50.0));
                if ui.button("Start timer").clicked() {
                    match self.mins.trim().parse::<u32>() {
                        Ok(m) if (1..=1440).contains(&m) => {
                            self.deadline = Instant::now().checked_add(Duration::from_secs(u64::from(m) * 60));
                        }
                        _ => *self.status.lock().unwrap() = "Enter a session length from 1 to 1440 minutes.".into(),
                    }
                }
                if ui.button("Stop").clicked() {
                    self.deadline = None;
                }
            });
            if let Some(d) = self.deadline {
                let left = d.saturating_duration_since(Instant::now()).as_secs();
                let msg = format!("Session {}:{:02} left | copy needs {}:{:02}", left / 60, left % 60, eta / 60, eta % 60);
                if n_queued + n_active > 0 && eta > left {
                    let fit = self.speed * left as f64;
                    ui.colored_label(egui::Color32::from_rgb(230, 70, 60), format!("{msg} | will NOT finish, about {fit:.0} MB fit"));
                } else {
                    ui.label(msg);
                }
            }

            let mut changed = false;
            let mut reset_settings = false;
            let mut export_settings = false;
            let mut import_settings = false;
            egui::CollapsingHeader::new("Settings").show(ui, |ui| {
                let c = &mut self.cfg.cfg;
                changed |= ui.checkbox(&mut c.dark_mode, "Dark theme").changed();
                changed |= ui.checkbox(&mut c.compress, "Compressed mode (tar + zstd per folder)").changed();
                changed |= ui.checkbox(&mut c.organize, "Put each file inside its source folder name").changed();
                changed |= ui.checkbox(&mut c.filter, "Ignore .ico .jpg .png desktop.ini thumbs.db").changed();
                changed |= ui.checkbox(&mut c.phone, "Phone target (MTP): single queue").changed();
                changed |= ui.checkbox(&mut c.pkg_data, "Include saves and user data when dropping a game shortcut").changed();
                changed |= ui.add(egui::Slider::new(&mut c.threads, 1..=8).text("Parallel copies (USB flash)")).changed();
                ui.horizontal(|ui| {
                    ui.label("Include extensions (comma-separated; blank = all)");
                    changed |= ui.text_edit_singleline(&mut c.include_extensions).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Exclude extensions");
                    changed |= ui.text_edit_singleline(&mut c.exclude_extensions).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Minimum size (MB; 0 = off)");
                    let mut minimum = c.min_size_bytes / (1024 * 1024);
                    if ui.add(egui::DragValue::new(&mut minimum).range(0..=1_000_000)).changed() {
                        c.min_size_bytes = minimum.saturating_mul(1024 * 1024);
                        changed = true;
                    }
                    ui.label("Maximum size (MB; 0 = off)");
                    let mut maximum = c.max_size_bytes / (1024 * 1024);
                    if ui.add(egui::DragValue::new(&mut maximum).range(0..=1_000_000)).changed() {
                        c.max_size_bytes = maximum.saturating_mul(1024 * 1024);
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Export settings…").clicked() { export_settings = true; }
                    if ui.button("Import settings…").clicked() { import_settings = true; }
                    if ui.button("Reset settings to defaults").clicked() { reset_settings = true; }
                });
                ui.horizontal(|ui| {
                    ui.label("If file exists");
                    for (p, n) in [(Policy::Ask, "Ask"), (Policy::Resume, "Resume"), (Policy::Replace, "Replace"), (Policy::Skip, "Skip"), (Policy::Rename, "Rename")] {
                        changed |= ui.selectable_value(&mut c.policy, p, n).changed();
                    }
                });
            });
            if export_settings {
                if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("swiftcarry-settings.json").save_file() {
                    let result = serde_json::to_vec_pretty(&self.cfg)
                        .map_err(|error| error.to_string())
                        .and_then(|bytes| std::fs::write(path, bytes).map_err(|error| error.to_string()));
                    match result {
                        Ok(()) => *self.status.lock().unwrap() = "Settings exported.".into(),
                        Err(error) => *self.status.lock().unwrap() = format!("Settings export failed: {error}"),
                    }
                }
            }
            if import_settings {
                if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                    match std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<Settings>(&text).ok()) {
                        Some(mut settings) => {
                            settings.cfg.threads = settings.cfg.threads.clamp(1, 8);
                            if settings.pin.trim().is_empty() || settings.pin.len() > 64 { settings.pin = Settings::default().pin; }
                            self.cfg = settings;
                            changed = true;
                            *self.status.lock().unwrap() = "Settings imported.".into();
                        }
                        None => *self.status.lock().unwrap() = "Settings import failed: invalid JSON or unsupported settings.".into(),
                    }
                }
            }
            if reset_settings {
                self.cfg.cfg = Cfg::default();
                changed = true;
            }
            if changed {
                *sh.all.lock().unwrap() = None;
                if let Err(error) = self.cfg.save() {
                    *self.status.lock().unwrap() = format!("Could not save settings: {error}");
                }
            }

            egui::CollapsingHeader::new("Developer").show(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.pin).password(true).hint_text("PIN"));
                if self.pin == self.cfg.pin {
                    ui.horizontal(|ui| {
                        if ui.button("Benchmark target").clicked() {
                            self.dev_out = match dev::speed(Path::new(&self.dest)) {
                                Ok((w, r)) => format!("write {w:.1} MB/s, read {r:.1} MB/s (read may be cached)"),
                                Err(e) => e.to_string(),
                            };
                        }
                        if ui.button("Environment report").clicked() {
                            self.dev_out = dev::report(Path::new(&self.dest));
                        }
                    });
                    ui.monospace(&self.dev_out);
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Queue");
                ui.add(egui::TextEdit::singleline(&mut self.queue_search).hint_text("Filter by path…").desired_width(220.0));
            });
            let query = self.queue_search.to_lowercase();
            let mut skip = None;
            let mut remove = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for (index, it) in sh.items.lock().unwrap().iter().enumerate().filter(|(_, it)| query.is_empty() || it.rel.to_string_lossy().to_lowercase().contains(&query)) {
                    ui.horizontal(|ui| {
                        let s = match &it.state {
                            State::Queued => "queued".to_string(),
                            State::Copying => "copying".into(),
                            State::Done => "done".into(),
                            State::Skipped => "skipped".into(),
                            State::Canceled => "canceled".into(),
                            State::Removed => "removed".into(),
                            State::Failed(e) => format!("failed: {e}"),
                        };
                        ui.label(format!("[{s}] {} ({})", it.rel.display(), format_bytes(it.size))).on_hover_text(format!("Source: {}", it.src.display()));
                        if it.state == State::Queued && ui.small_button("Remove").clicked() {
                            remove = Some(index);
                        }
                        if it.state == State::Queued && ui.small_button("Skip folder").clicked() {
                            skip = it.rel.components().next().map(|c| c.as_os_str().to_owned());
                        }
                    });
                }
            });
            if let Some(index) = remove {
                self.eng.remove_queued(index);
            }
            if let Some(f) = skip {
                self.eng.skip_folder(&f);
            }
        });
        let pending = sh.pending.lock().unwrap().clone();
        if let Some(name) = pending {
            egui::Window::new("File already exists").collapsible(false).show(ctx, |ui| {
                ui.label(name);
                ui.checkbox(&mut self.all, "Apply to all");
                ui.horizontal(|ui| {
                    for (p, n) in [(Policy::Replace, "Replace"), (Policy::Skip, "Skip"), (Policy::Rename, "Rename"), (Policy::Resume, "Resume")] {
                        if ui.button(n).clicked() {
                            *sh.reply.lock().unwrap() = Some((p, self.all));
                            sh.cv.notify_one();
                        }
                    }
                });
            });
        }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}
