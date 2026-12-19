//! Visite guidée : s'affiche au premier lancement (et via « Guide » dans la barre latérale).
//! Étape 1 : choix de la langue. Ensuite : une étape par grande fonction.

use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, Key, Layout, RichText, Sense, Stroke};

use super::w::*;
use super::App;
use optimole::i18n::{self, tr, Lang};
use optimole::sys;

pub const STEPS: usize = 6;

fn flag() -> std::path::PathBuf {
    optimole::logx::data_dir().join("onboarded")
}

pub fn should_show() -> bool {
    !flag().exists()
}

fn finish(app: &mut App, now: f64) {
    let _ = std::fs::write(flag(), "1");
    if !i18n::has_saved_choice() {
        i18n::set(i18n::current());
    }
    app.tour = None;
    app.page_since = now;
}

struct Step {
    overline: &'static str,
    title: &'static str,
    body: &'static str,
    points: [&'static str; 3],
    /// Icône de la rubrique présentée (None : accueil et fin, avec le logo).
    icon: Option<char>,
}

fn step(i: usize) -> Step {
    match i {
        0 => Step {
            overline: tr("Bienvenue", "Welcome"),
            title: tr("Un PC plus léger, sans rien casser.", "A lighter PC, without breaking anything."),
            body: tr(
                "OptiMole nettoie et règle Windows en douceur. Choisissez d'abord votre langue.",
                "OptiMole cleans and tunes Windows gently. First, pick your language.",
            ),
            points: ["", "", ""],
            icon: None,
        },
        1 => Step {
            overline: tr("Vue d'ensemble", "Overview"),
            title: tr("Voir ce qui ralentit le PC.", "See what slows your PC down."),
            body: tr(
                "Une analyse rapide, en lecture seule, qui explique les problèmes en mots simples.",
                "A quick, read-only check that explains problems in plain words.",
            ),
            points: [
                tr("Une note de santé sur 100", "A health score out of 100"),
                tr("Chaque problème avec un bouton pour le corriger", "Every issue with a button to fix it"),
                tr("Rien n'est modifié pendant l'analyse", "Nothing is changed while it checks"),
            ],
            icon: Some(I_HOME),
        },
        2 => Step {
            overline: tr("Nettoyage", "Cleaning"),
            title: tr("Libérer de la place.", "Free up space."),
            body: tr(
                "Caches de navigateurs, d'applis et de jeux, fichiers temporaires et journaux inutiles.",
                "Browser, app and game caches, temporary files and leftover logs.",
            ),
            points: [
                tr("Tailles affichées avant toute suppression", "Sizes shown before anything is deleted"),
                tr("Jamais une appli ouverte, jamais vos documents", "Never an open app, never your documents"),
                tr("Mots de passe, cookies et sessions protégés", "Passwords, cookies and sessions are protected"),
            ],
            icon: Some(I_BROOM),
        },
        3 => Step {
            overline: tr("Optimisation", "Tuning"),
            title: tr("Rendre Windows plus vif.", "Make Windows snappier."),
            body: tr(
                "Des réglages éprouvés pour la réactivité et les jeux, choisis pour vous ou un par un.",
                "Proven settings for responsiveness and gaming, picked for you or one by one.",
            ),
            points: [
                tr("Profils Recommandé, Gaming ou Personnalisé", "Recommended, Gaming or Custom profiles"),
                tr("Chaque valeur d'origine est sauvegardée", "Every original value is backed up"),
                tr("Tout s'annule en un clic dans Restauration", "Everything can be undone in Restore"),
            ],
            icon: Some(I_TUNE),
        },
        4 => Step {
            overline: tr("Démarrage et réparation", "Startup and repair"),
            title: tr("Démarrer plus vite, réparer les lenteurs.", "Start faster, fix the slowdowns."),
            body: tr(
                "Désactivez ce qui se lance pour rien et entretenez Windows avec ses propres outils.",
                "Turn off what launches for nothing and maintain Windows with its own tools.",
            ),
            points: [
                tr("Programmes au démarrage, comme le Gestionnaire des tâches", "Startup apps, just like Task Manager"),
                tr("Entretien rapide : DNS, mémoire, SSD", "Quick care: DNS, memory, SSD"),
                tr("Réparation des fichiers système (DISM, SFC)", "System file repair (DISM, SFC)"),
            ],
            icon: Some(I_REPAIR),
        },
        _ => Step {
            overline: tr("C'est parti", "Let's go"),
            title: tr("Prêt à creuser.", "Ready to dig in."),
            body: tr(
                "Le plus simple : « Optimiser en 1 clic » sur la vue d'ensemble. Vous verrez tout avant que quoi que ce soit ne change.",
                "Easiest start: “One-click optimise” on the overview. You'll see everything before anything changes.",
            ),
            points: [
                tr("Mode administrateur : débloque toutes les fonctions", "Administrator mode unlocks every feature"),
                tr("Ce guide reste accessible via « Guide »", "This guide stays available under “Guide”"),
                "",
            ],
            icon: None,
        },
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let Some(i) = app.tour else { return };
    let pal = p();
    let st = step(i);
    let mut next = ui.input(|inp| inp.key_pressed(Key::Enter));
    let mut back = false;
    let skip = ui.input(|inp| inp.key_pressed(Key::Escape));

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(pal.bg).inner_margin(egui::Margin { left: 72, right: 72, top: 48, bottom: 40 }))
        .show(ui, |ui| {
            let full = ui.available_rect_before_wrap();
            // En-tête : marque + barre de progression
            ui.horizontal(|ui| {
                logo(ui, 30.0);
                ui.add_space(4.0);
                ui.label(RichText::new("OptiMole").font(FontId::new(21.0, display())).color(pal.text));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if i < STEPS - 1 && link(ui, tr("Passer le guide", "Skip the guide")).clicked() {
                        finish(app, now);
                    }
                });
            });
            ui.add_space(14.0);
            let (bar, _) = ui.allocate_exact_size(vec2(full.width(), 3.0), Sense::hover());
            let seg = (bar.width() - 8.0 * (STEPS as f32 - 1.0)) / STEPS as f32;
            for k in 0..STEPS {
                let r = egui::Rect::from_min_size(bar.min + vec2(k as f32 * (seg + 8.0), 0.0), vec2(seg, 3.0));
                let t = ui.ctx().animate_bool_with_time(egui::Id::new(("tourbar", k)), k <= i, 0.3);
                ui.painter().rect_filled(r, CornerRadius::same(1), lerp_color(pal.line, pal.brand, t));
            }

            // Contenu : texte à gauche, illustration à droite
            let t = ease_out(ui.ctx().animate_value_with_time(egui::Id::new(("tourstep", i)), 1.0, 0.4));
            ui.multiply_opacity(t);
            ui.add_space(70.0 - 16.0 * t);
            ui.horizontal(|ui| {
                let left = (ui.available_width() * 0.56).min(620.0);
                ui.vertical(|ui| {
                    ui.set_width(left);
                    overline(ui, &format!("{} / {}  ·  {}", i + 1, STEPS, st.overline));
                    ui.add_space(10.0);
                    ui.add(egui::Label::new(RichText::new(st.title).font(FontId::new(42.0, display())).color(pal.text)).wrap());
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(RichText::new(st.body).size(17.0).color(pal.muted)).wrap());
                    ui.add_space(26.0);
                    if i == 0 {
                        language_list(app, ui);
                    } else {
                        for pt in st.points.iter().filter(|s| !s.is_empty()) {
                            ui.horizontal(|ui| {
                                mark(ui, pal.brand);
                                ui.add_space(4.0);
                                ui.label(RichText::new(*pt).size(15.5).color(pal.text));
                            });
                            ui.add_space(6.0);
                        }
                    }
                    ui.add_space(34.0);
                    ui.horizontal(|ui| {
                        let last = i == STEPS - 1;
                        if primary_big(ui, if last { tr("Commencer", "Get started") } else { tr("Suivant", "Next") }, true).clicked() {
                            next = true;
                        }
                        if last && !sys::is_admin() {
                            ui.add_space(8.0);
                            if secondary(ui, tr("Relancer en administrateur", "Restart as administrator"), true).clicked() {
                                let _ = std::fs::write(flag(), "1");
                                if sys::relaunch_as_admin("") {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            }
                        }
                        if i > 0 {
                            ui.add_space(14.0);
                            ui.vertical(|ui| {
                                ui.add_space(14.0);
                                if link_back(ui, tr("Retour", "Back")).clicked() {
                                    back = true;
                                }
                            });
                        }
                    });
                    ui.add_space(10.0);
                    ui.label(RichText::new(tr("Entrée : suivant  ·  Échap : passer", "Enter: next  ·  Esc: skip")).size(12.5).color(pal.faint));
                });
                ui.add_space(40.0);
                ui.vertical(|ui| {
                    let w = ui.available_width();
                    match st.icon {
                        Some(ic) => {
                            // tuile teintée avec l'icône de la rubrique ; elle se pose en douceur
                            ui.add_space(30.0);
                            let s = w.min(240.0);
                            let (r, _) = ui.allocate_exact_size(vec2(s, s), Sense::hover());
                            let t = if reduced_motion() { 1.0 } else { ui.ctx().animate_value_with_time(egui::Id::new(("tour-tile", i)), 1.0, 0.5) };
                            let e = ease_out(t);
                            let r = r.translate(vec2(0.0, (1.0 - e) * 10.0));
                            ui.painter().rect_filled(r, CornerRadius::same(28), tint(pal.accent, pal.bg, if is_dark() { 0.14 } else { 0.10 }));
                            paint_icon(ui.painter(), r.center(), ic, s * 0.36, alpha(pal.accent, e));
                            let m = egui::Rect::from_min_size(r.min + vec2(18.0, 18.0), vec2(34.0, 34.0));
                            draw_mark(ui.painter(), m, alpha(pal.brand, e), alpha(pal.text, e), tint(pal.accent, pal.bg, if is_dark() { 0.14 } else { 0.10 }));
                        }
                        None => {
                            ui.add_space(40.0);
                            let s = w.min(240.0);
                            let (r, _) = ui.allocate_exact_size(vec2(s, s), Sense::hover());
                            draw_mark(ui.painter(), r, pal.brand, pal.text, pal.bg);
                        }
                    }
                });
            });
        });

    if skip {
        finish(app, now);
    } else if back && i > 0 {
        app.tour = Some(i - 1);
    } else if next {
        if i + 1 >= STEPS {
            finish(app, now);
        } else {
            app.tour = Some(i + 1);
        }
    }
}

