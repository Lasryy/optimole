//! Pages Optimisation et Démarrage.

use eframe::egui::{self, Color32, FontId, Frame, Layout, Margin, RichText};

use super::w::*;
use super::{pl, App, Job};
use optimole::backup::{Hive, Store};
use optimole::i18n::{tr, trf};
use optimole::optimize::{self, After, Tweak};
use optimole::{maintenance, startup, sys};

// ───────────────────────── Optimisation ─────────────────────────

type ApplyResult = Vec<(String, Result<(), String>, After)>;
/// (point de restauration, résultat de chaque réglage)
type Applied = (Option<Result<String, String>>, ApplyResult);

#[derive(Default)]
pub struct TunePage {
    pub tweaks: Vec<Tweak>,
    pub states: Vec<Option<bool>>,
    pub sel: Vec<bool>,
    pub profile: usize,
    loading: Option<Job<Vec<Option<bool>>>>,
    applying: Option<Job<Applied>>,
    results: Option<Applied>,
    pub restore_point: bool,
    loaded: bool,
    lasso: bool,
}

fn groups() -> [(&'static str, &'static [&'static str]); 4] {
    [
        (tr("Jeux et fluidité", "Gaming and smoothness"), &["game_mode", "game_dvr_off", "mm_gaming", "hags", "mouse_accel_off", "do_lan_only"]),
        (tr("Réactivité de Windows", "Windows responsiveness"), &["menu_delay", "animations_off", "transparency_off", "startup_delay_off"]),
        (tr("Arrière-plan et vie privée", "Background and privacy"), &["ads_off", "privacy_ads", "background_apps_off", "edge_background_off", "widgets_off", "power_throttling_off"]),
        (tr("Énergie et disque", "Power and disk"), &["power_high", "hibernate_off"]),
    ]
}

fn profile_note(i: usize) -> &'static str {
    match i {
        0 => tr("Des réglages sûrs, utiles sur tous les PC. Le bon choix si vous hésitez.", "Safe settings that help on every PC. The right pick if you're unsure."),
        1 => tr("Le profil Recommandé, plus ce qui améliore FPS, latence et ping en jeu.", "The Recommended profile, plus what improves FPS, latency and ping in games."),
        _ => tr("Vous choisissez chaque réglage vous-même.", "You choose each setting yourself."),
    }
}

fn allowed(t: &Tweak) -> bool {
    !t.admin || sys::is_admin()
}

impl TunePage {
    /// En revenant sur la page : l'état réel de Windows est relu (rien ne change s'il y a une action en cours).
    pub fn reload(&mut self) {
        if self.loading.is_none() && self.applying.is_none() {
            self.loaded = false;
            self.results = None;
        }
    }

    pub fn is_loading(&self) -> bool {
        !self.loaded || self.loading.is_some()
    }

    fn ensure_loaded(&mut self, ctx: &egui::Context) {
        if !self.loaded && self.loading.is_none() {
            self.tweaks = optimize::catalog();
            self.restore_point = sys::is_admin();
            self.lasso = optimize::process_lasso_running();
            self.loading = Some(Job::spawn(ctx, |_| optimize::catalog().iter().map(optimize::is_applied).collect()));
        }
    }

    pub fn apply_profile(&mut self) {
        self.sel = self
            .tweaks
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let todo = self.states.get(i).copied().flatten() != Some(true);
                let wanted = match self.profile {
                    1 => t.recommended || t.gaming,
                    _ => t.recommended,
                };
                todo && allowed(t) && wanted && !(self.lasso && t.id == "power_high")
            })
            .collect();
    }
}

pub fn poll(app: &mut App, _ctx: &egui::Context, now: f64) {
    let t = &mut app.tune;
    if let Some(j) = &mut t.loading {
        if let Some(states) = j.poll() {
            t.states = states;
            t.loading = None;
            t.loaded = true;
            t.apply_profile();
        }
    }
    let mut done = None;
    if let Some(j) = &mut app.tune.applying {
        if let Some(r) = j.poll() {
            done = Some(r);
        }
    }
    if let Some(r) = done {
        let ok = r.1.iter().filter(|x| x.1.is_ok()).count();
        app.tune.applying = None;
        app.tune.results = Some(r);
        app.tune.loaded = false;
        app.refresh_diag();
        app.toast(pl(ok, "réglage appliqué", "réglages appliqués", "setting applied", "settings applied"), p().good, now);
    }
}

