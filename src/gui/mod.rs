//! Application fenêtrée d'OptiMole (egui/eframe).

mod care;
mod clean;
mod disk;
mod game;
mod home;
mod live;
mod oneclick;
mod shots;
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
        // le diagnostic reste à jour : refait toutes les 45 s sur la vue d'ensemble, et après chaque action
        let on_home = matches!(self.page, Page::Home | Page::OneClick);
        let stale = now - self.diag_at > 45.0;
        if self.diag_job.is_none() && on_home && (self.diag.is_none() || stale) && self.shots.is_none() {
            self.start_diag(ctx);
        }
        if self.diag.is_none() && self.diag_job.is_none() {
            self.start_diag(ctx);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, now: f64) {
        let pal = p();
        ui.add_space(22.0);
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
            (Page::Clean, I_BROOM, tr("Nettoyage", "Cleaning")),
            (Page::Disk, I_DRIVE, tr("Espace disque", "Disk space")),
            (Page::Optimize, I_TUNE, tr("Optimisation", "Tuning")),
            (Page::Game, I_GAME, tr("Session de jeu", "Game session")),
            (Page::Startup, I_POWER, tr("Démarrage", "Startup")),
            (Page::Repair, I_REPAIR, tr("Réparation", "Repair")),
            (Page::Restore, I_HISTORY, tr("Restauration", "Restore")),
        ];
        let mut rects = Vec::new();
        let mut sel_idx = 0usize;
        for (i, (page, ic, label)) in items.iter().enumerate() {
            let selected = self.page == *page || (*page == Page::Home && self.page == Page::OneClick);
            if selected {
                sel_idx = i;
            }
            let r = nav_item(ui, *ic, label, selected);
            rects.push(r.rect);
            if r.on_hover_text(format!("Ctrl+{}", i + 1)).clicked() {
                self.go(*page, now);
            }
            ui.add_space(2.0);
        }
        // repère émeraude qui glisse d'une rubrique à l'autre
        if let Some(r) = rects.get(sel_idx) {
            let y = if reduced_motion() { r.center().y } else { ui.ctx().animate_value_with_time(egui::Id::new("nav-mark"), r.center().y, 0.25) };
            ui.painter().rect_filled(egui::Rect::from_center_size(pos2(r.min.x + 2.0, y), vec2(3.0, 16.0)), CornerRadius::same(2), pal.accent);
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
        ctx.request_repaint();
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
    let fill = lerp_color(alpha(pal.sunk, hover), tint(pal.accent, pal.sidebar, if is_dark() { 0.14 } else { 0.10 }), sel);
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    paint_icon(painter, pos2(rect.min.x + 22.0, rect.center().y), ic, 16.0, lerp_color(lerp_color(pal.muted, pal.text, hover), pal.accent, sel));
    let col = lerp_color(lerp_color(pal.muted, pal.text, hover), pal.text, sel);
    painter.text(pos2(rect.min.x + 44.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::new(14.0, if selected { semibold() } else { FontFamily::Proportional }), col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let now = ui.input(|i| i.time);
        let ctx = ui.ctx().clone();
        set_dark(ctx.theme() == egui::Theme::Dark);
        let pal = p();
        self.poll_jobs(&ctx);
        // le relevé en direct ne redessine que les pages qui l'affichent
        let measures = matches!(self.page, Page::Home | Page::Disk | Page::Game);
        self.live.want(measures && self.tour.is_none(), self.page == Page::Home);
        clean::poll(self, &ctx, now);
        tune::poll(self, &ctx, now);
        care::poll(self, &ctx, now);
        oneclick::poll(self, &ctx, now);
        disk::poll(self, &ctx, now);
        game::poll(self, &ctx, now);
        shots::step(self, &ctx, now);
        self.apply_titlebar(&ctx);

        // Raccourcis : Ctrl+1 à Ctrl+8 pour les rubriques.
        let keys = [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6, egui::Key::Num7, egui::Key::Num8];
        let pages = [Page::Home, Page::Clean, Page::Disk, Page::Optimize, Page::Game, Page::Startup, Page::Repair, Page::Restore];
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
                ui.ctx().request_repaint();
            }
            0.55 + 0.45 * ease_out(t)
        };

        if self.tour.is_some() {
            tour::show(self, ui, now);
            return;
        }

        // fond de fenêtre (barre latérale) sous le calque arrondi du contenu
        ui.painter().rect_filled(ui.max_rect(), 0.0, pal.sidebar);
        egui::Panel::left("nav")
            .exact_size(244.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin { left: 12, right: 12, top: 0, bottom: 14 }))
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
                    ui.ctx().request_repaint();
                }
                ui.multiply_opacity(ease_out(t) * lang_fade);
                match self.page {
                    Page::Home => home::show(self, ui, now),
                    Page::OneClick => oneclick::show(self, ui, now),
                    Page::Clean => clean::show(self, ui, now),
                    Page::Disk => disk::show(self, ui, now),
                    Page::Game => game::show(self, ui, now),
                    Page::Optimize => tune::show_optimize(self, ui, now),
                    Page::Startup => tune::show_startup(self, ui, now),
                    Page::Repair => care::show_repair(self, ui, now),
                    Page::Restore => care::show_restore(self, ui, now),
                }
            });

        self.draw_toast(&ctx, now);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // filet de sécurité : jamais d'appli laissée en pause
        if self.game.session.is_some() || optimole::gamesession::active().is_some() {
            optimole::gamesession::end();
        }
    }
}

// ───────────── Polices et style ─────────────

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let dir = sys::windir().join("Fonts");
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
    let has_icons = add(&mut fonts, "icons", &read(&["SegoeIcons.ttf", "segmdl2.ttf"]), None);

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
            .with_icon(Arc::new(window_icon())),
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
