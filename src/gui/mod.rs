//! Application fenêtrée d'OptiMole (egui/eframe).

mod care;
mod clean;
mod disk;
mod game;
mod home;
mod live;
mod motion;
mod oneclick;
mod pulse;
mod shots;
mod slow;
mod tour;
mod tune;
pub mod w;

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText, Sense, Stroke};
use eframe::epaint::text::{FontTweak, VariationCoords};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use optimole::diagnose::{self, Goto, Report};
use optimole::i18n::{self, tr, trf, Lang};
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

/// « 1 réglage » / « 3 réglages » dans la langue courante.
pub fn pl(n: usize, one_fr: &'static str, many_fr: &'static str, one_en: &'static str, many_en: &'static str) -> String {
    let w = if n == 1 { tr(one_fr, one_en) } else { tr(many_fr, many_en) };
    format!("{n} {w}")
}

// ───────────── Application ─────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    OneClick,
    Slow,
    Clean,
    Disk,
    Optimize,
    Game,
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
    /// Instant du dernier diagnostic ; il est refait en silence quand il vieillit ou après une action.
    diag_at: f64,
    pub clean: clean::CleanPage,
    pub tune: tune::TunePage,
    pub startup: tune::StartupPage,
    pub repair: care::RepairPage,
    pub restore: care::RestorePage,
    pub oneclick: oneclick::OneClick,
    pub disk: disk::DiskPage,
    pub game: game::GamePage,
    /// Mesures en direct (processeur, mémoire, lecteurs, réseau, programmes).
    pub live: live::Live,
    /// Vérification des mises à jour : tâche puis résultat (tag, adresse).
    update_job: Option<Job<Option<(String, String)>>>,
    update: Option<(String, String)>,
    /// Thème appliqué à la barre de titre de Windows (None = pas encore).
    titlebar_dark: Option<bool>,
    /// Matériau Mica de Windows 11 actif derrière la barre latérale.
    mica: bool,
    /// Dernier geste de l'utilisateur (souris, clavier) : au-delà d'une minute, les animations ralentissent.
    last_input: f64,
    /// Étape de la visite guidée en cours (None = masquée).
    pub tour: Option<usize>,
    /// Instant du dernier changement de langue (fondu de l'interface) ; < 0 = à dater.
    lang_since: f64,
    toast: Option<Toast>,
    shots: Option<shots::Shots>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);
        set_reduced_motion(!sys::animations_enabled());
        if reduced_motion() {
            cc.egui_ctx.all_styles_mut(|s| s.animation_time = 0.0);
        }
        // Langue déterminée avant toute tâche en arrière-plan.
        let _ = i18n::current();
        let shots = shots::Shots::from_env();
        // captures : états finaux nets, sans chiffre surpris en train de rouler
        if shots.is_some() {
            set_reduced_motion(true);
        }
        let mut app = App {
            page: Page::Home,
            page_since: 0.0,
            diag: None,
            diag_job: None,
            diag_at: 0.0,
            clean: Default::default(),
            tune: Default::default(),
            startup: Default::default(),
            repair: Default::default(),
            restore: Default::default(),
            oneclick: Default::default(),
            disk: Default::default(),
            game: Default::default(),
            live: live::Live::start(&cc.egui_ctx),
            update_job: None,
            update: None,
            titlebar_dark: None,
            mica: false,
            last_input: 0.0,
            tour: if tour::should_show() && shots.is_none() { Some(0) } else { None },
            lang_since: -10.0,
            toast: None,
            shots,
        };
        // Une session de jeu restée ouverte (plantage, coupure) est terminée : les applis reprennent.
        if optimole::gamesession::recover() {
            app.toast(tr("Session de jeu précédente terminée : vos applis ont repris.", "Previous game session ended: your apps have resumed."), p().good, 0.0);
        }
        if optimole::update::enabled() && app.shots.is_none() {
            app.update_job = Some(Job::spawn(&cc.egui_ctx, |_| optimole::update::check()));
        }
        app.start_diag(&cc.egui_ctx);
        app
    }

    pub fn start_diag(&mut self, ctx: &egui::Context) {
        if self.diag_job.is_none() {
            self.diag_job = Some(Job::spawn(ctx, |_| diagnose::collect()));
        }
    }

    /// Après une action (nettoyage, réglages…) : le diagnostic sera refait en silence, sans effacer l'actuel.
    pub fn refresh_diag(&mut self) {
        self.diag_at = f64::NEG_INFINITY;
    }

    /// Change la langue et recharge tout ce qui contient du texte calculé.
    pub fn set_lang(&mut self, l: Lang) {
        if i18n::current() == l {
            return;
        }
        i18n::set(l);
        self.lang_since = -1.0;
        self.diag = None;
        self.diag_job = None;
        self.clean = Default::default();
        self.tune = Default::default();
        self.startup = Default::default();
        self.oneclick = Default::default();
    }

    pub fn go(&mut self, page: Page, now: f64) {
        if self.page != page {
            self.page = page;
            self.page_since = now;
            self.on_enter(page, now);
        }
    }

    /// Chaque page relit l'état réel en s'affichant : rien de périmé d'une visite à l'autre.
    fn on_enter(&mut self, page: Page, now: f64) {
        match page {
            Page::Startup => self.startup = Default::default(),
            Page::Restore => self.restore = Default::default(),
            Page::Optimize => self.tune.reload(),
            Page::Repair => self.repair.reload(),
            Page::Clean if self.clean.stale(now) => self.clean = Default::default(),
            _ => {}
        }
    }

    pub fn has_toast(&self) -> bool {
        self.toast.is_some()
    }

    pub fn toast(&mut self, text: impl Into<String>, color: Color32, now: f64) {
        self.toast = Some(Toast { text: text.into(), color, until: now + 3.5 });
    }

    fn poll_jobs(&mut self, ctx: &egui::Context) {
        if let Some(j) = &mut self.update_job {
            if let Some(r) = j.poll() {
                self.update = r;
                self.update_job = None;
            }
        }
        let now = ctx.input(|i| i.time);
        if let Some(j) = &mut self.diag_job {
            if let Some(r) = j.poll() {
                self.diag = Some(r);
                self.diag_job = None;
                self.diag_at = now;
            }
        }
        // le diagnostic reste à jour : refait toutes les 3 min sur la vue d'ensemble, et après chaque action
        // (les mesures qui bougent vite viennent du relevé en direct)
        let on_home = matches!(self.page, Page::Home | Page::OneClick);
        let stale = now - self.diag_at > 180.0;
        if self.diag_job.is_none() && on_home && (self.diag.is_none() || stale) && self.shots.is_none() {
            self.start_diag(ctx);
        }
        if self.diag.is_none() && self.diag_job.is_none() {
            self.start_diag(ctx);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = p();
        // macOS : les boutons de la fenêtre occupent le haut de la barre latérale
        ui.add_space(if cfg!(target_os = "macos") { 44.0 } else { 22.0 });
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            logo(ui, 30.0);
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add_space(3.0);
                ui.label(RichText::new("OptiMole").font(FontId::new(20.0, display())).color(pal.text));
            });
        });
        ui.add_space(26.0);

        let items = [
            (Page::Home, I_HOME, tr("Vue d'ensemble", "Overview")),
            (Page::Slow, I_PULSE, tr("Ralentissements", "Slowdowns")),
            (Page::Clean, I_BROOM, tr("Nettoyage", "Cleaning")),
            (Page::Disk, I_DRIVE, tr("Espace disque", "Disk space")),
            (Page::Optimize, I_TUNE, tr("Optimisation", "Tuning")),
            (Page::Game, I_GAME, tr("Session de jeu", "Game session")),
            (Page::Startup, I_POWER, tr("Démarrage", "Startup")),
            (Page::Repair, I_REPAIR, tr("Réparation", "Repair")),
            (Page::Restore, I_HISTORY, tr("Restauration", "Restore")),
        ];
        let pill_slot = ui.painter().add(egui::Shape::Noop);
        let mut rects = Vec::new();
        let mut sel_idx = 0usize;
        for (i, (page, ic, label)) in items.iter().enumerate() {
            let selected = self.page == *page || (*page == Page::Home && self.page == Page::OneClick);
            if selected {
                sel_idx = i;
            }
            let r = nav_item(ui, *ic, label, selected);
            rects.push(r.rect);
            let shortcut = if cfg!(target_os = "macos") { format!("⌘{}", i + 1) } else { format!("Ctrl+{}", i + 1) };
            if r.on_hover_text(shortcut).clicked() {
                self.go(*page, now);
            }
            ui.add_space(2.0);
        }
        // pastille de sélection « liquide » : le bord qui mène part vite, l'autre suit, elle s'étire
        // pendant le trajet puis se rétracte ; le repère émeraude s'étire avec elle
        if let Some(r) = rects.get(sel_idx).copied() {
            let ctx = ui.ctx().clone();
            let key = egui::Id::new("nav-pill");
            let prev: f32 = ctx.data(|d| d.get_temp(key.with("target"))).unwrap_or(r.min.y);
            let down = r.min.y >= prev;
            ctx.data_mut(|d| d.insert_temp(key.with("target"), r.min.y));
            let (k_top, k_bottom) = if down { (110.0, 240.0) } else { (240.0, 110.0) };
            let top = motion::spring_damped(&ctx, key.with("top"), r.min.y, k_top, 0.82);
            let bottom = motion::spring_damped(&ctx, key.with("bottom"), r.max.y, k_bottom, 0.82);
            let pill = egui::Rect::from_min_max(pos2(r.min.x, top.min(bottom - 20.0)), pos2(r.max.x, bottom));
            let fill = tint(pal.accent, pal.sidebar, if is_dark() { 0.15 } else { 0.11 });
            let bar_h = (pill.height() - 22.0).max(16.0);
            let bar = egui::Rect::from_center_size(pos2(pill.min.x + 2.0, pill.center().y), vec2(3.0, bar_h));
            ui.painter().set(
                pill_slot,
                egui::Shape::Vec(vec![
                    egui::Shape::rect_filled(pill, CornerRadius::same(6), fill),
                    egui::Shape::rect_filled(bar, CornerRadius::same(2), pal.accent),
                ]),
            );
        }

        let h = ui.available_height();
        let extra = if self.update.is_some() { 96.0 } else { 0.0 };
        let admin = sys::is_admin();
        let footer = if admin { 118.0 } else { 150.0 };
        ui.add_space((h - footer - extra).max(10.0));

        // nouvelle version : petite carte discrète
        if let Some((tag, url)) = self.update.clone() {
            Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.line))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        icon(ui, I_UPDATE, 14.0, pal.accent);
                        ui.label(RichText::new(trf("Version {0} disponible", "Version {0} available", &[&tag])).font(FontId::new(13.0, semibold())).color(pal.text));
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if link(ui, tr("Télécharger", "Download")).clicked() {
                            sys::open_url(&url);
                        }
                        ui.add_space(6.0);
                        if ui.add(egui::Label::new(RichText::new(tr("Ne plus vérifier", "Stop checking")).size(12.5).color(pal.muted)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            optimole::update::set_enabled(false);
                            self.update = None;
                        }
                    });
                });
            ui.add_space(12.0);
        }

        // droits : une ligne d'état, et le bouton pour tout débloquer
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            icon(ui, I_SHIELD, 14.0, if admin { pal.good } else { pal.warn });
            ui.label(RichText::new(if admin { tr("Mode administrateur", "Administrator mode") } else { tr("Mode limité", "Limited mode") }).size(13.0).color(pal.text));
        });
        if admin {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(egui::Label::new(muted(tr("Toutes les fonctions sont disponibles.", "Every feature is available."))).wrap());
            });
        } else if cfg!(target_os = "macos") {
            // macOS : pas de relance ; seules quelques actions demandent un compte administrateur
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.add(egui::Label::new(muted(tr("Certaines actions demandent un compte administrateur.", "Some actions need an administrator account."))).wrap());
            });
        } else {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                if secondary(ui, tr("Passer en administrateur", "Run as administrator"), true).clicked() {
                    if sys::relaunch_as_admin("") {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.toast(tr("Élévation annulée.", "Elevation cancelled."), pal.warn, now);
                    }
                }
            });
        }
        ui.add_space(14.0);
        rule(ui);
        ui.add_space(8.0);
        // langues : codes cliquables (la langue courante soulignée), aide à droite
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.x = 9.0;
            let cur = i18n::current();
            let mut chosen = None;
            let mut sel_rect = None;
            for l in Lang::ALL {
                let sel = l == cur;
                let g = ui.painter().layout_no_wrap(l.code().to_uppercase(), FontId::new(12.0, num()), pal.text);
                let (r, resp) = ui.allocate_exact_size(g.size() + vec2(0.0, 6.0), Sense::click());
                let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let col = if sel { pal.text } else { lerp_color(pal.faint, pal.text, h) };
                ui.painter().galley(r.min, g, col);
                if sel {
                    sel_rect = Some(r);
                }
                if resp.on_hover_text(l.native_name()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some(l);
                }
            }
            // soulignement émeraude qui glisse vers la langue choisie
            if let Some(r) = sel_rect {
                let x = ui.ctx().animate_value_with_time(egui::Id::new("lang-u-x"), r.min.x, 0.25);
                let w = ui.ctx().animate_value_with_time(egui::Id::new("lang-u-w"), r.width(), 0.25);
                ui.painter().rect_filled(egui::Rect::from_min_size(pos2(x, r.max.y - 2.0), vec2(w, 2.0)), CornerRadius::same(1), pal.accent);
            }
            if let Some(l) = chosen {
                self.set_lang(l);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icon_button(ui, I_HELP, tr("Revoir le guide", "Open the guide")).clicked() {
                    self.tour = Some(1);
                }
            });
        });
    }

    /// Barre de titre de Windows assortie au thème (Windows 11 ; ignoré ailleurs).
    fn apply_titlebar(&mut self, ctx: &egui::Context) {
        let dark = ctx.theme() == egui::Theme::Dark;
        if self.titlebar_dark == Some(dark) {
            return;
        }
        let pal = p();
        // Mica d'abord (Windows 11), sauf en mode capture où il faut des images opaques
        if self.shots.is_none() && std::env::var_os("OPTIMOLE_NO_MICA").is_none() {
            match sys::enable_mica("OptiMole", dark) {
                None => return,
                Some(true) => {
                    self.mica = true;
                    self.titlebar_dark = Some(dark);
                    return;
                }
                Some(false) => {}
            }
        }
        if sys::style_titlebar("OptiMole", dark, [pal.sidebar.r(), pal.sidebar.g(), pal.sidebar.b()], [pal.text.r(), pal.text.g(), pal.text.b()]) {
            self.titlebar_dark = Some(dark);
        }
    }

    fn draw_toast(&mut self, ctx: &egui::Context, now: f64) {
        let Some(t) = &self.toast else { return };
        if now > t.until {
            self.toast = None;
            return;
        }
        let fade = ((t.until - now) / 0.4).clamp(0.0, 1.0) as f32;
        // entrée : monte de 16 px en 250 ms
        let age = (now - (t.until - 3.5)) as f32;
        let rise = if reduced_motion() { 0.0 } else { (1.0 - ease_out((age / 0.25).clamp(0.0, 1.0))) * 16.0 };
        let (text, color) = (t.text.clone(), t.color);
        let pal = p();
        egui::Area::new(egui::Id::new("toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-28.0, -28.0 + rise))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(fade);
                Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 12))
                    .shadow(eframe::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(if is_dark() { 90 } else { 28 }) })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            mark(ui, color);
                            ui.label(RichText::new(text).size(14.0).color(pal.text));
                        });
                    });
            });
        motion::request_frame(ctx);
    }
}

