//! Page Session de jeu : met en pause les applis de fond le temps de jouer, puis remet tout.

use eframe::egui::{self, FontId, Layout, RichText};

use super::w::*;
use super::{pl, App, Job};
use optimole::gamesession::{self, Candidate, Session};
use optimole::i18n::{tr, trf};
use optimole::ui::fmt_bytes;
use optimole::{optimize, sys};

#[derive(Default)]
pub struct GamePage {
    candidates: Option<Vec<Candidate>>,
    sel: Vec<bool>,
    purge: bool,
    performance: bool,
    lasso: bool,
    starting: Option<Job<Session>>,
    pub session: Option<Session>,
    started_at: f64,
    freed: u64,
    loaded: bool,
    /// Liste relue en arrière-plan toutes les 3 s : la mémoire affichée reste vraie.
    refresh: Option<Job<Vec<Candidate>>>,
    refreshed_at: f64,
}

impl GamePage {
    pub fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.session = gamesession::active();
        self.lasso = optimize::process_lasso_running();
        self.purge = sys::is_admin();
        self.performance = !self.lasso;
        let c = gamesession::candidates();
        self.sel = c.iter().map(|c| c.suggested).collect();
        self.candidates = Some(c);
    }
}

pub fn poll(app: &mut App, ctx: &egui::Context, now: f64) {
    // liste des applis tenue à jour tant qu'aucune session ne tourne
    let g = &mut app.game;
    if let Some(j) = &mut g.refresh {
        if let Some(fresh) = j.poll() {
            g.refresh = None;
            g.refreshed_at = now;
            if g.session.is_none() && g.starting.is_none() {
                // le choix de l'utilisateur est gardé, appli par appli
                let old: std::collections::HashMap<String, bool> =
                    g.candidates.iter().flatten().zip(&g.sel).map(|(c, s)| (c.name.clone(), *s)).collect();
                g.sel = fresh.iter().map(|c| old.get(&c.name).copied().unwrap_or(c.suggested)).collect();
                g.candidates = Some(fresh);
            }
        }
    } else if app.page == super::Page::Game && g.loaded && g.session.is_none() && g.starting.is_none() && now - g.refreshed_at > 3.0 {
        g.refresh = Some(Job::spawn(ctx, |_| gamesession::candidates()));
    }
    if let Some(j) = &mut app.game.starting {
        if let Some(s) = j.poll() {
            app.game.starting = None;
            app.game.freed = gamesession::available_now().saturating_sub(s.available_before);
            app.game.started_at = now;
            app.toast(tr("Session de jeu lancée", "Game session started"), p().good, now);
            app.game.session = Some(s);
            app.page_since = now;
        }
    }
}

/// Termine la session en cours (bouton, ou fermeture de l'app).
pub fn end(app: &mut App, now: f64) {
    if app.game.session.take().is_some() {
        let n = gamesession::end();
        app.toast(pl(n, "appli relancée", "applis relancées", "app resumed", "apps resumed"), p().good, now);
        app.game.loaded = false;
        app.page_since = now;
    }
}

