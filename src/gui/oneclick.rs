//! Optimisation en 1 clic : préparation → ce qui va être fait → exécution → bilan.

use eframe::egui::{self, vec2, FontId, RichText, Sense, Stroke};
use std::sync::Arc;

use super::w::*;
use super::{App, Job, Page};
use optimole::backup::Store;
use optimole::clean::{self, ScanSet};
use optimole::i18n::{tr, trf};
use optimole::optimize::{self, After};
use optimole::ui::fmt_bytes;
use optimole::{maintenance, sys};

pub struct Plan {
    set: Arc<ScanSet>,
    clean_sel: Vec<usize>,
    states: Vec<Option<bool>>,
}

#[derive(Default, Clone)]
pub struct Summary {
    freed: u64,
    applied: usize,
    failed: Vec<String>,
    reboot: bool,
    tasks_ok: usize,
    rp: Option<Result<String, String>>,
}

#[derive(Default)]
pub enum Stage {
    #[default]
    Init,
    Preparing(Job<Plan>),
    Review,
    Running(Job<Summary>),
    Done(Summary),
}

#[derive(Default)]
pub struct OneClick {
    stage: Stage,
    plan: Option<Plan>,
    profile: usize,
    rp: bool,
}

impl OneClick {
    pub fn preparing(&self) -> bool {
        matches!(self.stage, Stage::Init | Stage::Preparing(_))
    }
}

fn chosen_tweaks(states: &[Option<bool>], profile: usize) -> Vec<&'static str> {
    optimize::catalog()
        .iter()
        .enumerate()
        .filter(|(i, t)| {
            states.get(*i).copied().flatten() != Some(true)
                && (!t.admin || sys::is_admin())
                && (t.recommended || (profile == 1 && t.gaming))
        })
        .map(|(_, t)| t.id)
        .collect()
}

fn quick_tasks() -> Vec<usize> {
    let t = maintenance::tasks();
    (0..t.len()).filter(|&i| t[i].quick && (!t[i].admin || sys::is_admin())).collect()
}

pub fn poll(app: &mut App, _ctx: &egui::Context, now: f64) {
    let oc = &mut app.oneclick;
    let mut next = None;
    match &mut oc.stage {
        Stage::Preparing(j) => {
            if let Some(pl) = j.poll() {
                oc.plan = Some(pl);
                next = Some(Stage::Review);
            }
        }
        Stage::Running(j) => {
            if let Some(s) = j.poll() {
                next = Some(Stage::Done(s));
            }
        }
        _ => {}
    }
    if let Some(n) = next {
        let done = matches!(n, Stage::Done(_));
        app.oneclick.stage = n;
        app.page_since = now;
        if done {
            app.toast(tr("Optimisation terminée", "Optimisation finished"), p().good, now);
            app.refresh_diag();
            app.clean = Default::default();
            app.tune = Default::default();
        }
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let ctx = ui.ctx().clone();
    if matches!(app.oneclick.stage, Stage::Init) {
        app.oneclick.rp = sys::is_admin();
        app.oneclick.stage = Stage::Preparing(Job::spawn(&ctx, |_| {
            let set = clean::scan_all();
            let clean_sel = set.selectable().into_iter().filter(|&i| set.targets[i].default_on).collect();
            let states = optimize::catalog().iter().map(optimize::is_applied).collect();
            Plan { set: Arc::new(set), clean_sel, states }
        }));
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            tr("Parcours guidé", "Guided run"),
            tr("Optimisation en 1 clic", "One-click optimise"),
            tr(
                "Nettoyage, réglages recommandés et entretien rapide. Vous voyez tout avant que quoi que ce soit ne change.",
                "Cleanup, recommended settings and quick care. You see everything before anything changes.",
            ),
        );

        match &app.oneclick.stage {
            Stage::Init | Stage::Preparing(_) => {
                ui.label(strong(tr("La taupe prépare le chantier…", "The mole is getting ready…")));
                ui.label(muted(tr("Rien n'est encore modifié.", "Nothing has changed yet.")));
                ui.add_space(14.0);
                tunnel(ui, None, "prep");
                ui.add_space(22.0);
                skeleton(ui, 3);
            }
            Stage::Review => review(app, ui, &ctx, now),
            Stage::Running(j) => {
                let pr = j.prog();
                running(ui, &pr);
            }
            Stage::Done(s) => {
                let s = s.clone();
                done(app, ui, &s, now);
            }
        }
        ui.add_space(40.0);
    });
}