/// Entrée de navigation (style Windows 11) : icône + libellé ; la sélection est une pastille teintée.
fn nav_item(ui: &mut egui::Ui, ic: char, label: &str, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ease_out(ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.18));
    let pal = p();
    let painter = ui.painter();
    if hover * (1.0 - sel) > 0.0 {
        painter.rect_filled(rect, CornerRadius::same(6), alpha(pal.sunk, hover * (1.0 - sel)));
    }
    let angle = motion::wiggle(ui.ctx(), resp.id, resp.hovered());
    let icol = lerp_color(lerp_color(pal.muted, pal.text, hover), pal.accent, sel);
    let g = painter.layout_no_wrap(ic.to_string(), FontId::new(16.0, icons()), icol);
    let c = pos2(rect.min.x + 22.0, rect.center().y);
    painter.add(egui::epaint::TextShape::new(c - g.size() / 2.0, g, icol).with_angle_and_anchor(angle, Align2::CENTER_CENTER));
    let col = lerp_color(lerp_color(pal.muted, pal.text, hover), pal.text, sel);
    painter.text(pos2(rect.min.x + 44.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::new(14.0, if selected { semibold() } else { FontFamily::Proportional }), col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // OPTIMOLE_PERF=1 : images/s, coût de l'interface et causes de redessin, dans %TEMP%\optimole-perf.txt
        static PERF_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let perf = *PERF_ON.get_or_init(|| std::env::var_os("OPTIMOLE_PERF").is_some());
        let perf_t0 = std::time::Instant::now();
        let causes: Vec<String> = if perf {
            ui.ctx().repaint_causes().iter().map(|c| format!("{}:{} {}", c.file.rsplit(['/', '\\']).next().unwrap_or(""), c.line, c.reason)).collect()
        } else {
            Vec::new()
        };
        self.ui_inner(ui);
        if perf {
            PERF.with(|p| {
                let mut p = p.borrow_mut();
                p.0 += 1;
                p.1 += perf_t0.elapsed().as_secs_f64();
                for c in causes {
                    *p.3.entry(c).or_insert(0) += 1;
                }
                if p.2.elapsed().as_secs_f64() > 5.0 {
                    let mut top: Vec<(String, u32)> = p.3.drain().collect();
                    top.sort_by(|a, b| b.1.cmp(&a.1));
                    let causes: Vec<String> = top.iter().take(5).map(|(k, n)| format!("    {n} × {k}")).collect();
                    let line = format!("{:.1} images/s, {:.2} ms par image (interface)\n{}\n", p.0 as f64 / p.2.elapsed().as_secs_f64(), 1000.0 * p.1 / p.0.max(1) as f64, causes.join("\n"));
                    let path = std::env::temp_dir().join("optimole-perf.txt");
                    let _ = std::fs::OpenOptions::new().create(true).append(true).open(path).and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
                    p.0 = 0;
                    p.1 = 0.0;
                    p.2 = std::time::Instant::now();
                }
            });
        }
    }

    /// Fond transparent : le matériau Mica de Windows 11 peut apparaître derrière la barre latérale.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // filet de sécurité : jamais d'appli laissée en pause
        if self.game.session.is_some() || optimole::gamesession::active().is_some() {
            optimole::gamesession::end();
        }
    }
}

