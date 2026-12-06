//! Pages Réparation et Restauration.

use eframe::egui::{self, Color32, FontId, Layout, RichText};
use std::collections::HashMap;

use super::w::*;
use super::{App, Job};
use optimole::backup::{self, Store};
use optimole::{logx, maintenance, sys};

// ───────────────────────── Réparation ─────────────────────────

#[derive(Default)]
pub struct RepairPage {
    running: Option<(usize, Job<Result<String, String>>)>,
    results: HashMap<usize, Result<String, String>>,
    queue: Vec<usize>,
}

fn start(page: &mut RepairPage, ctx: &egui::Context, idx: usize) {
    page.results.remove(&idx);
    page.running = Some((
        idx,
        Job::spawn(ctx, move |rep| {
            let tasks = maintenance::tasks();
            maintenance::run_task(&tasks[idx], &mut |f, msg| rep.set(0, f, msg))
        }),
    ));
}

pub fn poll(app: &mut App, ctx: &egui::Context, now: f64) {
    let mut finished = None;
    if let Some((idx, j)) = &mut app.repair.running {
        if let Some(r) = j.poll() {
            finished = Some((*idx, r));
        }
    }
    if let Some((idx, r)) = finished {
        let tasks = maintenance::tasks();
        match &r {
            Ok(m) => app.toast(m.clone(), p().good, now),
            Err(_) => app.toast(format!("{} : terminé avec un avertissement", tasks[idx].name), p().warn, now),
        }
        app.repair.results.insert(idx, r);
        app.repair.running = None;
        if !app.repair.queue.is_empty() {
            let next = app.repair.queue.remove(0);
            start(&mut app.repair, ctx, next);
        }
    }
}

pub fn show_repair(app: &mut App, ui: &mut egui::Ui, _now: f64) {
    let ctx = ui.ctx().clone();
    let tasks = maintenance::tasks();
    let busy = app.repair.running.is_some();
    let since = app.page_since;
    let pal = p();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(ui, "05 · Réparation", "Réparer et entretenir", "Les outils officiels de Windows, pour les lenteurs, les saccades et les fichiers système abîmés.");

        let quick: Vec<usize> = (0..tasks.len()).filter(|&i| tasks[i].quick && (!tasks[i].admin || sys::is_admin())).collect();
        stagger(ui, since, 0, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 200.0);
                        ui.label(RichText::new("Entretien rapide").font(FontId::new(20.0, display())).color(pal.text));
                        ui.label(muted("Cache DNS, mémoire en veille, TRIM des SSD. Environ une minute, sans aucun risque."));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary(ui, "Lancer l'entretien", !busy && !quick.is_empty()).clicked() {
                            let mut q = quick.clone();
                            let first = q.remove(0);
                            app.repair.queue = q;
                            start(&mut app.repair, &ctx, first);
                        }
                    });
                });
            });
        });
        ui.add_space(30.0);

        stagger(ui, since, 1, |ui| {
            overline(ui, "Outils");
            ui.add_space(6.0);
            rule(ui);
            for (i, t) in tasks.iter().enumerate() {
                let allowed = !t.admin || sys::is_admin();
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 130.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(t.name).font(FontId::new(15.0, semibold())).color(pal.text));
                            if let Some(l) = t.long {
                                tag(ui, l, pal.muted);
                            }
                            if t.admin && !sys::is_admin() {
                                tag(ui, "Admin", pal.warn);
                            }
                        });
                        ui.add(egui::Label::new(muted(t.desc)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let running_this = matches!(&app.repair.running, Some((k, _)) if *k == i);
                        if running_this {
                            ui.label(RichText::new("En cours").font(FontId::new(13.0, semibold())).color(pal.accent));
                        } else if app.repair.queue.contains(&i) {
                            ui.label(muted("En attente"));
                        } else if secondary(ui, "Lancer", allowed && !busy).clicked() {
                            start(&mut app.repair, &ctx, i);
                        }
                    });
                });
                if let Some((k, j)) = &app.repair.running {
                    if *k == i {
                        let pr = j.prog();
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(muted(&pr.text));
                            if let Some(f) = pr.frac {
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(figure(format!("{:.0} %", f * 100.0), 15.0));
                                });
                            }
                        });
                        tunnel(ui, pr.frac, &format!("task{i}"));
                    }
                }
                if let Some(r) = app.repair.results.get(&i) {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let (ok, msg) = match r {
                            Ok(m) => (true, m.as_str()),
                            Err(e) => (false, e.as_str()),
                        };
                        mark(ui, if ok { pal.good } else { pal.warn });
                        ui.label(RichText::new(msg).size(13.0).color(if ok { pal.good } else { pal.warn }));
                    });
                }
                ui.add_space(14.0);
                rule(ui);
            }
        });
        ui.add_space(40.0);
    });
}

