//! Pages Optimisation et Démarrage.

use eframe::egui::{self, Color32, FontId, Frame, Layout, Margin, RichText};

use super::w::*;
use super::{App, Job};
use optimole::backup::{Hive, Store};
use optimole::optimize::{self, After, Tweak};
use optimole::{maintenance, startup, sys};

// ───────────────────────── Optimisation ─────────────────────────

type ApplyResult = Vec<(String, Result<(), String>, After)>;

#[derive(Default)]
pub struct TunePage {
    pub tweaks: Vec<Tweak>,
    pub states: Vec<Option<bool>>,
    pub sel: Vec<bool>,
    pub profile: usize,
    loading: Option<Job<Vec<Option<bool>>>>,
    applying: Option<Job<(Option<Result<String, String>>, ApplyResult)>>,
    results: Option<(Option<Result<String, String>>, ApplyResult)>,
    pub restore_point: bool,
    loaded: bool,
}

const GROUPS: [(&str, &[&str]); 4] = [
    ("Jeux et fluidité", &["game_mode", "game_dvr_off", "mm_gaming", "hags", "mouse_accel_off", "do_lan_only"]),
    ("Réactivité de Windows", &["menu_delay", "animations_off", "transparency_off", "startup_delay_off"]),
    ("Arrière-plan et vie privée", &["ads_off", "privacy_ads", "background_apps_off", "edge_background_off", "widgets_off", "power_throttling_off"]),
    ("Énergie et disque", &["power_high", "hibernate_off"]),
];

const PROFILES: [&str; 3] = [
    "Des réglages sûrs, utiles sur tous les PC. Le bon choix si vous hésitez.",
    "Le profil Recommandé, plus ce qui améliore FPS, latence et ping en jeu.",
    "Vous choisissez chaque réglage vous-même.",
];

fn allowed(t: &Tweak) -> bool {
    !t.admin || sys::is_admin()
}

impl TunePage {
    pub fn is_loading(&self) -> bool {
        !self.loaded || self.loading.is_some()
    }