thread_local! {
    static PERF: std::cell::RefCell<(u64, f64, std::time::Instant, std::collections::HashMap<String, u32>)> =
        std::cell::RefCell::new((0, 0.0, std::time::Instant::now(), std::collections::HashMap::new()));
}

impl App {
    fn ui_inner(&mut self, ui: &mut egui::Ui) {
        let now = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        set_dark(ctx.theme() == egui::Theme::Dark);
        let pal = p();
        // rythme des animations : rien en arrière-plan, ralenti après une minute sans geste
        let (focused, minimized, active) =
            ui.input(|i| (i.raw.focused, i.viewport().minimized.unwrap_or(false), !i.raw.events.is_empty() || i.pointer.is_moving()));
        if active {
            self.last_input = now;
        }
        motion::set_pace((focused && !minimized) || self.shots.is_some(), now - self.last_input > 60.0);
        self.poll_jobs(&ctx);
        // le relevé en direct ne redessine que les pages qui l'affichent
        let measures = matches!(self.page, Page::Home | Page::Disk | Page::Game | Page::Slow);
        self.live.want(measures && self.tour.is_none(), self.page == Page::Home);
        clean::poll(self, &ctx, now);
        tune::poll(self, &ctx, now);
        care::poll(self, &ctx, now);
        oneclick::poll(self, &ctx, now);
        disk::poll(self, &ctx, now);
        game::poll(self, &ctx, now);
        shots::step(self, &ctx, now);
        self.apply_titlebar(&ctx);

        // Raccourcis : Ctrl+1 à Ctrl+9 pour les rubriques.
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8, egui::Key::Num9];
        let pages = [Page::Home, Page::Slow, Page::Clean, Page::Disk, Page::Optimize, Page::Game, Page::Startup, Page::Repair, Page::Restore];
        if self.tour.is_none() {
            for (k, pg) in keys.iter().zip(pages) {
                if ui.input(|i| i.modifiers.command && i.key_pressed(*k)) {
                    self.go(pg, now);
                }
            }
        }
        // Fermer la fenêtre termine une session de jeu en cours.
        if ui.input(|i| i.viewport().close_requested()) && self.game.session.is_some() {
            game::end(self, now);
        }