fn clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    app.game.load();
    let ctx = ui.ctx().clone();
    let pal = p();
    let since = app.page_since;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            &format!("05 · {}", tr("Session de jeu", "Game session")),
            tr("Toute la machine pour votre jeu", "The whole machine for your game"),
            tr(
                "Le temps de jouer, les applis choisies sont mises en pause et leur mémoire libérée. À la fin, tout reprend exactement où c'était.",
                "While you play, the apps you pick are paused and their memory freed. When you're done, everything resumes exactly where it was.",
            ),
        );

        // ── Session en cours
        if let Some(s) = app.game.session.clone() {
            if app.game.started_at == 0.0 {
                app.game.started_at = now;
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            stagger(ui, since, 0, |ui| {
                overline(ui, tr("Session en cours", "Session running"));
                ui.label(RichText::new(clock(now - app.game.started_at)).font(FontId::new(64.0, display_light())).color(pal.text));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(body(pl(s.paused.iter().map(|p| &p.0).collect::<std::collections::BTreeSet<_>>().len(), "appli en pause", "applis en pause", "app paused", "apps paused")));
                    ui.label(RichText::new("·").color(pal.faint));
                    ui.label(body(trf("{0} de mémoire rendue au jeu", "{0} of memory handed to the game", &[&fmt_bytes(app.game.freed)])));
                    if s.previous_plan.is_some() {
                        ui.label(RichText::new("·").color(pal.faint));
                        ui.label(body(tr("mode performances actif", "performance mode on")));
                    }
                });
                ui.add_space(26.0);
                if primary_big(ui, tr("Terminer la session", "End the session"), true).clicked() {
                    end(app, now);
                }
                ui.add_space(10.0);
                ui.add(egui::Label::new(RichText::new(tr(
                    "Fermer OptiMole termine aussi la session. Après un plantage, les applis sont relancées au prochain démarrage d'OptiMole.",
                    "Closing OptiMole also ends the session. After a crash, apps are resumed the next time OptiMole starts.",
                ))
                .size(12.5)
                .color(pal.muted))
                .wrap());
            });
            return;
        }

        if app.game.starting.is_some() {
            ui.label(strong(tr("Préparation de la session…", "Preparing the session…")));
            ui.add_space(12.0);
            progress_bar(ui, None, "game-start");
            return;
        }

        let cands = app.game.candidates.clone().unwrap_or_default();
        let chosen: Vec<Candidate> = cands.iter().zip(&app.game.sel).filter(|(_, s)| **s).map(|(c, _)| c.clone()).collect();
        let chosen_mem: u64 = chosen.iter().map(|c| c.memory).sum();

        // ── Options + lancement
        stagger(ui, since, 0, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 240.0);
                        ui.label(RichText::new(pl(chosen.len(), "appli à mettre en pause", "applis à mettre en pause", "app to pause", "apps to pause")).font(FontId::new(20.0, display())).color(pal.text));
                        ui.label(muted(trf("Environ {0} de mémoire à libérer pour le jeu.", "About {0} of memory to free for the game.", &[&fmt_bytes(chosen_mem)])));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            toggle(ui, &mut app.game.purge, sys::is_admin());
                            ui.label(RichText::new(tr("Libérer la mémoire en veille", "Free standby memory")).size(13.5).color(if sys::is_admin() { pal.text } else { pal.muted }));
                            if !sys::is_admin() {
                                tag(ui, tr("Admin", "Admin"), pal.warn);
                            }
                        });
                        ui.horizontal(|ui| {
                            toggle(ui, &mut app.game.performance, !app.game.lasso);
                            ui.label(RichText::new(tr("Mode performances pendant la session", "Performance mode during the session")).size(13.5).color(if app.game.lasso { pal.muted } else { pal.text }));
                            if app.game.lasso {
                                tag(ui, tr("Géré par Process Lasso", "Managed by Process Lasso"), pal.muted);
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_big(ui, tr("Lancer la session", "Start the session"), true).clicked() {
                            let (purge, perf) = (app.game.purge, app.game.performance && !app.game.lasso);
                            app.game.starting = Some(Job::spawn(&ctx, move |_| gamesession::start(&chosen, purge, perf)));
                        }
                    });
                });
            });
        });
        ui.add_space(28.0);

        // ── Applis
        stagger(ui, since, 1, |ui| {
            ui.horizontal(|ui| {
                overline(ui, tr("Applis ouvertes", "Open apps"));
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if link(ui, tr("Actualiser", "Refresh")).clicked() {
                        app.game.loaded = false;
                    }
                });
            });
            ui.label(RichText::new(tr(
                "Système, sécurité, audio, pilotes, anti-triche, Discord et launchers de jeux ne sont jamais proposés.",
                "System, security, audio, drivers, anti-cheat, Discord and game launchers are never offered.",
            ))
            .size(12.5)
            .color(pal.muted));
            ui.add_space(6.0);
            rule(ui);
            if cands.is_empty() {
                ui.add_space(12.0);
                ui.label(muted(tr("Aucune appli de fond à mettre en pause.", "No background app to pause.")));
            }
            for (i, c) in cands.iter().enumerate() {
                ui.add_space(10.0);
                hover_row(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.add_space(2.0);
                            toggle(ui, &mut app.game.sel[i], true);
                        });
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 100.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&c.name).size(14.5).color(pal.text));
                                if c.pids.len() > 1 {
                                    ui.label(RichText::new(format!("×{}", c.pids.len())).font(FontId::new(12.0, num())).color(pal.muted));
                                }
                                if c.suggested {
                                    tag(ui, tr("Inutile en jeu", "Not needed while gaming"), pal.clay);
                                }
                            });
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(figure(fmt_bytes(c.memory), 15.0));
                        });
                    });
                });
                ui.add_space(10.0);
                rule(ui);
            }
            ui.add_space(14.0);
            ui.add(egui::Label::new(RichText::new(tr(
                "Une appli en pause garde tout son contenu (onglets, documents) ; elle ne répond simplement plus jusqu'à la fin de la session.",
                "A paused app keeps everything (tabs, documents); it just stops responding until the session ends.",
            ))
            .size(12.5)
            .color(pal.muted))
            .wrap());
        });
        ui.add_space(40.0);
    });
}