fn language_list(app: &mut App, ui: &mut egui::Ui) {
    let pal = p();
    let cur = i18n::current();
    let mut chosen: Option<Lang> = None;
    egui::Grid::new("langs").num_columns(2).spacing(vec2(10.0, 10.0)).show(ui, |ui| {
        for (k, l) in Lang::ALL.into_iter().enumerate() {
            let sel = l == cur;
            let (r, resp) = ui.allocate_exact_size(vec2(220.0, 46.0), Sense::click());
            let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || sel, 0.12);
            let painter = ui.painter();
            painter.rect(
                r,
                CornerRadius::same(8),
                if sel { pal.surface } else { Color32::TRANSPARENT },
                Stroke::new(if sel { 1.5 } else { 1.0 }, lerp_color(pal.line, if sel { pal.accent } else { pal.muted }, h)),
                egui::StrokeKind::Inside,
            );
            painter.text(r.left_center() + vec2(16.0, 0.0), egui::Align2::LEFT_CENTER, l.native_name(), FontId::new(15.5, if sel { semibold() } else { egui::FontFamily::Proportional }), pal.text);
            painter.text(r.right_center() - vec2(16.0, 0.0), egui::Align2::RIGHT_CENTER, l.code().to_uppercase(), FontId::new(12.0, num()), pal.faint);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                chosen = Some(l);
            }
            if k % 2 == 1 {
                ui.end_row();
            }
        }
    });
    if let Some(l) = chosen {
        app.set_lang(l);
    }
}