        // Changement de langue : l'interface s'estompe et revient (350 ms), les sections remontent en cascade.
        if self.lang_since == -1.0 {
            self.lang_since = now;
            self.page_since = now;
        }
        // opacité du contenu juste après un changement de langue (les fonds ne bougent pas)
        let lang_fade = if reduced_motion() {
            1.0
        } else {
            let t = (((now - self.lang_since) / 0.3) as f32).clamp(0.0, 1.0);
            if t < 1.0 {
                motion::request_frame(ui.ctx());
            }
            0.55 + 0.45 * ease_out(t)
        };

        if self.tour.is_some() {
            tour::show(self, ui, now);
            return;
        }

        if cfg!(target_os = "macos") {
            let strip = egui::Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 30.0));
            if ui.interact(strip, egui::Id::new("drag-window"), Sense::drag()).drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
        // fond de fenêtre (barre latérale) sous le calque arrondi du contenu ; avec Mica, un voile
        // aux couleurs de la marque laisse passer le matériau de Windows
        let base = if self.mica { alpha(pal.sidebar, if is_dark() { 0.55 } else { 0.5 }) } else { pal.sidebar };
        ui.painter().rect_filled(ui.max_rect(), 0.0, base);
        egui::Panel::left("nav")
            .exact_size(244.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 14 }))
            .show(ui, |ui| {
                ui.multiply_opacity(lang_fade);
                self.sidebar(ui, now)
            });

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.bg)
                    .stroke(Stroke::new(1.0, pal.line))
                    .corner_radius(CornerRadius { nw: 10, ne: 0, sw: 0, se: 0 })
                    .inner_margin(Margin { left: 40, right: 40, top: 30, bottom: 0 }),
            )
            .show(ui, |ui| {
                let t = if reduced_motion() { 1.0 } else { (((now - self.page_since) / 0.2) as f32).clamp(0.0, 1.0) };
                if t < 1.0 {
                    motion::request_frame(ui.ctx());
                }
                ui.multiply_opacity(ease_out(t) * lang_fade);
                let slide = motion::spring_from(ui.ctx(), egui::Id::new(("page-slide", self.page_since.to_bits())), 1.0, 0.0, 150.0, 0.8);
                let inner = ui.max_rect().translate(vec2(28.0 * slide, 0.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| match self.page {
                    Page::Home => home::show(self, ui, now),
                    Page::OneClick => oneclick::show(self, ui, now),
                    Page::Slow => slow::show(self, ui, now),
                    Page::Clean => clean::show(self, ui, now),
                    Page::Disk => disk::show(self, ui, now),
                    Page::Game => game::show(self, ui, now),
                    Page::Optimize => tune::show_optimize(self, ui, now),
                    Page::Startup => tune::show_startup(self, ui, now),
                    Page::Repair => care::show_repair(self, ui, now),
                    Page::Restore => care::show_restore(self, ui, now),
                });
            });

        self.draw_toast(&ctx, now);
    }

}

