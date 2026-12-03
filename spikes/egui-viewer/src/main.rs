//! THROWAWAY SPIKE: pure-Rust GPU viewer (egui). Usage: egui-viewer <folder>
use eframe::egui;
use spike_core::Photo;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TILE: f32 = 220.0;
const MAX_THUMB_TEXTURES: usize = 800;
const VIEW_LONG_SIDE: u32 = 3000;
const PRELOAD: isize = 2;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    None,
    Keep,
    Dump,
    Skip,
}

#[derive(PartialEq)]
enum View {
    Grid,
    Single,
    Compare,
}

enum Loaded {
    Thumb(usize, egui::ColorImage),
    Full(usize, egui::ColorImage),
}

struct App {
    photos: Arc<Vec<Photo>>,
    marks: Vec<Mark>,
    view: View,
    cursor: usize,
    picked: BTreeSet<usize>,
    cols: usize,
    scroll_to_cursor: bool,
    zoom: f32,
    pan: egui::Vec2,
    thumbs: HashMap<usize, (egui::TextureHandle, u64)>,
    thumbs_pending: HashSet<usize>,
    fulls: HashMap<usize, egui::TextureHandle>,
    fulls_pending: HashSet<usize>,
    tx: Sender<Loaded>,
    rx: Receiver<Loaded>,
    interactive: Arc<rayon::ThreadPool>,
    thumbs_done: Arc<AtomicUsize>,
    start: Instant,
    frame_no: u64,
    first_grid_paint: Option<Duration>,
    nav_started: Option<Instant>,
    latencies: Vec<f64>,
    autopilot: Option<(Instant, usize)>,
}

