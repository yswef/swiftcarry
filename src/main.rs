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
use engine::{Engine, Policy, State};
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
        if !self.dest.is_empty() {
            self.eng.pump(Path::new(&self.dest), &self.cfg.cfg);
        }

        let sh = self.eng.sh.clone();
        let (done, total) = (sh.done.load(Relaxed), sh.total.load(Relaxed));
        let dt = self.tick.0.elapsed().as_secs_f64();
        if dt > 0.5 {
            let inst = done.saturating_sub(self.tick.1) as f64 / dt / 1048576.0;
            self.speed = self.speed * 0.5 + inst * 0.5;
            self.tick = (Instant::now(), done);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("SwiftCarry");
            ui.horizontal(|ui| {
                ui.label("Target drive / folder");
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
                ui.text_edit_singleline(&mut self.dest);
            });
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
                let paused = sh.paused.load(Relaxed);
                if ui.button(if paused { "Resume" } else { "Pause" }).clicked() {
                    sh.paused.store(!paused, Relaxed);
                }
                if ui.button("Cancel queued").clicked() {
                    self.eng.cancel_queued();
                }
                ui.label("drop files or press Ctrl+V");
            });

            let frac = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            ui.add(egui::ProgressBar::new(frac).show_percentage());
            let (n_done, n_all) = {
                let it = sh.items.lock().unwrap();
                (it.iter().filter(|i| matches!(i.state, State::Done | State::Skipped)).count(), it.len())
            };
            let eta = if self.speed > 0.1 { (total.saturating_sub(done) as f64 / 1048576.0 / self.speed) as u64 } else { 0 };
            ui.label(format!("{:.1} MB/s  |  ETA {}:{:02}  |  {}/{} files", self.speed, eta / 60, eta % 60, n_done, n_all));
            let status = self.status.lock().unwrap().clone();
            if !status.is_empty() {
                ui.label(status);
            }
            ui.horizontal(|ui| {
                ui.label("Session minutes left");
                ui.add(egui::TextEdit::singleline(&mut self.mins).desired_width(50.0));
                if ui.button("Start timer").clicked() {
                    if let Ok(m) = self.mins.trim().parse::<u32>() {
                        self.deadline = Instant::now().checked_add(Duration::from_secs(u64::from(m) * 60));
                    }
                }
                if ui.button("Stop").clicked() {
                    self.deadline = None;
                }
            });
            if let Some(d) = self.deadline {
                let left = d.saturating_duration_since(Instant::now()).as_secs();
                let msg = format!("Session {}:{:02} left | copy needs {}:{:02}", left / 60, left % 60, eta / 60, eta % 60);
                if n_all > n_done && eta > left {
                    let fit = self.speed * left as f64;
                    ui.colored_label(egui::Color32::from_rgb(230, 70, 60), format!("{msg} | will NOT finish, about {fit:.0} MB fit"));
                } else {
                    ui.label(msg);
                }
            }

            let mut changed = false;
            egui::CollapsingHeader::new("Settings").show(ui, |ui| {
                let c = &mut self.cfg.cfg;
                changed |= ui.checkbox(&mut c.compress, "Compressed mode (tar + zstd per folder)").changed();
                changed |= ui.checkbox(&mut c.organize, "Put each file inside its source folder name").changed();
                changed |= ui.checkbox(&mut c.filter, "Ignore .ico .jpg .png desktop.ini thumbs.db").changed();
                changed |= ui.checkbox(&mut c.phone, "Phone target (MTP): single queue").changed();
                changed |= ui.checkbox(&mut c.pkg_data, "Include saves and user data when dropping a game shortcut").changed();
                changed |= ui.add(egui::Slider::new(&mut c.threads, 1..=8).text("Parallel copies (USB flash)")).changed();
                ui.horizontal(|ui| {
                    ui.label("If file exists");
                    for (p, n) in [(Policy::Ask, "Ask"), (Policy::Resume, "Resume"), (Policy::Replace, "Replace"), (Policy::Skip, "Skip"), (Policy::Rename, "Rename")] {
                        changed |= ui.selectable_value(&mut c.policy, p, n).changed();
                    }
                });
            });
            if changed {
                *sh.all.lock().unwrap() = None;
                self.cfg.save();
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
            let mut skip = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for it in sh.items.lock().unwrap().iter() {
                    ui.horizontal(|ui| {
                        let s = match &it.state {
                            State::Queued => "queued".to_string(),
                            State::Copying => "copying".into(),
                            State::Done => "done".into(),
                            State::Skipped => "skipped".into(),
                            State::Failed(e) => format!("failed: {e}"),
                        };
                        ui.label(format!("[{s}] {}", it.rel.display()));
                        if it.state == State::Queued && ui.small_button("Skip folder").clicked() {
                            skip = it.rel.components().next().map(|c| c.as_os_str().to_owned());
                        }
                    });
                }
            });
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