// ───────────── Polices et style ─────────────

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    #[cfg(windows)]
    let dir = sys::windir().join("Fonts");
    #[cfg(target_os = "macos")]
    let dir = std::path::PathBuf::from("/System/Library/Fonts");
    let read = |files: &[&str]| files.iter().find_map(|f| std::fs::read(dir.join(f)).ok());
    let base: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    // Segoe UI Variable (Windows 11) : graisse et taille optique réglées par instance ;
    // sinon (Windows 10) les fichiers Segoe UI classiques.
    let add = |fonts: &mut FontDefinitions, key: &str, bytes: &Option<Vec<u8>>, axes: Option<(f32, f32)>| -> bool {
        let Some(b) = bytes else { return false };
        let mut fd = FontData::from_owned(b.clone());
        if let Some((wght, opsz)) = axes {
            fd = fd.tweak(FontTweak { coords: VariationCoords::new([("wght", wght), ("opsz", opsz)]), ..Default::default() });
        }
        fonts.font_data.insert(key.to_string(), Arc::new(fd));
        true
    };
    #[cfg(windows)]
    let (ok, has_icons) = {
        let var = read(&["SegUIVar.ttf"]);
        let ok = if var.is_some() {
            add(&mut fonts, "body", &var, Some((400.0, 10.5)))
                && add(&mut fonts, "body-semi", &var, Some((600.0, 10.5)))
                && add(&mut fonts, "num", &var, Some((500.0, 10.5)))
                && add(&mut fonts, "disp", &var, Some((640.0, 36.0)))
                && add(&mut fonts, "disp-light", &var, Some((330.0, 36.0)))
        } else {
            let regular = read(&["segoeui.ttf"]);
            let semi = read(&["seguisb.ttf", "segoeuib.ttf"]);
            add(&mut fonts, "body", &regular, None)
                && add(&mut fonts, "body-semi", &semi, None)
                && add(&mut fonts, "num", &semi, None)
                && add(&mut fonts, "disp", &semi, None)
                && add(&mut fonts, "disp-light", &read(&["segoeuisl.ttf", "segoeui.ttf"]), None)
        };
        (ok, add(&mut fonts, "icons", &read(&["SegoeIcons.ttf", "segmdl2.ttf"]), None))
    };
    // macOS : San Francisco (police du système, variable) et icônes Phosphor embarquées
    #[cfg(target_os = "macos")]
    let (ok, has_icons) = {
        let sf = read(&["SFNS.ttf"]);
        let ok = if sf.is_some() {
            add(&mut fonts, "body", &sf, Some((400.0, 17.0)))
                && add(&mut fonts, "body-semi", &sf, Some((600.0, 17.0)))
                && add(&mut fonts, "num", &sf, Some((500.0, 17.0)))
                && add(&mut fonts, "disp", &sf, Some((640.0, 28.0)))
                && add(&mut fonts, "disp-light", &sf, Some((330.0, 28.0)))
        } else {
            let h = read(&["HelveticaNeue.ttc", "Helvetica.ttc"]);
            add(&mut fonts, "body", &h, None)
                && add(&mut fonts, "body-semi", &h, None)
                && add(&mut fonts, "num", &h, None)
                && add(&mut fonts, "disp", &h, None)
                && add(&mut fonts, "disp-light", &h, None)
        };
        fonts.font_data.insert("icons".into(), Arc::new(egui_phosphor::Variant::Regular.font_data()));
        (ok, true)
    };

    let chain = |first: Option<&str>| {
        let mut v: Vec<String> = Vec::new();
        if let Some(f) = first {
            v.push(f.into());
        }
        v.extend(base.iter().cloned());
        v
    };
    let pick = |k: &'static str| ok.then_some(k);
    fonts.families.insert(FontFamily::Proportional, chain(pick("body")));
    fonts.families.insert(semibold(), chain(pick("body-semi")));
    fonts.families.insert(display(), chain(pick("disp")));
    fonts.families.insert(display_light(), chain(pick("disp-light")));
    fonts.families.insert(num(), chain(pick("num")));
    fonts.families.insert(icons(), chain(has_icons.then_some("icons")));
    ctx.set_fonts(fonts);
}

