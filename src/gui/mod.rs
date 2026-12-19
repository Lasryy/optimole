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
        ui.add_space(28.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            logo(ui, 28.0);
            ui.add_space(2.0);
            ui.label(RichText::new("OptiMole").font(FontId::new(21.0, display())).color(pal.text));
        });
        ui.add_space(36.0);

        let items = [
            (Page::Home, tr("Vue d'ensemble", "Overview")),
            (Page::Clean, tr("Nettoyage", "Cleaning")),
            (Page::Disk, tr("Espace disque", "Disk space")),
            (Page::Optimize, tr("Optimisation", "Tuning")),
            (Page::Game, tr("Session de jeu", "Game session")),
            (Page::Startup, tr("Démarrage", "Startup")),
            (Page::Repair, tr("Réparation", "Repair")),
            (Page::Restore, tr("Restauration", "Restore")),
        ];
        let mut rects = Vec::new();
        let mut sel_idx = 0usize;
        for (i, (page, label)) in items.iter().enumerate() {
            let selected = self.page == *page || (*page == Page::Home && self.page == Page::OneClick);
            if selected {
                sel_idx = i;
            }
            let r = nav_item(ui, i + 1, label, selected);
            rects.push(r.rect);
            if r.clicked() {
                self.go(*page, now);
            }
        }
        // repère argile qui glisse d'une rubrique à l'autre
        if let Some(r) = rects.get(sel_idx) {
            let y = if reduced_motion() { r.center().y } else { ui.ctx().animate_value_with_time(egui::Id::new("nav-mark"), r.center().y, 0.28) };
            ui.painter().rect_filled(egui::Rect::from_center_size(pos2(r.min.x + 1.5, y), vec2(3.0, 18.0)), CornerRadius::same(1), pal.clay);
        }

        let h = ui.available_height();
        let extra = if self.update.is_some() { 74.0 } else { 0.0 };
        ui.add_space((h - 210.0 - extra).max(10.0));
        if let Some((tag, url)) = self.update.clone() {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                mark(ui, pal.accent);
                ui.label(RichText::new(trf("Version {0} disponible", "Version {0} available", &[&tag])).size(13.0).color(pal.text));
            });
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                if link(ui, tr("Télécharger", "Download")).clicked() {
                    sys::open_url(&url);
                }
            });
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                if ui.add(egui::Label::new(RichText::new(tr("Ne plus vérifier", "Stop checking")).size(12.0).color(pal.muted)).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    optimole::update::set_enabled(false);
                    self.update = None;
                }
            });
            ui.add_space(10.0);
        }
        rule(ui);
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            let col = if sys::is_admin() { pal.good } else { pal.warn };
            mark(ui, col);
            ui.label(RichText::new(if sys::is_admin() { tr("Mode administrateur", "Administrator mode") } else { tr("Mode limité", "Limited mode") }).size(13.0).color(pal.text));
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            if sys::is_admin() {
                ui.add(egui::Label::new(muted(tr("Toutes les fonctions sont disponibles.", "Every feature is available."))).wrap());
            } else if link(ui, tr("Passer en administrateur", "Run as administrator")).clicked() {
                if sys::relaunch_as_admin("") {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                } else {
                    self.toast(tr("Élévation annulée.", "Elevation cancelled."), pal.warn, now);
                }
            }
        });
        ui.add_space(16.0);
        // langues : codes cliquables, la langue courante en argile
        ui.horizontal_wrapped(|ui| {
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            let cur = i18n::current();
            let mut chosen = None;
            let mut sel_rect = None;
            for l in Lang::ALL {
                let sel = l == cur;
                let g = ui.painter().layout_no_wrap(l.code().to_uppercase(), FontId::new(12.5, num()), pal.text);
                let (r, resp) = ui.allocate_exact_size(g.size() + vec2(0.0, 4.0), Sense::click());
                let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
                let col = if sel { pal.clay } else { lerp_color(pal.muted, pal.text, h) };
                ui.painter().galley(r.min, g, col);
                if sel {
                    sel_rect = Some(r);
                }
                if resp.on_hover_text(l.native_name()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some(l);
                }
            }
            // soulignement argile qui glisse vers la langue choisie
            if let Some(r) = sel_rect {
                let x = ui.ctx().animate_value_with_time(egui::Id::new("lang-u-x"), r.min.x, 0.25);
                let w = ui.ctx().animate_value_with_time(egui::Id::new("lang-u-w"), r.width(), 0.25);
                ui.painter().hline(x..=x + w, r.max.y, Stroke::new(1.5, pal.clay));
            }
            if let Some(l) = chosen {
                self.set_lang(l);
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            if link(ui, tr("Revoir le guide", "Open the guide")).clicked() {
                self.tour = Some(1);
            }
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
                    .inner_margin(Margin::symmetric(16, 11))
                    .shadow(eframe::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(40) })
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

/// Entrée de navigation : numéro discret + libellé ; la sélection est un trait argile.
fn nav_item(ui: &mut egui::Ui, n: usize, label: &str, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 35.0), Sense::click());
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
    let sel = ease_out(ui.ctx().animate_bool_with_time(resp.id.with("s"), selected, 0.2));
    let pal = p();
    let painter = ui.painter();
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

        egui::Panel::left("nav")
            .exact_size(226.0)
            .resizable(false)
            .frame(Frame::new().fill(pal.sidebar).inner_margin(Margin::symmetric(16, 0)))
            .show(ui, |ui| {
                ui.multiply_opacity(lang_fade);
                self.sidebar(ui, now)
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(pal.bg).inner_margin(Margin { left: 48, right: 48, top: 34, bottom: 0 }))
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
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.muted);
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
        s.text_styles.insert(Body, FontId::new(14.5, FontFamily::Proportional));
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
    ui.add(egui::Label::new(RichText::new(sub).size(14.5).color(p().muted)).wrap());
    ui.add_space(26.0);
}