/// Étape numérotée façon éditoriale : grand numéro argile, titre, détail.
fn step(ui: &mut egui::Ui, n: usize, title: &str, detail: &str, items: &[String], state: Option<u8>) {
    let pal = p();
    ui.horizontal(|ui| {
        // repère d'étape : pastille numérotée ; pleine et cochée une fois l'étape faite
        let (r, _) = ui.allocate_exact_size(vec2(40.0, 30.0), Sense::hover());
        let c = egui::pos2(r.min.x + 14.0, r.center().y);
        match state {
            Some(2) => {
                ui.painter().circle_filled(c, 14.0, pal.good);
                paint_icon(ui.painter(), c, I_CHECK, 13.0, pal.on_accent);
            }
            Some(0) => {
                ui.painter().circle_stroke(c, 13.5, Stroke::new(1.0, pal.line));
                ui.painter().text(c, egui::Align2::CENTER_CENTER, n.to_string(), FontId::new(13.0, semibold()), pal.faint);
            }
            _ => {
                ui.painter().circle_stroke(c, 13.5, Stroke::new(1.5, pal.accent));
                ui.painter().text(c, egui::Align2::CENTER_CENTER, n.to_string(), FontId::new(13.0, semibold()), pal.accent);
            }
        }
        ui.vertical(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(title).font(FontId::new(18.0, display())).color(if state == Some(0) { pal.muted } else { pal.text }));
            ui.add(egui::Label::new(muted(detail)).wrap());
            if !items.is_empty() {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(items.join("  ·  ")).size(13.0).color(pal.muted)).wrap());
            }
        });
    });
}