pub fn show_optimize(app: &mut App, ui: &mut egui::Ui, _now: f64) {
    let ctx = ui.ctx().clone();
    app.tune.ensure_loaded(&ctx);
    let since = app.page_since;
    let pal = p();
    let busy = app.tune.loading.is_some() || app.tune.applying.is_some();

    if !busy && app.tune.results.is_none() {
        optimize_side(app, ui);
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            &format!("04 · {}", tr("Optimisation", "Tuning")),
            tr("Régler Windows", "Tune Windows"),
            tr(
                "Des réglages éprouvés, sauvegardés avant chaque modification et annulables à tout moment.",
                "Proven settings, backed up before each change and reversible at any time.",
            ),
        );

        if let Some(j) = &app.tune.applying {
            let pr = j.prog();
            ui.label(strong(tr("Application des réglages", "Applying settings")));
            ui.label(muted(pr.text));
            ui.add_space(12.0);
            tunnel(ui, pr.frac, "apply");
            return;
        }

        if let Some((rp, res)) = app.tune.results.clone() {
            let ok = res.iter().filter(|x| x.1.is_ok()).count();
            overline(ui, tr("Terminé", "Done"));
            ui.label(RichText::new(pl(ok, "réglage appliqué", "réglages appliqués", "setting applied", "settings applied")).font(FontId::new(40.0, display_light())).color(pal.text));
            ui.label(muted(tr("Tout est annulable depuis « Restauration ».", "Everything can be undone from “Restore”.")));
            ui.add_space(18.0);
            if let Some(r) = &rp {
                match r {
                    Ok(m) => result_line(ui, true, m),
                    Err(e) => result_line(ui, false, e),
                }
            }
            for (name, r, _) in &res {
                match r {
                    Ok(()) => result_line(ui, true, name),
                    Err(e) => result_line(ui, false, &format!("{name} — {e}")),
                }
            }
            let reboot = res.iter().any(|x| x.1.is_ok() && x.2 == After::Reboot);
            let logoff = res.iter().any(|x| x.1.is_ok() && x.2 == After::Logoff);
            if reboot || logoff {
                ui.add_space(14.0);
                ui.label(strong(if reboot {
                    tr("Redémarrez le PC pour que tous les réglages prennent effet.", "Restart the PC for every setting to take effect.")
                } else {
                    tr("Déconnectez-vous puis reconnectez-vous pour finaliser.", "Sign out and back in to finish.")
                }));
            }
            ui.add_space(18.0);
            if secondary(ui, tr("Continuer", "Continue"), true).clicked() {
                app.tune.results = None;
            }
            return;
        }

        let mut prof = app.tune.profile;
        if tabs(ui, "profile", &[tr("Recommandé", "Recommended"), "Gaming", tr("Personnalisé", "Custom")], &mut prof) {
            app.tune.profile = prof;
            app.tune.apply_profile();
        }
        ui.add_space(10.0);
        ui.label(muted(profile_note(app.tune.profile)));
        ui.add_space(26.0);

        if app.tune.loading.is_some() {
            ui.label(muted(tr("Lecture de la configuration actuelle…", "Reading the current configuration…")));
            ui.add_space(8.0);
            tunnel(ui, None, "load");
            ui.add_space(22.0);
            skeleton(ui, 5);
            return;
        }

        if !sys::is_admin() {
            ui.horizontal(|ui| {
                tag(ui, tr("Admin", "Admin"), pal.warn);
                ui.label(RichText::new(tr(
                    "Ces réglages demandent le mode administrateur (en bas à gauche).",
                    "These settings need administrator mode (bottom left).",
                ))
                .size(13.0)
                .color(pal.muted));
            });
            ui.add_space(18.0);
        }

        for (k, (gname, ids)) in groups().iter().enumerate() {
            let idx: Vec<usize> = ids.iter().filter_map(|id| app.tune.tweaks.iter().position(|t| t.id == *id)).collect();
            if idx.is_empty() {
                continue;
            }
            stagger(ui, since, k, |ui| {
                overline(ui, gname);
                ui.add_space(6.0);
                ui.add_space(2.0);
                for &i in &idx {
                    row_card(ui, |ui| tweak_row(app, ui, i));
                }
                ui.add_space(28.0);
            });
        }
        ui.add_space(20.0);
    });
}

fn result_line(ui: &mut egui::Ui, ok: bool, text: &str) {
    let pal = p();
    ui.horizontal(|ui| {
        mark(ui, if ok { pal.good } else { pal.warn });
        ui.add(egui::Label::new(RichText::new(text).size(14.0).color(if ok { pal.text } else { pal.muted })).wrap());
    });
}