// ───────────────────────── Restauration ─────────────────────────

#[derive(Default)]
pub struct RestorePage {
    store: Option<Store>,
}

pub fn show_restore(app: &mut App, ui: &mut egui::Ui, now: f64) {
    if app.restore.store.is_none() {
        app.restore.store = Some(Store::load());
    }
    let since = app.page_since;
    let pal = p();
    let mut toast: Option<(String, Color32)> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(ui, "06 · Restauration", "Revenir en arrière", "Chaque réglage modifié par OptiMole a été sauvegardé. Remettez-le comme avant en un clic.");
        let store = app.restore.store.as_mut().unwrap();

        if store.entries.is_empty() {
            stagger(ui, since, 0, |ui| {
                mole_scene(ui, 420.0, "restore_empty");
                ui.add_space(6.0);
                ui.label(RichText::new("Rien à annuler.").font(FontId::new(22.0, display())).color(pal.text));
                ui.add(egui::Label::new(muted("Quand vous appliquerez des optimisations, chacune apparaîtra ici avec un bouton pour la défaire.")).wrap());
            });
        } else {
            let ids: Vec<String> = store.entries.keys().cloned().collect();
            stagger(ui, since, 0, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{}", ids.len())).font(FontId::new(52.0, display_light())).color(pal.text));
                        ui.label(muted("modification(s) annulable(s). Un redémarrage garantit le retour à l'origine."));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary(ui, "Tout restaurer", true).clicked() {
                            let mut errs = 0;
                            for id in &ids {
                                let e = store.entries[id].clone();
                                if backup::restore_entry(&e).is_empty() {
                                    logx::log("RESTAURATION", &e.name);
                                    store.entries.remove(id);
                                } else {
                                    errs += 1;
                                }
                            }
                            let _ = store.save();
                            toast = Some(if errs == 0 {
                                ("Tous les réglages d'origine sont rétablis".into(), pal.good)
                            } else {
                                (format!("{errs} élément(s) demandent le mode administrateur"), pal.warn)
                            });
                        }
                    });
                });
            });
            ui.add_space(26.0);
            stagger(ui, since, 1, |ui| {
                overline(ui, "Modifications");
                ui.add_space(6.0);
                rule(ui);
                for id in &ids {
                    let Some(e) = store.entries.get(id).cloned() else { continue };
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 140.0);
                            ui.label(body(&e.name));
                            ui.label(RichText::new(format!("Modifié le {}", e.applied_at)).font(FontId::new(12.0, num())).color(pal.faint));
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary(ui, "Restaurer", true).clicked() {
                                let errs = backup::restore_entry(&e);
                                if errs.is_empty() {
                                    logx::log("RESTAURATION", &e.name);
                                    store.entries.remove(id);
                                    let _ = store.save();
                                    toast = Some((format!("Rétabli : {}", e.name), pal.good));
                                } else {
                                    toast = Some((errs.join(" ; "), pal.warn));
                                }
                            }
                        });
                    });
                    ui.add_space(12.0);
                    rule(ui);
                }
            });
        }

        ui.add_space(26.0);
        if link(ui, "Ouvrir le dossier des journaux").clicked() {
            let _ = std::process::Command::new(sys::windir().join("explorer.exe")).arg(logx::data_dir()).spawn();
        }
        ui.add_space(40.0);
    });
    if let Some((t, c)) = toast {
        app.toast(t, c, now);
        app.startup_reload();
    }
}

impl App {
    /// Après une restauration, la liste de démarrage et l'état des réglages sont relus.
    pub fn startup_reload(&mut self) {
        self.startup = Default::default();
        self.tune = Default::default();
    }
}