fn to_color_image(img: image::RgbaImage) -> egui::ColorImage {
    let size: [usize; 2] = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

impl App {
    fn new(photos: Vec<Photo>, start: Instant) -> Self {
        let photos: Arc<Vec<Photo>> = Arc::new(photos);
        let (tx, rx) = channel::<Loaded>();
        let cpus: usize = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let interactive: Arc<rayon::ThreadPool> =
            Arc::new(rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap());
        let thumbs_done: Arc<AtomicUsize> = Arc::new(AtomicUsize::new(0));
        // Background: build every thumbnail into the disk cache.
        {
            let photos: Arc<Vec<Photo>> = photos.clone();
            let done: Arc<AtomicUsize> = thumbs_done.clone();
            std::thread::spawn(move || {
                let t0: Instant = Instant::now();
                use rayon::prelude::*;
                let pool: rayon::ThreadPool =
                    rayon::ThreadPoolBuilder::new().num_threads(cpus.saturating_sub(3).max(2)).build().unwrap();
                pool.install(|| {
                    photos.par_iter().for_each(|p| {
                        if let Err(e) = spike_core::ensure_thumb(p) {
                            eprintln!("thumb failed for {}: {e:#}", p.name);
                        }
                        done.fetch_add(1, Ordering::Relaxed);
                    })
                });
                eprintln!("[timing] all {} thumbnails cached: {:.2} s after start", photos.len(), (start.elapsed()).as_secs_f64());
                let _ = t0;
            });
        }
        let n: usize = photos.len();
        Self {
            photos,
            marks: vec![Mark::None; n],
            view: View::Grid,
            cursor: 0,
            picked: BTreeSet::new(),
            cols: 1,
            scroll_to_cursor: false,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            thumbs: HashMap::new(),
            thumbs_pending: HashSet::new(),
            fulls: HashMap::new(),
            fulls_pending: HashSet::new(),
            tx,
            rx,
            interactive,
            thumbs_done,
            start,
            frame_no: 0,
            first_grid_paint: None,
            nav_started: None,
            latencies: Vec::new(),
            autopilot: None,
        }
    }

    fn request_thumb(&mut self, i: usize, ctx: &egui::Context) {
        if self.thumbs.contains_key(&i) || !self.thumbs_pending.insert(i) {
            return;
        }
        let (photos, tx, ctx) = (self.photos.clone(), self.tx.clone(), ctx.clone());
        self.interactive.spawn(move || {
            let img = spike_core::ensure_thumb(&photos[i])
                .and_then(|p: PathBuf| Ok(std::fs::read(p)?))
                .and_then(|bytes: Vec<u8>| spike_core::decode_rgba(&bytes, spike_core::THUMB_LONG_SIDE, 1));
            let ci: egui::ColorImage = match img {
                Ok(img) => to_color_image(img),
                Err(_) => egui::ColorImage::new([4, 4], egui::Color32::DARK_RED),
            };
            let _ = tx.send(Loaded::Thumb(i, ci));
            ctx.request_repaint();
        });
    }

    fn request_full(&mut self, i: usize, ctx: &egui::Context) {
        if self.fulls.contains_key(&i) || !self.fulls_pending.insert(i) {
            return;
        }
        let (photos, tx, ctx) = (self.photos.clone(), self.tx.clone(), ctx.clone());
        self.interactive.spawn(move || {
            let img = spike_core::extract_preview(&photos[i].path)
                .and_then(|pv| spike_core::decode_rgba(&pv.jpeg, VIEW_LONG_SIDE, pv.orientation));
            let ci: egui::ColorImage = match img {
                Ok(img) => to_color_image(img),
                Err(e) => {
                    eprintln!("preview failed for {}: {e:#}", photos[i].name);
                    egui::ColorImage::new([4, 4], egui::Color32::DARK_RED)
                }
            };
            let _ = tx.send(Loaded::Full(i, ci));
            ctx.request_repaint();
        });
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Loaded::Thumb(i, ci) => {
                    self.thumbs_pending.remove(&i);
                    let tex: egui::TextureHandle = ctx.load_texture(format!("t{i}"), ci, egui::TextureOptions::LINEAR);
                    self.thumbs.insert(i, (tex, self.frame_no));
                }
                Loaded::Full(i, ci) => {
                    self.fulls_pending.remove(&i);
                    let tex: egui::TextureHandle = ctx.load_texture(format!("f{i}"), ci, egui::TextureOptions::LINEAR);
                    self.fulls.insert(i, tex);
                }
            }
        }
        if self.thumbs.len() > MAX_THUMB_TEXTURES {
            let mut ages: Vec<(u64, usize)> = self.thumbs.iter().map(|(i, (_, f))| (*f, *i)).collect();
            ages.sort();
            for (_, i) in ages.iter().take(self.thumbs.len() - MAX_THUMB_TEXTURES * 3 / 4) {
                self.thumbs.remove(i);
            }
        }
    }

    /// Keep full-size textures only for the images around what is on screen.
    fn preload_fulls(&mut self, ctx: &egui::Context) {
        let mut want: BTreeSet<usize> = BTreeSet::new();
        let centers: Vec<usize> = if self.view == View::Compare { self.compare_pair().to_vec() } else { vec![self.cursor] };
        for c in centers {
            for d in -PRELOAD..=PRELOAD {
                let j: isize = c as isize + d;
                if j >= 0 && (j as usize) < self.photos.len() {
                    want.insert(j as usize);
                }
            }
        }
        self.fulls.retain(|i, _| want.contains(i));
        // Current image first, then neighbours.
        self.request_full(self.cursor, ctx);
        for i in want {
            self.request_full(i, ctx);
        }
    }

    fn compare_pair(&self) -> [usize; 2] {
        let picked: Vec<usize> = self.picked.iter().copied().collect();
        if picked.len() >= 2 {
            [picked[0], picked[1]]
        } else {
            [self.cursor, (self.cursor + 1).min(self.photos.len().saturating_sub(1))]
        }
    }

    fn move_cursor(&mut self, delta: isize) {
        let n: isize = self.photos.len() as isize;
        let next: usize = (self.cursor as isize + delta).clamp(0, n - 1) as usize;
        if next != self.cursor {
            self.cursor = next;
            self.scroll_to_cursor = true;
            if self.view == View::Single {
                self.nav_started = Some(Instant::now());
            }
        }
    }

    fn set_mark(&mut self, m: Mark) {
        let cur: usize = self.cursor;
        self.marks[cur] = if self.marks[cur] == m { Mark::None } else { m };
        if self.view == View::Single {
            self.move_cursor(1);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let cols: isize = self.cols as isize;
        let (left, right, up, down, enter, esc, k, d, s, c, zero) = ctx.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Enter) || i.key_pressed(Key::Space),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::K),
                i.key_pressed(Key::D),
                i.key_pressed(Key::S),
                i.key_pressed(Key::C),
                i.key_pressed(Key::Num0),
            )
        });
        if left {
            self.move_cursor(-1);
        }
        if right {
            self.move_cursor(1);
        }
        if self.view == View::Grid {
            if up {
                self.move_cursor(-cols);
            }
            if down {
                self.move_cursor(cols);
            }
        }
        if enter {
            self.view = if self.view == View::Grid { View::Single } else { View::Grid };
            self.reset_zoom();
            self.scroll_to_cursor = true;
        }
        if esc {
            self.view = View::Grid;
            self.scroll_to_cursor = true;
        }
        if c {
            self.view = if self.view == View::Compare { View::Grid } else { View::Compare };
            self.reset_zoom();
        }
        if zero {
            self.reset_zoom();
        }
        if k {
            self.set_mark(Mark::Keep);
        }
        if d {
            self.set_mark(Mark::Dump);
        }
        if s {
            self.set_mark(Mark::Skip);
        }
    }

    fn reset_zoom(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
    }

    fn badge(&self, painter: &egui::Painter, rect: egui::Rect, i: usize) {
        let (txt, col) = match self.marks[i] {
            Mark::Keep => ("KEEP", egui::Color32::from_rgb(40, 160, 70)),
            Mark::Dump => ("DUMP", egui::Color32::from_rgb(200, 50, 50)),
            Mark::Skip => ("SKIP", egui::Color32::from_rgb(120, 120, 120)),
            Mark::None => return,
        };
        let r: egui::Rect = egui::Rect::from_min_size(rect.min + egui::vec2(6.0, 6.0), egui::vec2(46.0, 18.0));
        painter.rect_filled(r, 4.0, col);
        painter.text(r.center(), egui::Align2::CENTER_CENTER, txt, egui::FontId::proportional(11.0), egui::Color32::WHITE);
    }

    fn grid(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let n: usize = self.photos.len();
        self.cols = ((ui.available_width() / TILE).floor() as usize).max(1);
        let cols: usize = self.cols;
        let rows: usize = n.div_ceil(cols);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
        if self.scroll_to_cursor {
            let row: f32 = (self.cursor / cols) as f32;
            let top: f32 = (row * TILE - ui.available_height() / 2.0 + TILE / 2.0).max(0.0);
            area = area.vertical_scroll_offset(top);
            self.scroll_to_cursor = false;
        }
        let mut all_visible_ready: bool = true;
        let mut clicked: Option<(usize, bool, bool)> = None;
        area.show_rows(ui, TILE, rows, |ui, range| {
            for row in range {
                ui.horizontal(|ui| {
                    for col in 0..cols {
                        let i: usize = row * cols + col;
                        if i >= n {
                            break;
                        }
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(TILE, TILE), egui::Sense::click());
                        let inner: egui::Rect = rect.shrink(4.0);
                        let painter: &egui::Painter = ui.painter();
                        painter.rect_filled(inner, 3.0, egui::Color32::from_gray(28));
                        if let Some((tex, used)) = self.thumbs.get_mut(&i) {
                            *used = self.frame_no;
                            let fit: egui::Rect = fit_rect(tex.size_vec2(), inner.shrink(4.0));
                            painter.image(tex.id(), fit, full_uv(), egui::Color32::WHITE);
                        } else {
                            all_visible_ready = false;
                            self.request_thumb(i, ctx);
                        }
                        self.badge(ui.painter(), inner, i);
                        if self.picked.contains(&i) {
                            ui.painter().rect_stroke(inner, 3.0, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(240, 180, 40)), egui::StrokeKind::Inside);
                        }
                        if i == self.cursor {
                            ui.painter().rect_stroke(inner, 3.0, egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(80, 150, 255)), egui::StrokeKind::Outside);
                        }
                        if resp.double_clicked() {
                            clicked = Some((i, false, true));
                        } else if resp.clicked() {
                            clicked = Some((i, ui.input(|inp| inp.modifiers.command), false));
                        }
                    }
                });
            }
        });
        if let Some((i, cmd, dbl)) = clicked {
            self.cursor = i;
            if cmd {
                if !self.picked.remove(&i) {
                    self.picked.insert(i);
                }
            } else if dbl {
                self.view = View::Single;
                self.reset_zoom();
            }
        }
        if all_visible_ready && self.first_grid_paint.is_none() && n > 0 {
            let t: Duration = self.start.elapsed();
            self.first_grid_paint = Some(t);
            eprintln!("[timing] first grid paint (all visible thumbnails): {:.0} ms", t.as_secs_f64() * 1000.0);
        }
    }

    /// Draws one image with the shared zoom/pan; returns true if the texture was ready.
    fn image_pane(&mut self, ui: &mut egui::Ui, rect: egui::Rect, i: usize) -> bool {
        let resp: egui::Response = ui.interact(rect, ui.id().with(("pane", i)), egui::Sense::drag());
        if resp.dragged() {
            self.pan += resp.drag_delta();
        }
        if resp.hovered() {
            let scroll: f32 = ui.input(|inp| inp.smooth_scroll_delta.y + (inp.zoom_delta() - 1.0) * 300.0);
            if scroll != 0.0 {
                self.zoom = (self.zoom * (1.0 + scroll * 0.003)).clamp(1.0, 16.0);
                if self.zoom == 1.0 {
                    self.pan = egui::Vec2::ZERO;
                }
            }
        }
        let painter: egui::Painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::from_gray(16));
        let ready: bool = if let Some(tex) = self.fulls.get(&i) {
            let fit: egui::Rect = fit_rect(tex.size_vec2(), rect.shrink(6.0));
            let zoomed: egui::Rect = egui::Rect::from_center_size(fit.center() + self.pan, fit.size() * self.zoom);
            painter.image(tex.id(), zoomed, full_uv(), egui::Color32::WHITE);
            true
        } else {
            if let Some((tex, _)) = self.thumbs.get(&i) {
                let fit: egui::Rect = fit_rect(tex.size_vec2(), rect.shrink(6.0));
                painter.image(tex.id(), fit, full_uv(), egui::Color32::WHITE);
            }
            false
        };
        self.badge(&painter, rect, i);
        painter.text(
            rect.left_bottom() + egui::vec2(8.0, -8.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{}  ({}/{})", self.photos[i].name, i + 1, self.photos.len()),
            egui::FontId::proportional(13.0),
            egui::Color32::from_gray(200),
        );
        ready
    }
}

