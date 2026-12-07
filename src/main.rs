#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

use eframe::egui;
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

struct Video {
    id: String,
    title: String,
    channel: String,
    duration: String,
    views: String,
}

enum Msg {
    Results(Result<Vec<Video>, String>),
    Thumb(String, egui::ColorImage),
}

struct App {
    query: String,
    videos: Vec<Video>,
    thumbs: HashMap<String, egui::TextureHandle>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    searching: bool,
    status: String,
    quality: u32,
    ytdlp: PathBuf,
    mpv: PathBuf,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        load_system_fonts(&cc.egui_ctx);
        let (tx, rx) = channel();
        Self {
            query: String::new(),
            videos: Vec::new(),
            thumbs: HashMap::new(),
            tx,
            rx,
            searching: false,
            status: String::new(),
            quality: 480,
            ytdlp: find_tool("yt-dlp"),
            mpv: find_tool("mpv"),
        }
    }

    fn search(&mut self, ctx: &egui::Context) {
        let q = self.query.trim().to_string();
        if q.is_empty() || self.searching {
            return;
        }
        self.searching = true;
        self.status = "Searching...".into();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let ytdlp = self.ytdlp.clone();
        std::thread::spawn(move || {
            let r = run_search(&ytdlp, &q, 12);
            let _ = tx.send(Msg::Results(r));
            ctx.request_repaint();
        });
    }

    fn start_thumbs(&self, ctx: &egui::Context, ids: Vec<String>) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for id in ids {
                if let Some(img) = fetch_thumb(&id) {
                    let _ = tx.send(Msg::Thumb(id, img));
                    ctx.request_repaint();
                }
            }
        });
    }

    fn play(&mut self, id: &str) {
        let q = self.quality;
        let fmt = format!("bestvideo[height<={q}]+bestaudio/best[height<={q}]");
        let mut cmd = Command::new(&self.mpv);
        cmd.arg(format!("--ytdl-format={fmt}"))
            .arg("--force-window=immediate");
        if self.ytdlp.is_absolute() {
            cmd.arg(format!(
                "--script-opts=ytdl_hook-ytdl_path={}",
                self.ytdlp.display()
            ));
        }
        cmd.arg(format!("https://www.youtube.com/watch?v={id}"));
        hide_console(&mut cmd);
        self.status = match cmd.spawn() {
            Ok(_) => "Playing in mpv...".into(),
            Err(e) => format!("Cannot start mpv ({}): {e}", self.mpv.display()),
        };
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Results(Ok(v)) => {
                    self.searching = false;
                    self.status = format!("{} results", v.len());
                    self.thumbs.clear();
                    self.start_thumbs(ctx, v.iter().map(|x| x.id.clone()).collect());
                    self.videos = v;
                }
                Msg::Results(Err(e)) => {
                    self.searching = false;
                    self.status = format!("Error: {e}");
                }
                Msg::Thumb(id, img) => {
                    let t = ctx.load_texture(&id, img, egui::TextureOptions::LINEAR);
                    self.thumbs.insert(id, t);
                }
            }
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 170.0).max(100.0);
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(w)
                        .hint_text("Search YouTube..."),
                );
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Search").clicked() || enter {
                    self.search(ctx);
                }
                egui::ComboBox::from_id_source("quality")
                    .selected_text(format!("{}p", self.quality))
                    .show_ui(ui, |ui| {
                        for q in [240u32, 360, 480, 720, 1080] {
                            ui.selectable_value(&mut self.quality, q, format!("{q}p"));
                        }
                    });
            });
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.searching {
                    ui.spinner();
                }
                ui.label(&self.status);
            });
            let mut to_play: Option<String> = None;
            egui::ScrollArea::vertical().show(ui, |ui| {
                for v in &self.videos {
                    ui.horizontal(|ui| {
                        let size = egui::vec2(160.0, 90.0);
                        match self.thumbs.get(&v.id) {
                            Some(t) => {
                                ui.image((t.id(), size));
                            }
                            None => {
                                let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                                ui.painter().rect_filled(r, 4.0, egui::Color32::from_gray(45));
                            }
                        }
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(&v.title).strong());
                            ui.label(format!("{}  |  {}  |  {}", v.channel, v.duration, v.views));
                            if ui.button("Play").clicked() {
                                to_play = Some(v.id.clone());
                            }
                        });
                    });
                    ui.separator();
                }
            });
            if let Some(id) = to_play {
                self.play(&id);
            }
        });
    }
}

fn run_search(ytdlp: &PathBuf, q: &str, n: u32) -> Result<Vec<Video>, String> {
    let mut cmd = Command::new(ytdlp);
    cmd.arg(format!("ytsearch{n}:{q}"))
        .args(["--flat-playlist", "-J", "--no-warnings"]);
    hide_console(&mut cmd);
    let out = cmd
        .output()
        .map_err(|e| format!("cannot run yt-dlp ({}): {e}", ytdlp.display()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().last().unwrap_or("yt-dlp failed").to_string());
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let list = v["entries"].as_array().ok_or("no results")?;
    Ok(list
        .iter()
        .filter_map(|e| {
            let id = e["id"].as_str()?.to_string();
            Some(Video {
                title: e["title"].as_str().unwrap_or("").to_string(),
                channel: e["channel"]
                    .as_str()
                    .or_else(|| e["uploader"].as_str())
                    .unwrap_or("")
                    .to_string(),
                duration: fmt_duration(e["duration"].as_f64()),
                views: fmt_views(e["view_count"].as_u64()),
                id,
            })
        })
        .collect())
}

fn fmt_duration(d: Option<f64>) -> String {
    match d {
        Some(s) => {
            let s = s as u64;
            let (h, m, s) = (s / 3600, (s % 3600) / 60, s % 60);
            if h > 0 {
                format!("{h}:{m:02}:{s:02}")
            } else {
                format!("{m}:{s:02}")
            }
        }
        None => "LIVE".into(),
    }
}

fn fmt_views(v: Option<u64>) -> String {
    match v {
        Some(n) if n >= 1_000_000 => format!("{:.1}M views", n as f64 / 1e6),
        Some(n) if n >= 1_000 => format!("{:.1}K views", n as f64 / 1e3),
        Some(n) => format!("{n} views"),
        None => String::new(),
    }
}

fn fetch_thumb(id: &str) -> Option<egui::ColorImage> {
    let url = format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg");
    let resp = ureq::get(&url).timeout(Duration::from_secs(10)).call().ok()?;
    let mut buf = Vec::new();
    resp.into_reader().take(2_000_000).read_to_end(&mut buf).ok()?;
    let img = image::load_from_memory(&buf).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn find_tool(name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for p in [
                dir.join(&file),
                dir.join("tools").join(&file),
                dir.join(name).join(&file),
            ] {
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    PathBuf::from(file)
}

fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, path) in [
        ("tahoma", "C:\\Windows\\Fonts\\tahoma.ttf"),
        ("segoeui", "C:\\Windows\\Fonts\\segoeui.ttf"),
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(data));
            if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                f.push(name.to_owned());
            }
        }
    }
    ctx.set_fonts(fonts);
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 620.0])
            .with_min_inner_size([520.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native("YT Lite", options, Box::new(|cc| Box::new(App::new(cc))))
}