    fn ensure_loaded(&mut self, ctx: &egui::Context) {
        if !self.loaded && self.loading.is_none() {
            self.tweaks = optimize::catalog();
            self.restore_point = sys::is_admin();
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
                todo && allowed(t) && wanted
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
        app.diag = None;
        app.toast(format!("{ok} réglage(s) appliqué(s)"), p().good, now);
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
        super::page_header(ui, "03 · Optimisation", "Régler Windows", "Des réglages éprouvés, sauvegardés avant chaque modification et annulables à tout moment.");

        if let Some(j) = &app.tune.applying {
            let pr = j.prog();
            ui.label(strong("Application des réglages"));
            ui.label(muted(pr.text));
            ui.add_space(12.0);
            tunnel(ui, pr.frac, "apply");
            return;
        }

        if let Some((rp, res)) = app.tune.results.clone() {
            let ok = res.iter().filter(|x| x.1.is_ok()).count();
            overline(ui, "Terminé");
            ui.label(RichText::new(format!("{ok} réglage(s) appliqué(s)")).font(FontId::new(40.0, display_light())).color(pal.text));
            ui.label(muted("Tout est annulable depuis « Restauration »."));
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
                    "Redémarrez le PC pour que tous les réglages prennent effet."
                } else {
                    "Déconnectez-vous puis reconnectez-vous pour finaliser."
                }));
            }
            ui.add_space(18.0);
            if secondary(ui, "Continuer", true).clicked() {
                app.tune.results = None;
            }
            return;
        }

        let mut prof = app.tune.profile;
        if tabs(ui, "profile", &["Recommandé", "Gaming", "Personnalisé"], &mut prof) {
            app.tune.profile = prof;
            app.tune.apply_profile();
        }
        ui.add_space(10.0);
        ui.label(muted(PROFILES[app.tune.profile]));
        ui.add_space(26.0);

        if app.tune.loading.is_some() {
            ui.label(muted("Lecture de la configuration actuelle…"));
            ui.add_space(8.0);
            tunnel(ui, None, "load");
            return;
        }

        if !sys::is_admin() {
            ui.horizontal(|ui| {
                mark(ui, pal.warn);
                ui.label(RichText::new("Les réglages marqués ADMIN demandent le mode administrateur (en bas à gauche).").size(13.0).color(pal.muted));
            });
            ui.add_space(18.0);
        }

        for (k, (gname, ids)) in GROUPS.iter().enumerate() {
            let idx: Vec<usize> = ids.iter().filter_map(|id| app.tune.tweaks.iter().position(|t| t.id == *id)).collect();
            if idx.is_empty() {
                continue;
            }
            stagger(ui, since, k, |ui| {
                overline(ui, gname);
                ui.add_space(6.0);
                rule(ui);
                for &i in &idx {
                    ui.add_space(12.0);
                    tweak_row(app, ui, i);
                    ui.add_space(12.0);
                    rule(ui);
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
    let ok = allowed(t);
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
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(name).size(14.5).color(if ok || applied { pal.text } else { pal.muted }));
                if applied {
                    tag(ui, "Déjà actif", pal.good);
                }
                if admin && !sys::is_admin() && !applied {
                    tag(ui, "Admin", pal.warn);
                }
                match after {
                    After::Reboot => tag(ui, "Redémarrage", pal.muted),
                    After::Logoff => tag(ui, "Reconnexion", pal.muted),
                    After::Now => {}
                }
            });
            ui.add(egui::Label::new(RichText::new(desc).size(12.5).color(pal.muted)).wrap());
            if let Some(wn) = warning {
                ui.add(egui::Label::new(RichText::new(wn).size(12.5).color(pal.warn)).wrap());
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
        .exact_size(270.0)
        .resizable(false)
        .frame(Frame::new().inner_margin(Margin { left: 32, right: 0, top: 96, bottom: 0 }))
        .show(ui, |ui| {
            overline(ui, "À appliquer");
            ui.label(RichText::new(format!("{n}")).font(FontId::new(52.0, display_light())).color(pal.text));
            ui.label(muted(format!("réglage(s) · {active} déjà actif(s)")));
            ui.add_space(22.0);
            if sys::is_admin() {
                ui.horizontal(|ui| {
                    toggle(ui, &mut app.tune.restore_point, true);
                    ui.add_space(4.0);
                    ui.label(RichText::new("Point de restauration avant").size(13.0).color(pal.muted));
                });
                ui.add_space(18.0);
            }
            if primary_big(ui, "Appliquer", n > 0).clicked() {
                let ids: Vec<&'static str> = app.tune.tweaks.iter().zip(&app.tune.sel).filter(|(_, s)| **s).map(|(t, _)| t.id).collect();
                let rp = app.tune.restore_point && sys::is_admin();
                app.tune.applying = Some(Job::spawn(&ctx, move |rep| apply_tweaks(&ids, rp, &rep)));
            }
            ui.add_space(14.0);
            ui.add(egui::Label::new(RichText::new("Chaque valeur d'origine est sauvegardée avant d'être modifiée.").size(12.0).color(pal.faint)).wrap());
        });
}

/// Applique des réglages (utilisé aussi par l'optimisation en 1 clic).
pub fn apply_tweaks(ids: &[&'static str], restore_point: bool, rep: &super::Reporter) -> (Option<Result<String, String>>, ApplyResult) {
    let rp = if restore_point {
        rep.set(0, None, "Création d'un point de restauration système…");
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
    rep.set(0, Some(1.0), "Terminé");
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
            "04 · Démarrage",
            "Alléger le démarrage",
            "Chaque programme en moins, c'est un Windows qui démarre plus vite et plus de mémoire libre. Rien n'est désinstallé.",
        );
        let entries = app.startup.entries.as_mut().unwrap();
        let active = entries.iter().filter(|e| e.enabled).count();
        let can_edit = |e: &startup::StartupEntry| !e.essential && (e.hive == Hive::Hkcu || sys::is_admin());
        let suggested: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].enabled && entries[i].suggested_off && can_edit(&entries[i])).collect();

        stagger(ui, since, 0, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("{active}")).font(FontId::new(52.0, display_light())).color(pal.text));
                    ui.label(muted(format!("programme(s) lancé(s) au démarrage, sur {} trouvés", entries.len())));
                });
                if !suggested.is_empty() {
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary(ui, &format!("Désactiver les {} suggestions", suggested.len()), true).clicked() {
                            let mut store = Store::load();
                            let mut n = 0;
                            for &i in &suggested {
                                if startup::set_enabled(&entries[i], false, &mut store).is_ok() {
                                    entries[i].enabled = false;
                                    n += 1;
                                }
                            }
                            toast = Some((format!("{n} programme(s) ne se lanceront plus au démarrage"), pal.good));
                        }
                    });
                }
            });
        });
        ui.add_space(26.0);

        stagger(ui, since, 1, |ui| {
            overline(ui, "Programmes");
            ui.add_space(6.0);
            rule(ui);
            for i in 0..entries.len() {
                let editable = can_edit(&entries[i]);
                let e = &mut entries[i];
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        let mut on = e.enabled;
                        if toggle(ui, &mut on, editable).changed() {
                            let mut store = Store::load();
                            match startup::set_enabled(e, on, &mut store) {
                                Ok(()) => {
                                    e.enabled = on;
                                    toast = Some((
                                        if on { format!("{} se lancera au démarrage", e.name) } else { format!("{} ne se lancera plus au démarrage", e.name) },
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
                                tag(ui, "Système · conservé", pal.muted);
                            } else if e.enabled && e.suggested_off {
                                tag(ui, "Inutile au démarrage", pal.clay);
                            }
                            if !e.essential && e.hive == Hive::Hklm && !sys::is_admin() {
                                tag(ui, "Admin", pal.warn);
                            }
                        });
                        let cmd: String = if e.command.chars().count() > 110 { format!("{}…", e.command.chars().take(110).collect::<String>()) } else { e.command.clone() };
                        ui.label(RichText::new(cmd).size(12.0).color(pal.faint));
                    });
                });
                ui.add_space(12.0);
                rule(ui);
            }
        });
        ui.add_space(40.0);
    });
    if let Some((t, c)) = toast {
        app.toast(t, c, now);
    }
}
