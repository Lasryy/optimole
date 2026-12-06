//! Application fenêtrée d'OptiMole (egui/eframe).

mod care;
mod clean;
mod home;
mod oneclick;
mod shots;
mod tune;
pub mod w;

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke};
use eframe::epaint::text::{FontTweak, VariationCoords};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use optimole::diagnose::{self, Goto, Report};
use optimole::sys;
use w::*;

// ───────────── Tâches en arrière-plan ─────────────

#[derive(Clone, Default)]
pub struct Prog {
    pub step: usize,
    pub frac: Option<f32>,
    pub text: String,
}

/// Donné au code qui tourne en arrière-plan pour signaler sa progression.
#[derive(Clone)]
pub struct Reporter {
    prog: Arc<Mutex<Prog>>,
    ctx: egui::Context,
}

impl Reporter {
    pub fn set(&self, step: usize, frac: Option<f32>, text: impl Into<String>) {
        if let Ok(mut p) = self.prog.lock() {
            p.step = step;
            p.frac = frac;
            p.text = text.into();
        }
        self.ctx.request_repaint();
    }
}

pub struct Job<T> {
    handle: Option<JoinHandle<T>>,
    prog: Arc<Mutex<Prog>>,
}

impl<T: Send + 'static> Job<T> {
    pub fn spawn(ctx: &egui::Context, f: impl FnOnce(Reporter) -> T + Send + 'static) -> Self {
        let prog = Arc::new(Mutex::new(Prog::default()));
        let rep = Reporter { prog: prog.clone(), ctx: ctx.clone() };
        let ctx2 = ctx.clone();
        let handle = std::thread::spawn(move || {
            let r = f(rep);
            ctx2.request_repaint();
            r
        });
        Job { handle: Some(handle), prog }
    }

    /// Renvoie le résultat une seule fois, quand la tâche est terminée.
    pub fn poll(&mut self) -> Option<T> {
        if self.handle.as_ref().is_some_and(|h| h.is_finished()) {
            self.handle.take().and_then(|h| h.join().ok())
        } else {
            None
        }
    }

    pub fn prog(&self) -> Prog {
        self.prog.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

// ───────────── Application ─────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    OneClick,
    Clean,
    Optimize,
    Startup,
    Repair,
    Restore,
}

impl From<Goto> for Page {
    fn from(g: Goto) -> Self {
        match g {
            Goto::Clean => Page::Clean,
            Goto::Optimize => Page::Optimize,
            Goto::Startup => Page::Startup,
            Goto::Repair => Page::Repair,
        }
    }
}

pub struct Toast {
    text: String,
    color: Color32,
    until: f64,
}