fn full_uv() -> egui::Rect {
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))
}

fn fit_rect(img: egui::Vec2, into: egui::Rect) -> egui::Rect {
    let scale: f32 = (into.width() / img.x).min(into.height() / img.y);
    egui::Rect::from_center_size(into.center(), img * scale)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_no += 1;
        self.drain(ctx);
        self.keys(ctx);
        if self.view != View::Grid {
            self.preload_fulls(ctx);
        }
        // SPIKE_AUTOPILOT=<ms>: open the single view and step through 40 images at that interval, then quit.
        if let Some(ms) = std::env::var("SPIKE_AUTOPILOT").ok().and_then(|v| v.parse::<u64>().ok()) {
            ctx.request_repaint();
            match self.autopilot {
                None if self.first_grid_paint.is_some() => {
                    self.view = View::Single;
                    self.autopilot = Some((Instant::now(), 0));
                }
                Some((_, steps)) if steps >= 40 && self.nav_started.is_none() => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some((last, steps)) if steps < 40 && last.elapsed() >= Duration::from_millis(ms) => {
                    self.move_cursor(1);
                    self.autopilot = Some((Instant::now(), steps + 1));
                }
                _ => {}
            }
        }
        let done: usize = self.thumbs_done.load(Ordering::Relaxed);
        if self.frame_no == 1 {
            eprintln!("[timing] first frame: {:.0} ms", self.start.elapsed().as_secs_f64() * 1000.0);
        }
        if done < self.photos.len() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let count = |m: Mark| self.marks.iter().filter(|x| **x == m).count();
            ui.label(format!(
                "{} photos | thumbnails {}/{} | keep {}  dump {}  skip {} | arrows move, Enter/Space open, K/D/S mark, Cmd-click pick two, C compare, scroll zoom, 0 reset, Esc grid",
                self.photos.len(), done.min(self.photos.len()), self.photos.len(), count(Mark::Keep), count(Mark::Dump), count(Mark::Skip)
            ));
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(egui::Color32::from_gray(16))).show(ctx, |ui| {
            if self.photos.is_empty() {
                ui.label("No photos found.");
                return;
            }
            match self.view {
                View::Grid => self.grid(ui, ctx),
                View::Single => {
                    let rect: egui::Rect = ui.available_rect_before_wrap();
                    let cur: usize = self.cursor;
                    let ready: bool = self.image_pane(ui, rect, cur);
                    if ready {
                        if let Some(t0) = self.nav_started.take() {
                            self.latencies.push(t0.elapsed().as_secs_f64() * 1000.0);
                        }
                    }
                }
                View::Compare => {
                    let rect: egui::Rect = ui.available_rect_before_wrap();
                    let [a, b] = self.compare_pair();
                    let (l, r) = rect.split_left_right_at_fraction(0.5);
                    self.image_pane(ui, l.shrink(1.0), a);
                    self.image_pane(ui, r.shrink(1.0), b);
                }
            }
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let mut l: Vec<f64> = self.latencies.clone();
        l.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if !l.is_empty() {
            eprintln!(
                "[timing] next-image latency over {} moves: median {:.0} ms, p95 {:.0} ms, worst {:.0} ms",
                l.len(), l[l.len() / 2], l[(l.len() * 95 / 100).min(l.len() - 1)], l[l.len() - 1]
            );
        }
        eprintln!("[memory] peak {:.0} MB", spike_core::peak_memory_mb());
    }
}

fn main() -> eframe::Result<()> {
    let dir: String = std::env::args().nth(1).expect("usage: egui-viewer <folder>");
    let start: Instant = Instant::now();
    let photos: Vec<Photo> = spike_core::scan(std::path::Path::new(&dir));
    eprintln!("[timing] folder scan: {} photos in {:.0} ms", photos.len(), start.elapsed().as_secs_f64() * 1000.0);
    let options: eframe::NativeOptions = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native("Cullinator spike (egui)", options, Box::new(move |_cc| Ok(Box::new(App::new(photos, start)))))
}
