//! Page Nettoyage : liste à gauche, récapitulatif et action à droite.

use eframe::egui::{self, Color32, FontId, Frame, Layout, Margin, RichText};
use std::sync::Arc;

use super::w::*;
use super::{pl, App, Job};
use optimole::clean::{self, Category, Kind, Outcome, ScanSet};
use optimole::i18n::{tr, trf};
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
    /// Instant de la dernière analyse : une analyse trop ancienne est refaite en revenant sur la page.
    scanned_at: f64,
}

impl CleanPage {
    /// En revenant sur la page : une analyse de plus de 2 minutes (ou un nettoyage terminé) est refaite.
    pub fn stale(&self, now: f64) -> bool {
        match self.phase {
            Phase::Ready => now - self.scanned_at > 120.0,
            Phase::Done(_) => true,
            _ => false,
        }
    }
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
                app.clean.scanned_at = now;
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
            app.toast(trf("{0} libérés", "{0} freed", &[&fmt_bytes(o.freed)]), p().good, now);
            app.refresh_diag();
        }
        app.clean.phase = n;
        app.page_since = now;
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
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
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 96.0).max(120.0));
            ui.add(egui::Label::new(RichText::new(title).size(14.5).color(if enabled { pal.text } else { pal.muted })).wrap());
            if let Some((n, c)) = note {
                ui.add(egui::Label::new(RichText::new(capitalize(n)).size(12.5).color(c)).wrap());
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
            &format!("02 · {}", tr("Nettoyage", "Cleaning")),
            tr("Ranger sous la surface", "Tidy up under the surface"),
            tr(
                "Caches, fichiers temporaires et journaux. Vos documents, photos, mots de passe et sessions ne sont jamais touchés.",
                "Caches, temporary files and logs. Your documents, photos, passwords and sessions are never touched.",
            ),
        );
        match &app.clean.phase {
            Phase::Idle | Phase::Scanning(_) => {
                ui.label(strong(tr("La taupe fouille les caches…", "The mole is digging through caches…")));
                ui.label(muted(tr(
                    "Navigateurs, applications, launchers de jeux, fichiers temporaires de Windows.",
                    "Browsers, apps, game launchers, Windows temporary files.",
                )));
                ui.add_space(14.0);
                tunnel(ui, None, "scan");
                ui.add_space(22.0);
                skeleton(ui, 6);
            }
            Phase::Cleaning(j) => {
                let pr = j.prog();
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(strong(tr("Nettoyage en cours", "Cleaning up")));
                        ui.label(muted(if pr.text.is_empty() { tr("Préparation", "Preparing").to_string() } else { pr.text.clone() }));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(figure(format!("{:.0} %", pr.frac.unwrap_or(0.0) * 100.0), 30.0));
                    });
                });
                ui.add_space(12.0);
                tunnel(ui, pr.frac, "clean");
                ui.add_space(10.0);
                ui.label(muted(tr(
                    "Les fichiers en cours d'utilisation sont simplement laissés en place.",
                    "Files in use are simply left where they are.",
                )));
            }
            Phase::Done(o) => {
                let (freed, deleted, skipped) = (o.freed, o.deleted, o.skipped);
                celebrate(ui, 480.0, &format!("clean_done_{freed}_{deleted}"));
                ui.add_space(6.0);
                overline(ui, tr("Terminé", "Done"));
                // le compteur monte de 0 et ses chiffres roulent
                let v = super::motion::spring_from(ui.ctx(), egui::Id::new(("freed_anim", freed)), 0.0, freed as f32, 22.0, 1.0);
                super::motion::rolling_text(ui, &trf("{0} libérés", "{0} freed", &[&fmt_bytes(v as u64)]), FontId::new(44.0, display_light()), pal.text, egui::Id::new("freed_roll"));
                ui.label(muted(pl(deleted as usize, "fichier supprimé.", "fichiers supprimés.", "file deleted.", "files deleted.")));
                if skipped > 0 {
                    ui.label(muted(trf(
                        "{0} fichiers en cours d'utilisation ont été laissés en place, c'est normal.",
                        "{0} files in use were left in place, which is normal.",
                        &[&skipped],
                    )));
                }
                ui.add_space(18.0);
                if secondary(ui, tr("Analyser à nouveau", "Scan again"), true).clicked() {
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
        mole_scene(ui, 480.0, "clean_empty");
        ui.label(strong(tr("Rien à nettoyer : le terrier est déjà propre.", "Nothing to clean: the burrow is already tidy.")));
        return;
    }

    let cats = [
        (Category::Systeme, None),
        (Category::Navigateurs, None),
        (Category::Applications, None),
        (Category::Jeux, None),
        (Category::Gpu, Some(tr("Optionnel · les jeux recompileront leurs shaders", "Optional · games will rebuild their shaders"))),
        (Category::Dev, Some(tr("Optionnel · re-téléchargé à la prochaine compilation", "Optional · downloaded again on the next build"))),
        (Category::Corbeille, Some(tr("Optionnel · suppression définitive", "Optional · permanent deletion"))),
    ];
    let mut k = 0;
    for (cat, hint) in cats {
        let items: Vec<usize> = selectable.iter().copied().filter(|&i| set.targets[i].category == cat).collect();
        if items.is_empty() {
            continue;
        }
        let chosen: u64 = items.iter().filter(|&&i| app.clean.sel[i]).map(|&i| set.scans[i].bytes).sum();
        stagger(ui, since, k, |ui| {
            ui.horizontal(|ui| {
                overline(ui, cat.label());
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(fmt_bytes(chosen)).font(FontId::new(12.5, num())).color(pal.muted));
                });
            });
            if let Some(h) = hint {
                ui.label(RichText::new(h).size(12.0).color(pal.muted));
            }
            ui.add_space(6.0);
            ui.add_space(2.0);
            for &i in &items {
                let t = &set.targets[i];
                let danger = matches!(t.kind, Kind::RecycleBin);
                let note = t.note.map(|n| (n, if danger { pal.bad } else { pal.muted }));
                row_card(ui, |ui| option_row(ui, &mut app.clean.sel[i], true, &t.name, note, &fmt_bytes(set.scans[i].bytes)));
            }
            ui.add_space(26.0);
        });
        k += 1;
    }

    if !blocked.is_empty() {
        stagger(ui, since, k, |ui| {
            ui.horizontal(|ui| {
                icon(ui, I_LOCK, 12.0, pal.warn);
                overline(ui, tr("Laissés de côté pour votre sécurité", "Left aside for your safety"));
            });
            ui.label(RichText::new(tr(
                "Ces applications sont ouvertes. Fermez-les puis cliquez sur « Réanalyser ».",
                "These apps are open. Close them, then click “Scan again”.",
            ))
            .size(12.5)
            .color(pal.muted));
            ui.add_space(6.0);
            ui.add_space(2.0);
            for &i in &blocked {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 100.0);
                        ui.label(body(&set.targets[i].name));
                        ui.label(RichText::new(capitalize(&set.scans[i].blocked.clone().unwrap_or_default())).size(12.5).color(pal.warn));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                        ui.label(RichText::new(fmt_bytes(set.scans[i].bytes)).font(FontId::new(15.0, num())).color(pal.muted));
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
        .exact_size(272.0)
        .resizable(false)
        .frame(Frame::new().inner_margin(Margin { left: 36, right: 0, top: 6, bottom: 0 }))
        .show(ui, |ui| {
            overline(ui, tr("À libérer", "To free up"));
            let v = ui.ctx().animate_value_with_time(egui::Id::new("sel_total"), total as f32, 0.4);
            ui.label(RichText::new(fmt_bytes(v as u64)).font(FontId::new(52.0, display_light())).color(pal.text));
            ui.label(muted(pl(chosen.len(), "élément sélectionné", "éléments sélectionnés", "item selected", "items selected")));
            ui.add_space(20.0);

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
                ui.add(egui::Label::new(RichText::new(tr("La corbeille sera vidée définitivement.", "The Recycle Bin will be emptied for good.")).font(FontId::new(14.0, semibold())).color(pal.bad)).wrap());
                ui.add(egui::Label::new(muted(tr("Ce que vous y avez mis ne pourra plus être récupéré.", "What you put there can't be recovered."))).wrap());
                ui.add_space(12.0);
                if primary(ui, tr("Oui, nettoyer", "Yes, clean up"), true).clicked() {
                    launch(app, &ctx, set.clone(), chosen.clone());
                }
                ui.add_space(6.0);
                if link(ui, tr("Annuler", "Cancel")).clicked() {
                    app.clean.confirm_bin = false;
                }
                return;
            }
            if primary_big(ui, tr("Nettoyer", "Clean up"), total > 0).clicked() {
                if bin {
                    app.clean.confirm_bin = true;
                } else {
                    launch(app, &ctx, set.clone(), chosen.clone());
                }
            }
            ui.add_space(12.0);
            if link(ui, tr("Réanalyser", "Scan again")).clicked() {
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