fn review(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, now: f64) {
    let pal = p();
    let since = app.page_since;
    let Some(plan) = &app.oneclick.plan else { return };
    let set = plan.set.clone();
    let clean_sel = plan.clean_sel.clone();
    let states = plan.states.clone();
    let clean_total: u64 = clean_sel.iter().map(|&i| set.scans[i].bytes).sum();
    let mut clean_items: Vec<String> = clean_sel
        .iter()
        .map(|&i| format!("{} ({})", set.targets[i].name.replace(" (cache)", ""), fmt_bytes(set.scans[i].bytes)))
        .collect();
    if clean_items.len() > 8 {
        let extra = clean_items.len() - 8;
        clean_items.truncate(8);
        clean_items.push(trf("+ {0} autres", "+ {0} more", &[&extra]));
    }

    stagger(ui, since, 0, |ui| {
        step(
            ui,
            1,
            &if clean_total > 0 { trf("Libérer {0}", "Free {0}", &[&fmt_bytes(clean_total)]) } else { tr("Rien à nettoyer", "Nothing to clean").into() },
            tr("Caches et fichiers temporaires. Les applications ouvertes sont laissées de côté.", "Caches and temporary files. Open apps are left alone."),
            &clean_items,
            None,
        );
    });
    ui.add_space(22.0);
    rule(ui);
    ui.add_space(22.0);

    let ids = chosen_tweaks(&states, app.oneclick.profile);
    let cat = optimize::catalog();
    let names: Vec<String> = ids.iter().filter_map(|id| cat.iter().find(|t| t.id == *id)).map(|t| t.name.to_string()).collect();
    stagger(ui, since, 1, |ui| {
        step(
            ui,
            2,
            &if names.is_empty() {
                tr("Windows est déjà bien réglé", "Windows is already well tuned").into()
            } else {
                super::pl(names.len(), "réglage à appliquer", "réglages à appliquer", "setting to apply", "settings to apply")
            },
            tr("Chaque valeur d'origine est sauvegardée : tout reste annulable.", "Every original value is backed up, so everything stays reversible."),
            &names,
            None,
        );
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(88.0);
            let mut prof = app.oneclick.profile;
            if tabs(ui, "oc_profile", &[tr("Recommandé", "Recommended"), "Gaming"], &mut prof) {
                app.oneclick.profile = prof;
            }
        });
    });
    ui.add_space(22.0);
    rule(ui);
    ui.add_space(22.0);

    let tasks = maintenance::tasks();
    let q = quick_tasks();
    let tnames: Vec<String> = q.iter().map(|&i| tasks[i].name.to_string()).collect();
    stagger(ui, since, 2, |ui| {
        step(ui, 3, tr("Entretien rapide", "Quick care"), tr("Outils officiels de Windows, sans risque.", "Windows' own tools, no risk."), &tnames, None);
    });
    ui.add_space(22.0);
    rule(ui);
    ui.add_space(26.0);

    if !sys::is_admin() {
        ui.horizontal(|ui| {
            tag(ui, tr("Mode limité", "Limited mode"), pal.warn);
            ui.label(RichText::new(tr(
                "Passez en administrateur pour davantage de nettoyage et de réglages.",
                "Switch to administrator mode for more cleanup and settings.",
            ))
            .size(13.0)
            .color(pal.muted));
        });
        ui.add_space(14.0);
    }

    ui.horizontal(|ui| {
        if primary_big(ui, tr("Lancer l'optimisation", "Start optimising"), true).clicked() {
            let sel = clean_sel.clone();
            let rp = app.oneclick.rp && sys::is_admin();
            let set2 = set.clone();
            let ids2 = ids.clone();
            app.oneclick.stage = Stage::Running(Job::spawn(ctx, move |rep| run_all(set2, sel, ids2, rp, rep)));
        }
        ui.add_space(16.0);
        if sys::is_admin() {
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    toggle(ui, &mut app.oneclick.rp, true);
                    ui.label(RichText::new(tr("Point de restauration avant", "Restore point first")).size(13.0).color(pal.muted));
                });
            });
        }
        ui.add_space(16.0);
        ui.vertical(|ui| {
            ui.add_space(14.0);
            if link(ui, tr("Annuler", "Cancel")).clicked() {
                app.oneclick = Default::default();
                app.go(Page::Home, now);
            }
        });
    });
}

fn run_all(set: Arc<ScanSet>, sel: Vec<usize>, ids: Vec<&'static str>, rp: bool, rep: super::Reporter) -> Summary {
    let mut s = Summary::default();
    if rp {
        rep.set(0, None, tr("Création d'un point de restauration système…", "Creating a system restore point…"));
        s.rp = Some(maintenance::restore_point());
    }
    rep.set(1, Some(0.0), tr("Nettoyage…", "Cleaning up…"));
    let o = clean::clean_items(&set, &sel, &mut |d, t, n| rep.set(1, Some(d as f32 / t.max(1) as f32), n));
    s.freed = o.freed;

    let all = optimize::catalog();
    let mut store = Store::load();
    for (k, id) in ids.iter().enumerate() {
        if let Some(t) = all.iter().find(|t| t.id == *id) {
            rep.set(2, Some(k as f32 / ids.len().max(1) as f32), t.name);
            match optimize::apply(t, &mut store) {
                Ok(()) => {
                    s.applied += 1;
                    s.reboot |= t.after != After::Now;
                }
                Err(e) => s.failed.push(format!("{} — {e}", t.name)),
            }
        }
    }

    let tasks = maintenance::tasks();
    let q = quick_tasks();
    for (k, &i) in q.iter().enumerate() {
        let base = k as f32 / q.len().max(1) as f32;
        let span = 1.0 / q.len().max(1) as f32;
        let name = tasks[i].name;
        if maintenance::run_task(&tasks[i], &mut |f, _| rep.set(3, Some(base + f.unwrap_or(0.0) * span), name)).is_ok() {
            s.tasks_ok += 1;
        }
    }
    rep.set(4, Some(1.0), tr("Terminé", "Done"));
    s
}