pub struct App {
    pub page: Page,
    pub page_since: f64,
    pub diag: Option<Report>,
    pub diag_job: Option<Job<Report>>,
    pub clean: clean::CleanPage,
    pub tune: tune::TunePage,
    pub startup: tune::StartupPage,
    pub repair: care::RepairPage,
    pub restore: care::RestorePage,
    pub oneclick: oneclick::OneClick,
    toast: Option<Toast>,
    shots: Option<shots::Shots>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        let mut app = App {
            page: Page::Home,
            page_since: 0.0,
            diag: None,
            diag_job: None,
            clean: Default::default(),
            tune: Default::default(),
            startup: Default::default(),
            repair: Default::default(),
            restore: Default::default(),
            oneclick: Default::default(),
            toast: None,
            shots: shots::Shots::from_env(),
        };
        // Pages de démonstration (captures d'écran) : OPTIMOLE_PAGE=clean|optimize|…
        if let Ok(pg) = std::env::var("OPTIMOLE_PAGE") {
            app.page = match pg.as_str() {
                "clean" => Page::Clean,
                "optimize" => Page::Optimize,
                "startup" => Page::Startup,
                "repair" => Page::Repair,
                "restore" => Page::Restore,
                "oneclick" => Page::OneClick,
                _ => Page::Home,
            };
        }
        app.start_diag(&cc.egui_ctx);
        app
    }

    pub fn start_diag(&mut self, ctx: &egui::Context) {
        if self.diag_job.is_none() {
            self.diag_job = Some(Job::spawn(ctx, |_| diagnose::collect()));
        }
    }

    pub fn go(&mut self, page: Page, now: f64) {
        if self.page != page {
            self.page = page;
            self.page_since = now;
        }
    }

    pub fn toast(&mut self, text: impl Into<String>, color: Color32, now: f64) {
        self.toast = Some(Toast { text: text.into(), color, until: now + 3.5 });
    }

    fn poll_jobs(&mut self) {
        if let Some(j) = &mut self.diag_job {
            if let Some(r) = j.poll() {
                self.diag = Some(r);
                self.diag_job = None;
            }
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = p();
        ui.add_space(26.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            logo(ui, 30.0);
            ui.add_space(2.0);
            ui.label(RichText::new("OptiMole").font(FontId::new(21.0, display())).color(pal.text));
        });
        ui.add_space(34.0);

        let items = [
            (Page::Home, "Vue d'ensemble"),
            (Page::Clean, "Nettoyage"),
            (Page::Optimize, "Optimisation"),
            (Page::Startup, "Démarrage"),
            (Page::Repair, "Réparation"),
            (Page::Restore, "Restauration"),
        ];
        for (i, (page, label)) in items.iter().enumerate() {
            let selected = self.page == *page || (*page == Page::Home && self.page == Page::OneClick);
            if nav_item(ui, i + 1, label, selected).clicked() {
                self.go(*page, now);
            }
        }

        let h = ui.available_height();
        ui.add_space((h - 92.0).max(10.0));
        rule(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let col = if sys::is_admin() { pal.good } else { pal.warn };
            mark(ui, col);
            ui.label(RichText::new(if sys::is_admin() { "Mode administrateur" } else { "Mode limité" }).size(13.0).color(pal.text));
        });
        if sys::is_admin() {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(muted("Toutes les fonctions sont disponibles."));
            });
        } else {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                if link(ui, "Passer en administrateur").clicked() {
                    if sys::relaunch_as_admin("") {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.toast("Élévation annulée.", pal.warn, now);
                    }
                }
            });
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some(t) = &self.toast else { return };
        if now > t.until {
            self.toast = None;
            return;
        }
        let fade = ((t.until - now) / 0.4).clamp(0.0, 1.0) as f32;
        let (text, color) = (t.text.clone(), t.color);
        let pal = p();
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-28.0, -28.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(fade);
                Frame::new()
                    .fill(pal.text)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 11))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            mark(ui, color);
                            ui.label(RichText::new(text).size(14.0).color(pal.bg));
                        });
                    });
            });
        ctx.request_repaint();
    }
}

/// Entrée de navigation : numéro discret + libellé ; la sélection est un trait argile.
fn nav_item(ui: &mut egui::Ui, n: usize, label: &str, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ease_out(ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.2));
    let pal = p();
    let painter = ui.painter();
    if sel > 0.01 {
        painter.rect_filled(egui::Rect::from_min_size(pos2(rect.min.x, rect.center().y - 9.0), vec2(3.0 * sel, 18.0)), CornerRadius::same(1), pal.clay);
    }
    let x = rect.min.x + 14.0 + 4.0 * hover * (1.0 - sel);
    painter.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, format!("{n:02}"), FontId::new(11.5, num()), lerp_color(pal.faint, pal.clay, sel));
    let col = lerp_color(lerp_color(pal.muted, pal.text, hover), pal.text, sel);
    painter.text(pos2(x + 28.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::new(15.0, if selected { semibold() } else { FontFamily::Proportional }), col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        set_dark(ctx.theme() == egui::Theme::Dark);
        let pal = p();
        self.poll_jobs();
        clean::poll(self, &ctx, now);
        tune::poll(self, &ctx, now);
        care::poll(self, &ctx, now);
        oneclick::poll(self, &ctx, now);
        shots::step(self, &ctx, now);

        egui::Panel::left("nav")
            .exact_size(226.0)
            .resizable(false)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| self.sidebar(ui, now));

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 48, right: 48, top: 34, bottom: 0 }))
            .show(ui, |ui| {
                let t = (((now - self.page_since) / 0.3) as f32).clamp(0.0, 1.0);
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                ui.multiply_opacity(ease_out(t));
                match self.page {
                    Page::Home => home::show(self, ui, now),
                    Page::OneClick => oneclick::show(self, ui, now),
                    Page::Clean => clean::show(self, ui, now),
                    Page::Optimize => tune::show_optimize(self, ui, now),
                    Page::Startup => tune::show_startup(self, ui, now),
                    Page::Repair => care::show_repair(self, ui, now),
                    Page::Restore => care::show_restore(self, ui, now),
                }
            });

        self.draw_toast(&ctx, now);
    }
}

