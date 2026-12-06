//! Page Nettoyage : liste à gauche, récapitulatif et action à droite.

use eframe::egui::{self, Color32, FontId, Frame, Layout, Margin, RichText};
use std::sync::Arc;

use super::w::*;
use super::{App, Job};
use optimole::clean::{self, Category, Kind, Outcome, ScanSet};
use optimole::ui::fmt_bytes;

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    Scanning(Job<ScanSet>),
    Ready,
    Cleaning(Job<Outcome>),
    Done(Outcome),
}

#[derive(Default)]
pub struct CleanPage {
    pub phase: Phase,
    pub set: Option<Arc<ScanSet>>,
    pub sel: Vec<bool>,
    confirm_bin: bool,
}

pub fn start_scan(app: &mut App, ctx: &egui::Context) {
    app.clean.confirm_bin = false;
    app.clean.phase = Phase::Scanning(Job::spawn(ctx, |_| clean::scan_all()));
}

pub fn poll(app: &mut App, _ctx: &egui::Context, now: f64) {
    let mut next = None;
    match &mut app.clean.phase {
        Phase::Scanning(j) => {
            if let Some(set) = j.poll() {
                app.clean.sel = (0..set.targets.len())
                    .map(|i| set.targets[i].default_on && set.scans[i].bytes > 0 && set.scans[i].blocked.is_none())
                    .collect();
                app.clean.set = Some(Arc::new(set));
                next = Some(Phase::Ready);
            }
        }
        Phase::Cleaning(j) => {
            if let Some(o) = j.poll() {
                next = Some(Phase::Done(o));
            }
        }
        _ => {}
    }
    if let Some(n) = next {
        if let Phase::Done(o) = &n {
            app.toast(format!("{} libérés", fmt_bytes(o.freed)), p().good, now);
            app.diag = None;
        }
        app.clean.phase = n;
    }
}

/// Ligne de liste : interrupteur, libellé + note, valeur à droite.
pub fn option_row(ui: &mut egui::Ui, on: &mut bool, enabled: bool, title: &str, note: Option<(&str, Color32)>, right: &str) -> bool {
    let mut changed = false;
    let pal = p();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.add_space(2.0);
            changed = toggle(ui, on, enabled).changed();
        });
        ui.add_space(10.0);
        let right_w = 96.0;
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - right_w).max(120.0));
            ui.add(egui::Label::new(RichText::new(title).size(14.5).color(if enabled { pal.text } else { pal.muted })).wrap());
            if let Some((n, c)) = note {
                let mut chars = n.chars();
                let cap: String = chars.next().map(|f| f.to_uppercase().chain(chars).collect()).unwrap_or_default();
                ui.add(egui::Label::new(RichText::new(cap).size(12.5).color(c)).wrap());
            }
        });
        ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
            ui.label(figure(right, 15.0));
        });
    });
    changed
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let ctx = ui.ctx().clone();
    if matches!(app.clean.phase, Phase::Idle) {
        start_scan(app, &ctx);
    }
    let since = app.page_since;
    let pal = p();

    if matches!(app.clean.phase, Phase::Ready) {
        summary_side(app, ui, now);
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            "02 · Nettoyage",
            "Ranger sous la surface",
            "Caches, fichiers temporaires et journaux. Vos documents, photos, mots de passe et sessions ne sont jamais touchés.",
        );
        match &app.clean.phase {
            Phase::Idle | Phase::Scanning(_) => {
                ui.label(strong("La taupe fouille les caches…"));
                ui.label(muted("Navigateurs, applications, launchers de jeux, fichiers temporaires de Windows."));
                ui.add_space(14.0);
                tunnel(ui, None, "scan");
            }
            Phase::Cleaning(j) => {
                let pr = j.prog();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(strong("Nettoyage en cours"));
                        ui.label(muted(if pr.text.is_empty() { "Préparation".to_string() } else { pr.text.clone() }));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(figure(format!("{:.0} %", pr.frac.unwrap_or(0.0) * 100.0), 30.0));
                    });
                });
                ui.add_space(12.0);
                tunnel(ui, pr.frac, "clean");
                ui.add_space(10.0);
                ui.label(muted("Les fichiers en cours d'utilisation sont simplement laissés en place."));
            }
            Phase::Done(o) => {
                let (freed, deleted, skipped) = (o.freed, o.deleted, o.skipped);
                mole_scene(ui, 420.0, "clean_done");
                ui.add_space(6.0);
                overline(ui, "Terminé");
                let v = ui.ctx().animate_value_with_time(egui::Id::new("freed_anim"), freed as f32, 1.4);
                ui.label(RichText::new(format!("{} libérés", fmt_bytes(v as u64))).font(FontId::new(44.0, display_light())).color(pal.text));
                ui.label(muted(format!("{deleted} fichiers supprimés.")));
                if skipped > 0 {
                    ui.label(muted(format!("{skipped} fichiers en cours d'utilisation ont été laissés en place, c'est normal.")));
                }
                ui.add_space(18.0);
                if secondary(ui, "Analyser à nouveau", true).clicked() {
                    start_scan(app, &ctx);
                }
            }
            Phase::Ready => ready_list(app, ui, since),
        }
        ui.add_space(40.0);
    });
}