fn tweak_row(app: &mut App, ui: &mut egui::Ui, i: usize) {
    let pal = p();
    let t = &app.tune.tweaks[i];
    let (name, desc, warning, admin, after) = (t.name, t.desc, t.warning, t.admin, t.after);
    let lasso = app.tune.lasso && t.id == "power_high";
    let ok = allowed(t) && !lasso;
    let applied = app.tune.states.get(i).copied().flatten() == Some(true);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.add_space(2.0);
            if applied {
                let mut on = true;
                toggle(ui, &mut on, false);
            } else {
                let mut v = app.tune.sel[i];
                if toggle(ui, &mut v, ok).changed() {
                    app.tune.sel[i] = v;
                    app.tune.profile = 2;
                }
            }
        });
        ui.add_space(10.0);
        ui.vertical(|ui| {
            ui.add(egui::Label::new(RichText::new(name).size(14.5).color(if ok || applied { pal.text } else { pal.muted })).wrap());
            ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(pal.muted)).wrap());
            if lasso && !applied {
                ui.add(egui::Label::new(RichText::new(tr(
                    "Process Lasso choisit déjà le mode d'alimentation ; OptiMole ne le modifie pas pour éviter un conflit.",
                    "Process Lasso already picks the power plan; OptiMole leaves it alone to avoid a conflict.",
                )).size(12.5).color(pal.muted)).wrap());
            } else if let Some(wn) = warning {
                ui.add(egui::Label::new(RichText::new(wn).size(12.5).color(pal.warn)).wrap());
            }
            // étiquettes regroupées sur leur propre ligne, sous le texte
            let has_tags = applied || lasso || (admin && !sys::is_admin()) || after != After::Now;
            if has_tags {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if applied {
                        tag(ui, tr("Déjà actif", "Already on"), pal.good);
                    } else if lasso {
                        tag(ui, tr("Géré par Process Lasso", "Managed by Process Lasso"), pal.muted);
                    } else if admin && !sys::is_admin() {
                        tag(ui, tr("Admin", "Admin"), pal.warn);
                    }
                    match after {
                        After::Reboot => tag(ui, tr("Redémarrage", "Restart"), pal.muted),
                        After::Logoff => tag(ui, tr("Reconnexion", "Sign-in"), pal.muted),
                        After::Now => {}
                    }
                });
            }
        });
    });
}

fn optimize_side(app: &mut App, ui: &mut egui::Ui) {
    let pal = p();
    let n = app.tune.sel.iter().filter(|s| **s).count();
    let active = app.tune.states.iter().filter(|s| **s == Some(true)).count();
    let ctx = ui.ctx().clone();
    egui::Panel::right("opt_side")
        .exact_size(272.0)
        .resizable(false)
        .frame(Frame::new().inner_margin(Margin { left: 36, right: 0, top: 6, bottom: 0 }))
        .show(ui, |ui| {
            overline(ui, tr("À appliquer", "Ready to apply"));
            ui.add_space(4.0);
            if n == 0 {
                // rien de coché : on dit plutôt où on en est
                ui.horizontal(|ui| {
                    icon(ui, I_OK, 20.0, pal.good);
                    ui.label(RichText::new(tr("Rien à appliquer", "Nothing to apply")).font(FontId::new(22.0, display())).color(pal.text));
                });
                ui.add(egui::Label::new(muted(trf(
                    "{0} déjà actifs. Cochez un réglage pour l'ajouter.",
                    "{0} already on. Tick a setting to add it.",
                    &[&active],
                ))).wrap());
            } else {
                ui.label(RichText::new(pl(n, "réglage", "réglages", "setting", "settings")).font(FontId::new(28.0, display())).color(pal.text));
                ui.label(muted(pl(active, "déjà actif", "déjà actifs", "already on", "already on")));
            }
            ui.add_space(22.0);
            if sys::is_admin() {
                ui.horizontal(|ui| {
                    toggle(ui, &mut app.tune.restore_point, true);
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr("Point de restauration avant", "Restore point first")).size(13.0).color(pal.muted));
                });
                ui.add_space(18.0);
            }
            if primary_big(ui, tr("Appliquer", "Apply"), n > 0).clicked() {
                let ids: Vec<&'static str> = app.tune.tweaks.iter().zip(&app.tune.sel).filter(|(_, s)| **s).map(|(t, _)| t.id).collect();
                let rp = app.tune.restore_point && sys::is_admin();
                app.tune.applying = Some(Job::spawn(&ctx, move |rep| apply_tweaks(&ids, rp, &rep)));
            }
            ui.add_space(14.0);
            ui.add(egui::Label::new(RichText::new(tr(
                "Chaque valeur d'origine est sauvegardée avant d'être modifiée.",
                "Every original value is backed up before it's changed.",
            ))
            .size(12.5)
            .color(pal.muted))
            .wrap());
        });
}