// ───────────── Polices et style ─────────────

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = sys::windir().join("Fonts");
    let read = |files: &[&str]| files.iter().find_map(|f| std::fs::read(dir.join(f)).ok());
    let base: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    let add = |fonts: &mut FontDefinitions, key: &str, bytes: &Option<Vec<u8>>, wght: Option<f32>| -> bool {
        let Some(b) = bytes else { return false };
        let mut fd = FontData::from_owned(b.clone());
        if let Some(wg) = wght {
            fd = fd.tweak(FontTweak { coords: VariationCoords::new([("wght", wg)]), ..Default::default() });
        }
        fonts.font_data.insert(key.to_string(), Arc::new(fd));
        true
    };

    // Texte : Segoe UI Variable (Windows 11), sinon Segoe UI.
    let var = read(&["SegUIVar.ttf"]);
    let (has_body, has_semi) = if var.is_some() {
        (add(&mut fonts, "body", &var, Some(400.0)), add(&mut fonts, "body-semi", &var, Some(600.0)))
    } else {
        (add(&mut fonts, "body", &read(&["segoeui.ttf"]), None), add(&mut fonts, "body-semi", &read(&["seguisb.ttf"]), None))
    };
    // Titres et chiffres : Bahnschrift (variable).
    let bahn = read(&["bahnschrift.ttf"]);
    let has_disp = add(&mut fonts, "bahn-600", &bahn, Some(600.0));
    let has_light = add(&mut fonts, "bahn-300", &bahn, Some(300.0));
    let has_num = add(&mut fonts, "bahn-400", &bahn, Some(400.0));
    let has_icons = add(&mut fonts, "icons", &read(&["SegoeIcons.ttf", "segmdl2.ttf"]), None);

    let chain = |first: Option<&str>, fallback: Option<&str>| {
        let mut v: Vec<String> = Vec::new();
        if let Some(f) = first {
            v.push(f.into());
        }
        if let Some(f) = fallback {
            v.push(f.into());
        }
        v.extend(base.iter().cloned());
        v
    };
    let body = has_body.then_some("body");
    fonts.families.insert(FontFamily::Proportional, chain(body, None));
    fonts.families.insert(semibold(), chain(has_semi.then_some("body-semi"), body));
    fonts.families.insert(display(), chain(has_disp.then_some("bahn-600"), has_semi.then_some("body-semi")));
    fonts.families.insert(display_light(), chain(has_light.then_some("bahn-300"), body));
    fonts.families.insert(num(), chain(has_num.then_some("bahn-400"), body));
    fonts.families.insert(icons(), chain(has_icons.then_some("icons"), body));
    ctx.set_fonts(fonts);
}

fn visuals_for(pal: &Pal, dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = pal.bg;
    v.window_fill = pal.surface;
    v.extreme_bg_color = pal.sunk;
    v.faint_bg_color = pal.surface;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.line);
    v.selection.bg_fill = alpha(pal.accent, 0.3);
    v.selection.stroke = Stroke::new(1.0, pal.accent);
    v.hyperlink_color = pal.accent;
    v
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Light, visuals_for(&LIGHT, false));
    ctx.set_visuals_of(egui::Theme::Dark, visuals_for(&DARK, true));
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::new(14.5, FontFamily::Proportional));
        s.text_styles.insert(Button, FontId::new(14.0, semibold()));
        s.text_styles.insert(Heading, FontId::new(26.0, display()));
        s.text_styles.insert(Small, FontId::new(12.0, FontFamily::Proportional));
        s.spacing.item_spacing = vec2(10.0, 6.0);
        s.spacing.scroll = egui::style::ScrollStyle::thin();
    });
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OptiMole")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(Arc::new(window_icon())),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("OptiMole", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// En-tête de page : sur-titre numéroté, titre, une phrase.
pub fn page_header(ui: &mut egui::Ui, n: &str, title_text: &str, sub: &str) {
    // marge : la zone de défilement rognerait les accents des capitales (É)
    ui.add_space(6.0);
    overline(ui, n);
    ui.add_space(2.0);
    title(ui, title_text);
    ui.add_space(4.0);
    ui.label(RichText::new(sub).size(14.5).color(p().muted));
    ui.add_space(26.0);
}