fn visuals_for(pal: &Pal, dark: bool) -> egui::Visuals {
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = pal.bg;
    v.window_fill = pal.surface;
    v.window_stroke = Stroke::new(1.0, pal.line);
    v.extreme_bg_color = pal.sunk;
    v.faint_bg_color = pal.surface;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.text);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.line);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.bg_fill = pal.surface;
        w.weak_bg_fill = pal.surface;
        w.bg_stroke = Stroke::new(1.0, pal.line);
        w.fg_stroke = Stroke::new(1.0, pal.text);
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.faint);
    v.selection.bg_fill = alpha(pal.accent, 0.25);
    v.selection.stroke = Stroke::new(1.0, pal.accent);
    v.hyperlink_color = pal.accent;
    v
}

fn setup_style(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Light, visuals_for(&LIGHT, false));
    ctx.set_visuals_of(egui::Theme::Dark, visuals_for(&DARK, true));
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles.insert(Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(Button, FontId::new(14.0, semibold()));
        s.text_styles.insert(Heading, FontId::new(26.0, display()));
        s.text_styles.insert(Small, FontId::new(12.0, FontFamily::Proportional));
        s.spacing.item_spacing = vec2(10.0, 6.0);
        // barres de défilement discrètes : visibles seulement au survol
        let mut sc = egui::style::ScrollStyle::floating();
        sc.floating_allocated_width = 18.0; // la barre ne recouvre jamais le contenu
        sc.dormant_handle_opacity = 0.0;
        sc.dormant_background_opacity = 0.0;
        s.spacing.scroll = sc;
    });
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OptiMole")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([980.0, 640.0])
            .with_transparent(std::env::var_os("OPTIMOLE_OPAQUE").is_none())
            .with_icon(Arc::new(window_icon()))
            .with_fullsize_content_view(cfg!(target_os = "macos"))
            .with_titlebar_shown(!cfg!(target_os = "macos"))
            .with_title_shown(!cfg!(target_os = "macos")),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("OptiMole", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

/// En-tête de page : nom de la rubrique, titre, une phrase.
pub fn page_header(ui: &mut egui::Ui, n: &str, title_text: &str, sub: &str) {
    // marge : la zone de défilement rognerait les accents des capitales (É)
    ui.add_space(4.0);
    // « 05 · Session de jeu » → « Session de jeu » : plus de numérotation
    overline(ui, n.rsplit(" · ").next().unwrap_or(n));
    ui.add_space(2.0);
    title(ui, title_text);
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(sub).size(14.0).color(p().muted)).wrap());
    ui.add_space(24.0);
}