/// Applique des réglages (utilisé aussi par l'optimisation en 1 clic).
pub fn apply_tweaks(ids: &[&'static str], restore_point: bool, rep: &super::Reporter) -> (Option<Result<String, String>>, ApplyResult) {
    let rp = if restore_point {
        rep.set(0, None, tr("Création d'un point de restauration système…", "Creating a system restore point…"));
        Some(maintenance::restore_point())
    } else {
        None
    };
    let all = optimize::catalog();
    let mut store = Store::load();
    let mut out = Vec::new();
    for (k, id) in ids.iter().enumerate() {
        if let Some(t) = all.iter().find(|t| t.id == *id) {
            rep.set(0, Some(k as f32 / ids.len().max(1) as f32), t.name);
            out.push((t.name.to_string(), optimize::apply(t, &mut store), t.after));
        }
    }
    rep.set(0, Some(1.0), tr("Terminé", "Done"));
    (rp, out)
}

// ───────────────────────── Démarrage ─────────────────────────

#[derive(Default)]
pub struct StartupPage {
    entries: Option<Vec<startup::StartupEntry>>,
}

pub fn show_startup(app: &mut App, ui: &mut egui::Ui, now: f64) {
    if app.startup.entries.is_none() {
        app.startup.entries = Some(startup::list());
    }
    let since = app.page_since;
    let pal = p();
    let mut toast: Option<(String, Color32)> = None;

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            &format!("06 · {}", tr("Démarrage", "Startup")),
            tr("Alléger le démarrage", "Lighten startup"),
            tr(
                "Chaque programme en moins, c'est un Windows qui démarre plus vite et plus de mémoire libre. Rien n'est désinstallé.",
                "Every program you drop means a faster Windows startup and more free memory. Nothing is uninstalled.",
            ),
        );
        let entries = app.startup.entries.as_mut().unwrap();
        let active = entries.iter().filter(|e| e.enabled).count();
        let can_edit = |e: &startup::StartupEntry| !e.essential && (e.hive == Hive::Hkcu || sys::is_admin());
        let suggested: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].enabled && entries[i].suggested_off && can_edit(&entries[i])).collect();

        stagger(ui, since, 0, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(trf("{0} sur {1} se lancent au démarrage", "{0} of {1} launch at startup", &[&active, &entries.len()])).font(FontId::new(22.0, display())).color(pal.text));
                    ui.label(muted(tr(
                        "Réactivables à tout moment, ici ou dans le Gestionnaire des tâches.",
                        "You can turn them back on anytime, here or in Task Manager.",
                    )));
                });
                if !suggested.is_empty() {
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = trf("Désactiver les {0} inutiles", "Turn off the {0} unneeded", &[&suggested.len()]);
                        if primary(ui, &label, true).clicked() {
                            let mut store = Store::load();
                            let mut n = 0;
                            for &i in &suggested {
                                if startup::set_enabled(&entries[i], false, &mut store).is_ok() {
                                    entries[i].enabled = false;
                                    n += 1;
                                }
                            }
                            toast = Some((pl(n, "programme désactivé au démarrage", "programmes désactivés au démarrage", "program turned off at startup", "programs turned off at startup"), pal.good));
                        }
                    });
                }
            });
        });
        ui.add_space(26.0);

        stagger(ui, since, 1, |ui| {
            overline(ui, tr("Programmes", "Programs"));
            ui.add_space(6.0);
            ui.add_space(2.0);
            for e in entries.iter_mut() {
                let editable = can_edit(e);
                row_card(ui, |ui| ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        let mut on = e.enabled;
                        if toggle(ui, &mut on, editable).changed() {
                            let mut store = Store::load();
                            match startup::set_enabled(e, on, &mut store) {
                                Ok(()) => {
                                    e.enabled = on;
                                    toast = Some((
                                        if on {
                                            trf("{0} se lancera au démarrage", "{0} will launch at startup", &[&e.name])
                                        } else {
                                            trf("{0} ne se lancera plus au démarrage", "{0} won't launch at startup anymore", &[&e.name])
                                        },
                                        pal.good,
                                    ));
                                }
                                Err(x) => toast = Some((x, pal.warn)),
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(&e.name).size(14.5).color(pal.text));
                            if e.essential {
                                tag(ui, tr("Système · conservé", "System · kept"), pal.muted);
                            } else if e.enabled && e.suggested_off {
                                tag(ui, tr("Inutile au démarrage", "Not needed at startup"), pal.brand);
                            }
                            if !e.essential && e.hive == Hive::Hklm && !sys::is_admin() {
                                tag(ui, tr("Admin", "Admin"), pal.warn);
                            }
                        });
                        ui.label(RichText::new(startup::exe_name(&e.command)).size(12.5).color(pal.muted)).on_hover_text(&e.command);
                    });
                }));
            }
        });
        ui.add_space(40.0);
    });
    if let Some((t, c)) = toast {
        app.refresh_diag();
        app.toast(t, c, now);
    }
}