fn ready_list(app: &mut App, ui: &mut egui::Ui, since: f64) {
    let Some(set) = app.clean.set.clone() else { return };
    let pal = p();
    let selectable = set.selectable();
    let blocked = set.blocked();
    if selectable.is_empty() && blocked.is_empty() {
        mole_scene(ui, 420.0, "clean_empty");
        ui.label(strong("Rien à nettoyer : le terrier est déjà propre."));
        return;
    }

    let cats = [
        (Category::Systeme, None),
        (Category::Navigateurs, None),
        (Category::Applications, None),
        (Category::Jeux, None),
        (Category::Gpu, Some("Optionnel · les jeux recompileront leurs shaders")),
        (Category::Dev, Some("Optionnel · re-téléchargé à la prochaine compilation")),
        (Category::Corbeille, Some("Optionnel · suppression définitive")),
    ];
    let mut k = 0;
    for (cat, hint) in cats {
        let items: Vec<usize> = selectable.iter().copied().filter(|&i| set.targets[i].category == cat).collect();
        if items.is_empty() {
            continue;
        }
        let total: u64 = items.iter().map(|&i| set.scans[i].bytes).sum();
        stagger(ui, since, k, |ui| {
            ui.horizontal(|ui| {
                overline(ui, cat.label());
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(fmt_bytes(total)).font(FontId::new(12.5, num())).color(pal.muted));
                });
            });
            if let Some(h) = hint {
                ui.label(RichText::new(h).size(12.0).color(pal.faint));
            }
            ui.add_space(6.0);
            rule(ui);
            for &i in &items {
                ui.add_space(10.0);
                let t = &set.targets[i];
                let danger = matches!(t.kind, Kind::RecycleBin);
                let note = t.note.map(|n| (n, if danger { pal.bad } else { pal.muted }));
                option_row(ui, &mut app.clean.sel[i], true, &t.name, note, &fmt_bytes(set.scans[i].bytes));
                ui.add_space(10.0);
                rule(ui);
            }
            ui.add_space(26.0);
        });
        k += 1;
    }

    if !blocked.is_empty() {
        stagger(ui, since, k, |ui| {
            ui.horizontal(|ui| {
                icon(ui, I_LOCK, 12.0, pal.warn);
                overline(ui, "Laissés de côté pour votre sécurité");
            });
            ui.label(RichText::new("Ces applications sont ouvertes. Fermez-les puis cliquez sur « Réanalyser ».").size(12.5).color(pal.muted));
            ui.add_space(6.0);
            rule(ui);
            for &i in &blocked {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 100.0);
                        ui.label(body(&set.targets[i].name));
                        ui.label(RichText::new(set.scans[i].blocked.clone().unwrap_or_default()).size(12.5).color(pal.warn));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                        ui.label(RichText::new(fmt_bytes(set.scans[i].bytes)).font(FontId::new(15.0, num())).color(pal.faint));
                    });
                });
                ui.add_space(8.0);
                rule(ui);
            }
        });
    }
}

fn summary_side(app: &mut App, ui: &mut egui::Ui, _now: f64) {
    let Some(set) = app.clean.set.clone() else { return };
    let pal = p();
    let chosen: Vec<usize> = (0..set.targets.len()).filter(|&i| app.clean.sel.get(i).copied().unwrap_or(false)).collect();
    let total: u64 = chosen.iter().map(|&i| set.scans[i].bytes).sum();
    let bin = chosen.iter().any(|&i| matches!(set.targets[i].kind, Kind::RecycleBin));
    let ctx = ui.ctx().clone();

    egui::Panel::right("clean_side")
        .exact_size(270.0)
        .resizable(false)
        .frame(Frame::new().inner_margin(Margin { left: 32, right: 0, top: 96, bottom: 0 }))
        .show(ui, |ui| {
            overline(ui, "À libérer");
            let v = ui.ctx().animate_value_with_time(egui::Id::new("sel_total"), total as f32, 0.4);
            ui.label(RichText::new(fmt_bytes(v as u64)).font(FontId::new(52.0, display_light())).color(pal.text));
            ui.label(muted(format!("{} élément(s) sélectionné(s)", chosen.len())));
            ui.add_space(20.0);

            // Répartition par catégorie
            let cats = [Category::Systeme, Category::Navigateurs, Category::Applications, Category::Jeux, Category::Gpu, Category::Dev, Category::Corbeille];
            for cat in cats {
                let b: u64 = chosen.iter().filter(|&&i| set.targets[i].category == cat).map(|&i| set.scans[i].bytes).sum();
                if b == 0 {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(cat.label()).size(13.0).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(fmt_bytes(b)).font(FontId::new(13.0, num())).color(pal.text));
                    });
                });
            }
            ui.add_space(22.0);

            if app.clean.confirm_bin {
                ui.label(RichText::new("La corbeille sera vidée définitivement.").font(FontId::new(14.0, semibold())).color(pal.bad));
                ui.label(muted("Ce que vous y avez mis ne pourra plus être récupéré."));
                ui.add_space(12.0);
                if primary(ui, "Oui, nettoyer", true).clicked() {
                    launch(app, &ctx, set.clone(), chosen.clone());
                }
                ui.add_space(6.0);
                if link(ui, "Annuler").clicked() {
                    app.clean.confirm_bin = false;
                }
                return;
            }
            ui.scope(|ui| {
                ui.set_width(ui.available_width());
                if primary_big(ui, "Nettoyer", total > 0).clicked() {
                    if bin {
                        app.clean.confirm_bin = true;
                    } else {
                        launch(app, &ctx, set.clone(), chosen.clone());
                    }
                }
            });
            ui.add_space(12.0);
            if link(ui, "Réanalyser").clicked() {
                start_scan(app, &ctx);
            }
        });
}

fn launch(app: &mut App, ctx: &egui::Context, set: Arc<ScanSet>, chosen: Vec<usize>) {
    app.clean.confirm_bin = false;
    app.clean.phase = Phase::Cleaning(Job::spawn(ctx, move |rep| {
        clean::clean_items(&set, &chosen, &mut |done, total, name| {
            rep.set(0, Some(done as f32 / total.max(1) as f32), name);
        })
    }));
}