fn running(ui: &mut egui::Ui, pr: &super::Prog) {
    let steps = [tr("Nettoyage", "Cleanup"), tr("Réglages", "Settings"), tr("Entretien", "Care")];
    if pr.step == 0 {
        ui.label(muted(&pr.text));
        ui.add_space(10.0);
    }
    for (k, label) in steps.iter().enumerate() {
        let n = k + 1;
        let state: u8 = if pr.step > n { 2 } else if pr.step == n { 1 } else { 0 };
        let detail = match state {
            2 => tr("Terminé", "Done"),
            1 => pr.text.as_str(),
            _ => tr("En attente", "Waiting"),
        };
        step(ui, n, label, detail, &[], Some(state));
        if state == 1 {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(88.0);
                ui.vertical(|ui| tunnel(ui, pr.frac, &format!("run{n}")));
            });
        }
        ui.add_space(18.0);
        rule(ui);
        ui.add_space(18.0);
    }
}

fn done(app: &mut App, ui: &mut egui::Ui, s: &Summary, now: f64) {
    let pal = p();
    celebrate(ui, 480.0, &format!("oc_done_{}", s.freed));
    ui.add_space(4.0);
    overline(ui, tr("Chantier terminé", "All done"));
    ui.label(RichText::new(tr("Votre PC est plus léger.", "Your PC is lighter.")).font(FontId::new(36.0, display())).color(pal.text));
    ui.add_space(22.0);

    let freed = super::motion::spring_from(ui.ctx(), egui::Id::new(("oc_freed", s.freed)), 0.0, s.freed as f32, 22.0, 1.0);
    let col_w = (ui.available_width() - 50.0) / 3.0;
    ui.horizontal(|ui| {
        let mut first = true;
        let mut col = |ui: &mut egui::Ui, label: &str, value: String| {
            if !first {
                let (sep, _) = ui.allocate_exact_size(vec2(1.0, 70.0), Sense::hover());
                ui.painter().vline(sep.center().x, sep.y_range(), Stroke::new(1.0, pal.line));
            }
            first = false;
            ui.vertical(|ui| {
                ui.set_width(col_w);
                overline(ui, label);
                ui.label(RichText::new(value).font(FontId::new(40.0, display_light())).color(pal.text));
            });
        };
        col(ui, tr("Espace libéré", "Space freed"), fmt_bytes(freed as u64));
        col(ui, tr("Réglages appliqués", "Settings applied"), format!("{}", s.applied));
        col(ui, tr("Entretien", "Care"), format!("{} / {}", s.tasks_ok, quick_tasks().len()));
    });
    ui.add_space(18.0);
    if let Some(Err(e)) = &s.rp {
        ui.label(RichText::new(e).size(13.0).color(pal.warn));
    }
    for f in &s.failed {
        ui.add(egui::Label::new(RichText::new(f).size(13.0).color(pal.warn)).wrap());
    }
    if s.reboot {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            mark(ui, pal.brand);
            ui.label(strong(tr("Redémarrez le PC pour profiter de tous les réglages.", "Restart the PC to get the full benefit of the settings.")));
        });
    }
    ui.add_space(22.0);
    ui.horizontal(|ui| {
        if primary(ui, tr("Retour à la vue d'ensemble", "Back to overview"), true).clicked() {
            app.oneclick = Default::default();
            let ctx = ui.ctx().clone();
            app.start_diag(&ctx);
            app.go(Page::Home, now);
        }
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.add_space(8.0);
            ui.label(muted(tr("Tout est annulable dans « Restauration ».", "Everything can be undone in “Restore”.")));
        });
    });
}
