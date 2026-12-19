//! Pages Réparation et Restauration.

use eframe::egui::{self, Color32, FontId, Layout, RichText};
use std::collections::HashMap;

use super::w::*;
use super::{pl, App, Job};
use optimole::backup::{self, Store};
use optimole::i18n::{tr, trf};
use optimole::{logx, maintenance, sys};

// ───────────────────────── Réparation ─────────────────────────

#[derive(Default)]
pub struct RepairPage {
    running: Option<(usize, Job<Result<String, String>>)>,
    results: HashMap<usize, Result<String, String>>,
    queue: Vec<usize>,
    auto_on: Option<bool>,
    note: Option<String>,
}

impl RepairPage {
    /// En revenant sur la page : l'état de l'entretien automatique est relu.
    pub fn reload(&mut self) {
        self.auto_on = None;
    }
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
            Err(_) => app.toast(trf("{0} : terminé avec un avertissement", "{0}: finished with a warning", &[&tasks[idx].name]), p().warn, now),
        }
        app.repair.results.insert(idx, r);
        app.repair.running = None;
        app.refresh_diag();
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
        super::page_header(
            ui,
            &format!("07 · {}", tr("Réparation", "Repair")),
            tr("Réparer et entretenir", "Repair and maintain"),
            tr(
                "Les outils officiels de Windows, pour les lenteurs, les saccades et les fichiers système abîmés.",
                "Windows' own tools, for slowdowns, stutter and damaged system files.",
            ),
        );

        let quick: Vec<usize> = (0..tasks.len()).filter(|&i| tasks[i].quick && (!tasks[i].admin || sys::is_admin())).collect();
        stagger(ui, since, 0, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 220.0);
                        ui.label(RichText::new(tr("Entretien rapide", "Quick care")).font(FontId::new(20.0, display())).color(pal.text));
                        ui.add(egui::Label::new(muted(tr(
                            "Cache DNS, mémoire en veille, TRIM des SSD. Environ une minute, sans aucun risque.",
                            "DNS cache, standby memory, SSD TRIM. About a minute, with no risk at all.",
                        )))
                        .wrap());
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary(ui, tr("Lancer l'entretien", "Run quick care"), !busy && !quick.is_empty()).clicked() {
                            let mut q = quick.clone();
                            let first = q.remove(0);
                            app.repair.queue = q;
                            start(&mut app.repair, &ctx, first);
                        }
                    });
                });
            });
        });
        ui.add_space(14.0);

        // ── Entretien automatique hebdomadaire
        stagger(ui, since, 1, |ui| {
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.add_space(2.0);
                        let mut on = app.repair.auto_on.unwrap_or_else(optimole::autocare::installed);
                        if toggle(ui, &mut on, true).changed() {
                            let r = if on {
                                std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| optimole::autocare::install(&exe))
                            } else {
                                optimole::autocare::remove()
                            };
                            match r {
                                Ok(()) => {
                                    app.repair.auto_on = Some(on);
                                    app.repair.note = Some(if on {
                                        tr("Entretien automatique activé : chaque dimanche à 13 h.", "Automatic care on: every Sunday at 1 pm.").to_string()
                                    } else {
                                        tr("Entretien automatique désactivé.", "Automatic care off.").to_string()
                                    });
                                }
                                Err(e) => app.repair.note = Some(e),
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(tr("Entretien automatique", "Automatic care")).font(FontId::new(17.0, display())).color(pal.text));
                        ui.add(egui::Label::new(muted(tr(
                            "Chaque dimanche à 13 h (ou dès que le PC est allumé et branché) : nettoyage sûr par défaut et cache DNS, sans fenêtre ni droits admin.",
                            "Every Sunday at 1 pm (or as soon as the PC is on and plugged in): the default safe cleanup and DNS cache, with no window and no admin rights.",
                        )))
                        .wrap());
                        let st = optimole::autocare::stats();
                        if let Some((date, freed)) = &st.last_auto {
                            ui.label(RichText::new(trf("Dernier passage : {0} · {1} libérés", "Last run: {0} · {1} freed", &[date, &optimole::ui::fmt_bytes(*freed)])).size(12.5).color(pal.muted));
                        }
                        ui.add(egui::Label::new(RichText::new(tr(
                            "Utilise OptiMole.exe à son emplacement actuel : si vous le déplacez, réactivez l'option.",
                            "Uses OptiMole.exe where it is now: if you move it, turn this on again.",
                        ))
                        .size(12.0)
                        .color(pal.muted))
                        .wrap());
                        if let Some(n) = &app.repair.note {
                            ui.label(RichText::new(n).size(12.5).color(pal.accent));
                        }
                    });
                });
            });
        });
        ui.add_space(30.0);

        stagger(ui, since, 2, |ui| {
            overline(ui, tr("Outils", "Tools"));
            ui.add_space(6.0);
            rule(ui);
            for (i, t) in tasks.iter().enumerate() {
                let allowed = !t.admin || sys::is_admin();
                ui.add_space(14.0);
                hover_row(ui, |ui| ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 130.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(t.name).font(FontId::new(15.0, semibold())).color(pal.text));
                            if let Some(l) = t.long {
                                tag(ui, l, pal.muted);
                            }
                            if t.admin && !sys::is_admin() {
                                tag(ui, tr("Admin", "Admin"), pal.warn);
                            }
                        });
                        ui.add(egui::Label::new(muted(t.desc)).wrap());
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let running_this = matches!(&app.repair.running, Some((k, _)) if *k == i);
                        if running_this {
                            ui.label(RichText::new(tr("En cours", "Running")).font(FontId::new(13.0, semibold())).color(pal.accent));
                        } else if app.repair.queue.contains(&i) {
                            ui.label(muted(tr("En attente", "Queued")));
                        } else if allowed {
                            if secondary(ui, tr("Lancer", "Run"), !busy).clicked() {
                                start(&mut app.repair, &ctx, i);
                            }
                        } else {
                            ui.label(RichText::new(tr("Mode admin requis", "Needs admin mode")).size(12.5).color(pal.muted));
                        }
                    });
                }));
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
        super::page_header(
            ui,
            &format!("08 · {}", tr("Restauration", "Restore")),
            tr("Revenir en arrière", "Go back"),
            tr(
                "Chaque réglage modifié par OptiMole a été sauvegardé. Remettez-le comme avant en un clic.",
                "Every setting OptiMole changed was backed up. Put it back the way it was in one click.",
            ),
        );
        let store = app.restore.store.as_mut().unwrap();

        if store.entries.is_empty() {
            stagger(ui, since, 0, |ui| {
                mole_scene(ui, 480.0, "restore_empty");
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Rien à annuler.", "Nothing to undo.")).font(FontId::new(22.0, display())).color(pal.text));
                ui.add(egui::Label::new(muted(tr(
                    "Quand vous appliquerez des optimisations, chacune apparaîtra ici avec un bouton pour la défaire.",
                    "When you apply settings, each one will show up here with a button to undo it.",
                )))
                .wrap());
            });
        } else {
            let ids: Vec<String> = store.entries.keys().cloned().collect();
            stagger(ui, since, 0, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(pl(ids.len(), "modification annulable", "modifications annulables", "change you can undo", "changes you can undo")).font(FontId::new(22.0, display())).color(pal.text));
                        ui.label(muted(tr("Un redémarrage garantit le retour à l'origine.", "A restart makes sure the original values are back.")));
                    });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if secondary(ui, tr("Tout restaurer", "Restore everything"), true).clicked() {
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
                                (tr("Tous les réglages d'origine sont rétablis", "Every original setting is back").to_string(), pal.good)
                            } else {
                                (trf("{0} élément(s) demandent le mode administrateur", "{0} item(s) need administrator mode", &[&errs]), pal.warn)
                            });
                        }
                    });
                });
            });
            ui.add_space(26.0);
            stagger(ui, since, 1, |ui| {
                // Regroupement par session : même minute d'application.
                let mut sessions: Vec<(String, Vec<String>)> = Vec::new();
                let mut sorted: Vec<(String, String)> = ids.iter().filter_map(|id| store.entries.get(id).map(|e| (e.applied_at.clone(), id.clone()))).collect();
                sorted.sort_by(|a, b| b.0.cmp(&a.0));
                for (date, id) in sorted {
                    match sessions.last_mut() {
                        Some((d, v)) if *d == date => v.push(id),
                        _ => sessions.push((date, vec![id])),
                    }
                }
                for (date, group) in &sessions {
                ui.horizontal(|ui| {
                    overline(ui, &trf("Session du {0}", "Session of {0}", &[date]));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if group.len() > 1 && link(ui, tr("Annuler cette session", "Undo this session")).clicked() {
                            let mut errs = 0;
                            for id in group {
                                if let Some(e) = store.entries.get(id).cloned() {
                                    if backup::restore_entry(&e).is_empty() {
                                        logx::log("RESTAURATION", &e.name);
                                        store.entries.remove(id);
                                    } else {
                                        errs += 1;
                                    }
                                }
                            }
                            let _ = store.save();
                            toast = Some(if errs == 0 {
                                (trf("Session du {0} annulée", "Session of {0} undone", &[date]), pal.good)
                            } else {
                                (trf("{0} élément(s) demandent le mode administrateur", "{0} item(s) need administrator mode", &[&errs]), pal.warn)
                            });
                        }
                    });
                });
                ui.add_space(6.0);
                rule(ui);
                for id in group {
                    let Some(e) = store.entries.get(id).cloned() else { continue };
                    ui.add_space(12.0);
                    hover_row(ui, |ui| ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 140.0);
                            ui.label(body(&e.name));
                            ui.label(RichText::new(trf("Modifié le {0}", "Changed on {0}", &[&e.applied_at])).font(FontId::new(12.0, num())).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary(ui, tr("Restaurer", "Restore"), true).clicked() {
                                let errs = backup::restore_entry(&e);
                                if errs.is_empty() {
                                    logx::log("RESTAURATION", &e.name);
                                    store.entries.remove(id);
                                    let _ = store.save();
                                    toast = Some((trf("Rétabli : {0}", "Restored: {0}", &[&e.name]), pal.good));
                                } else {
                                    toast = Some((errs.join(" ; "), pal.warn));
                                }
                            }
                        });
                    }));
                    ui.add_space(12.0);
                    rule(ui);
                }
                ui.add_space(24.0);
                }
            });
        }

        ui.add_space(26.0);
        if link(ui, tr("Ouvrir le dossier des journaux", "Open the logs folder")).clicked() {
            let _ = std::process::Command::new(sys::windir().join("explorer.exe")).arg(logx::data_dir()).spawn();
        }
        ui.add_space(40.0);
    });
    if let Some((t, c)) = toast {
        app.refresh_diag();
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
