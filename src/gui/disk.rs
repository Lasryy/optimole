//! Page Espace disque : ce qui remplit le disque, en lecture seule.

use eframe::egui::{self, vec2, FontId, Frame, Layout, Margin, RichText, Sense, Stroke};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::w::*;
use super::{App, Job, Page};
use optimole::diskmap::{self, Map, Verdict, Where};
use optimole::i18n::{tr, trf};
use optimole::sys;
use optimole::ui::fmt_bytes;

#[derive(Default)]
pub struct DiskPage {
    /// Lecteur choisi (None = celui de Windows).
    selected: Option<PathBuf>,
    job: Option<Job<Map>>,
    cancel: Arc<AtomicBool>,
    map: Option<Arc<Map>>,
    cur: usize,
    /// Réanalyse du dossier affiché (après une suppression faite ailleurs) : (nœud, tâche).
    refresh: Option<(usize, Job<Map>)>,
    was_focused: bool,
}

impl DiskPage {
    /// Analyse en cours, ou pas encore de résultat (mode capture).
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.map.is_none()
    }
}

/// Lance l'analyse du lecteur sélectionné.
pub fn start_scan(app: &mut App, ctx: &egui::Context) {
    let mount = app.disk.selected.clone().unwrap_or_else(sys::system_drive);
    let cancel = Arc::new(AtomicBool::new(false));
    app.disk.cancel = cancel.clone();
    app.disk.map = None;
    app.disk.job = Some(Job::spawn(ctx, move |rep| {
        diskmap::scan(
            &mount,
            &|files, bytes| rep.set(0, None, trf("{0} fichiers · {1}", "{0} files · {1}", &[&optimole::ui::fmt_count(files), &fmt_bytes(bytes)])),
            &cancel,
        )
    }));
}

pub fn poll(app: &mut App, ctx: &egui::Context, now: f64) {
    // retour dans OptiMole (après l'Explorateur ou le Finder) : ce qui a été supprimé disparaît
    // tout de suite, puis le dossier affiché est réanalysé en arrière-plan
    let focused = ctx.input(|i| i.raw.focused);
    let back = focused && !app.disk.was_focused;
    app.disk.was_focused = focused;
    if back && app.page == super::Page::Disk && app.disk.job.is_none() && app.disk.refresh.is_none() {
        if let Some(map) = app.disk.map.as_mut() {
            let cur = app.disk.cur.min(map.nodes.len().saturating_sub(1));
            Arc::make_mut(map).prune_missing(cur);
            if cur != 0 {
                let path = map.path_of(cur);
                let cancel = app.disk.cancel.clone();
                app.disk.refresh = Some((cur, Job::spawn(ctx, move |_| diskmap::scan(&path, &|_, _| {}, &cancel))));
            }
        }
    }
    if let Some((at, j)) = &mut app.disk.refresh {
        if let Some(sub) = j.poll() {
            let at = *at;
            app.disk.refresh = None;
            if let Some(map) = app.disk.map.as_mut() {
                Arc::make_mut(map).graft(at, sub);
            }
        }
    }
    if let Some(j) = &mut app.disk.job {
        if let Some(map) = j.poll() {
            app.disk.job = None;
            app.disk.cur = 0;
            if !map.cancelled {
                app.toast(trf("{0} analysés", "{0} scanned", &[&fmt_bytes(map.nodes[0].size)]), p().good, now);
            }
            app.disk.map = Some(Arc::new(map));
            app.page_since = now;
        }
    }
}

#[cfg(target_os = "macos")]
fn open_in_explorer(path: &Path, select: bool) {
    sys::reveal(path, select);
}

#[cfg(windows)]
fn open_in_explorer(path: &Path, select: bool) {
    let mut cmd = std::process::Command::new(sys::windir().join("explorer.exe"));
    if select {
        cmd.arg(format!("/select,{}", path.display()));
    } else {
        cmd.arg(path);
    }
    let _ = cmd.spawn();
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let ctx = ui.ctx().clone();
    // espace libre des lecteurs : relevé en direct
    let drives = app.live.get().drives;
    let selected = app.disk.selected.clone().unwrap_or_else(sys::system_drive);
    let pal = p();
    let since = app.page_since;

    if let Some(map) = app.disk.map.clone() {
        if big_files_side(ui, &map) {
            app.toast(
                tr("Fichier système : OptiMole ne l'ouvre pas, pour éviter une suppression par erreur.", "System file: OptiMole won't open it, to avoid deleting it by mistake."),
                p().warn,
                now,
            );
        }
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            &format!("03 · {}", tr("Espace disque", "Disk space")),
            tr("Ce qui remplit le disque", "What's filling your drive"),
            tr(
                "Lecture seule : OptiMole ne supprime rien ici. Ouvrez un dossier pour décider vous-même.",
                "Read-only: OptiMole deletes nothing here. Open a folder to decide for yourself.",
            ),
        );

        // ── Lecteurs
        stagger(ui, since, 0, |ui| {
            ui.horizontal(|ui| {
                for d in &drives {
                    let (mount, free, total) = (&d.mount, &d.free, &d.total);
                    let sel = *mount == selected;
                    let (rect, resp) = ui.allocate_exact_size(vec2(170.0, 62.0), Sense::click());
                    let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered() || sel, 0.15);
                    let painter = ui.painter();
                    painter.rect_filled(rect, egui::CornerRadius::same(8), alpha(pal.sunk, 0.6 * h));
                    let letter = mount.display().to_string().trim_end_matches('\\').to_string();
                    painter.text(rect.min + vec2(12.0, 8.0), egui::Align2::LEFT_TOP, &letter, FontId::new(20.0, num()), if sel { pal.brand } else { pal.text });
                    painter.text(
                        rect.min + vec2(12.0, 34.0),
                        egui::Align2::LEFT_TOP,
                        {
                            let s = trf("{0} libres sur {1}", "{0} free of {1}", &[&fmt_bytes(*free), &fmt_bytes(*total)]);
                            if d.ssd { format!("SSD · {s}") } else { s }
                        },
                        FontId::new(12.0, egui::FontFamily::Proportional),
                        pal.muted,
                    );
                    let used = 1.0 - *free as f32 / (*total).max(1) as f32;
                    let bar = egui::Rect::from_min_size(egui::pos2(rect.min.x + 12.0, rect.max.y - 7.0), vec2(rect.width() - 24.0, 3.0));
                    painter.rect_filled(bar, egui::CornerRadius::same(1), pal.line);
                    let col = if used > 0.9 { pal.bad } else if used > 0.8 { pal.warn } else { pal.accent };
                    painter.rect_filled(egui::Rect::from_min_size(bar.min, vec2(bar.width() * used, 3.0)), egui::CornerRadius::same(1), col);
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel && app.disk.job.is_none() {
                        app.disk.selected = Some(mount.clone());
                        app.disk.map = None;
                        app.page_since = now;
                    }
                }
            });
        });
        ui.add_space(22.0);

        let mount = selected.clone();
        let letter = mount.display().to_string().trim_end_matches('\\').to_string();

        // ── Analyse en cours
        if let Some(j) = &app.disk.job {
            let pr = j.prog();
            ui.label(strong(trf("Analyse de {0}…", "Scanning {0}…", &[&letter])));
            ui.label(muted(if pr.text.is_empty() { tr("Lecture du disque…", "Reading the drive…").to_string() } else { pr.text.clone() }));
            ui.add_space(12.0);
            progress_bar(ui, None, "disk-scan");
            ui.add_space(12.0);
            if link(ui, tr("Arrêter l'analyse", "Stop scanning")).clicked() {
                app.disk.cancel.store(true, Ordering::Relaxed);
            }
            ui.add_space(22.0);
            skeleton(ui, 6);
            return;
        }

        // ── Pas encore analysé
        let Some(map) = app.disk.map.clone() else {
            stagger(ui, since, 1, |ui| {
                ui.horizontal(|ui| {
                    if primary_big(ui, &trf("Analyser {0}", "Scan {0}", &[&letter]), true).clicked() {
                        start_scan(app, &ctx);
                    }
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(12.0);
                        ui.label(muted(tr(
                            "Une à deux minutes pour un disque bien rempli.",
                            "One to two minutes for a well-filled drive.",
                        )));
                    });
                });
            });
            return;
        };

        // ── Fil d'Ariane
        let cur = app.disk.cur.min(map.nodes.len().saturating_sub(1));
        let mut chain = vec![cur];
        while let Some(parent) = map.nodes[*chain.last().unwrap()].parent {
            chain.push(parent);
        }
        chain.reverse();
        stagger(ui, since, 1, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (k, &n) in chain.iter().enumerate() {
                    let name = if k == 0 { letter.clone() } else { map.nodes[n].name.clone() };
                    let last = k + 1 == chain.len();
                    let r = ui.add(
                        egui::Label::new(RichText::new(name).font(FontId::new(15.0, if last { semibold() } else { egui::FontFamily::Proportional })).color(if last { pal.text } else { pal.accent }))
                            .sense(Sense::click()),
                    );
                    if !last && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        app.disk.cur = n;
                        app.page_since = now;
                    }
                    if !last {
                        ui.label(RichText::new("›").color(pal.faint));
                    }
                }
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    if link(ui, tr("Ouvrir dans l'Explorateur", "Open in File Explorer")).clicked() {
                        open_in_explorer(&map.path_of(cur), false);
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(RichText::new(trf("{0} · {1} fichiers", "{0} · {1} files", &[&fmt_bytes(map.nodes[cur].size), &optimole::ui::fmt_count(map.nodes[cur].files)])).font(FontId::new(13.0, num())).color(pal.muted));
        });
        ui.add_space(16.0);

        // ── Contenu du dossier courant
        stagger(ui, since, 2, |ui| {
            ui.add_space(2.0);
            let total = map.nodes[cur].size.max(1);
            let children: Vec<usize> = map.nodes[cur].children.iter().copied().take(40).collect();
            for (k, &c) in children.iter().enumerate() {
                let node = &map.nodes[c];
                if node.size == 0 {
                    continue;
                }
                let path = map.path_of(c);
                let hint = diskmap::hint(&path);
                let frac = node.size as f32 / total as f32;
                let resp = row_card(ui, |ui| {
                    let r = ui
                        .horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width() - 150.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&node.name).size(14.5).color(pal.text));
                                    let (v, _) = diskmap::verdict(&path);
                                    if v != Verdict::Yours {
                                        let (_, label, col) = verdict_style(v);
                                        tag(ui, label, col);
                                    }
                                });
                                if let Some((h, _)) = hint {
                                    ui.add(egui::Label::new(RichText::new(h).size(12.5).color(pal.muted)).wrap());
                                }
                                ui.add_space(4.0);
                                let w = ui.available_width();
                                let (bar, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
                                let f = ui.ctx().animate_value_with_time(egui::Id::new(("disk-bar", c)), frac, 0.5);
                                ui.painter().rect_filled(bar, egui::CornerRadius::same(3), pal.sunk);
                                ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, vec2((w * f).max(6.0), 6.0)), egui::CornerRadius::same(3), if k == 0 { pal.accent } else { alpha(pal.accent, 0.55) });
                            });
                            ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                                ui.label(figure(fmt_bytes(node.size), 15.0));
                                ui.add_space(4.0);
                                ui.label(RichText::new(format!("{:.0} %", frac * 100.0)).font(FontId::new(12.5, num())).color(pal.muted));
                            });
                        })
                        .response;
                    r
                });
                let click = ui.interact(resp.rect, egui::Id::new(("disk-row", c)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if click.clicked() {
                    if node.children.is_empty() {
                        open_in_explorer(&path, false);
                    } else {
                        app.disk.cur = c;
                        app.page_since = now;
                    }
                }
                if let Some((_, w)) = hint {
                    let target = match w {
                        Where::Clean => Some(Page::Clean),
                        Where::Optimize => Some(Page::Optimize),
                        Where::Repair => Some(Page::Repair),
                        Where::Nowhere => None,
                    };
                    if let Some(t) = target {
                        ui.horizontal(|ui| {
                            ui.add_space(16.0);
                            if link(ui, tr("Y aller", "Go there")).clicked() {
                                app.go(t, now);
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
            }
            if map.nodes[cur].own > 0 {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Fichiers posés dans ce dossier", "Files directly in this folder")).size(14.0).color(pal.muted));
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(figure(fmt_bytes(map.nodes[cur].own), 15.0));
                    });
                });
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if cur != 0 && link_back(ui, tr("Dossier parent", "Parent folder")).clicked() {
                    app.disk.cur = map.nodes[cur].parent.unwrap_or(0);
                    app.page_since = now;
                }
                ui.add_space(16.0);
                if link(ui, tr("Analyser à nouveau", "Scan again")).clicked() {
                    app.disk.map = None;
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(trf(
                "{0} fichiers analysés · {1} dossiers protégés ignorés",
                "{0} files scanned · {1} protected folders skipped",
                &[&optimole::ui::fmt_count(map.files), &map.unreadable],
            ))
            .size(12.0)
            .color(pal.muted));
        });
        ui.add_space(40.0);
    });
}

/// Pastille de verdict : icône, mot clair, couleur.
fn verdict_style(v: Verdict) -> (char, &'static str, egui::Color32) {
    let pal = p();
    match v {
        Verdict::System => (I_LOCK, tr("Ne pas supprimer", "Do not delete"), pal.bad),
        Verdict::AppData => (I_WARN, tr("Données d'appli", "App data"), pal.warn),
        Verdict::Cache => (I_OK, tr("Cache, supprimable", "Cache, safe to clear"), pal.good),
        Verdict::Yours => (I_INFO, tr("Vos fichiers", "Your files"), pal.muted),
    }
}

/// Ligne « icône + verdict » puis l'explication en clair.
fn verdict_block(ui: &mut egui::Ui, path: &Path) {
    let (v, why) = diskmap::verdict(path);
    let (ic, label, col) = verdict_style(v);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        icon(ui, ic, 12.5, col);
        ui.label(RichText::new(label).font(FontId::new(12.5, semibold())).color(col));
    });
    ui.add(egui::Label::new(RichText::new(why).size(12.0).color(p().muted)).wrap());
}

/// Liste des plus gros fichiers. Renvoie true si l'on a cliqué un fichier système (non ouvert).
fn big_files_side(ui: &mut egui::Ui, map: &Map) -> bool {
    let pal = p();
    let mut blocked = false;
    egui::Panel::right("disk_side")
        .exact_size(300.0)
        .resizable(false)
        .frame(Frame::new().inner_margin(Margin { left: 36, right: 0, top: 6, bottom: 0 }))
        .show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("bigfiles").auto_shrink([false, false]).show(ui, |ui| {
                overline(ui, tr("Plus gros fichiers", "Largest files"));
                ui.add_space(10.0);
                if map.big_files.is_empty() {
                    ui.label(muted(tr("Aucun fichier de plus de 100 Mo.", "No file over 100 MB.")));
                }
                for (k, (path, size)) in map.big_files.iter().take(14).enumerate() {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let short: String = if name.chars().count() > 24 { format!("{}…", name.chars().take(23).collect::<String>()) } else { name };
                    let parent = path.parent().map(|p| p.display().to_string()).unwrap_or_default();
                    let r = hover_row(ui, |ui| {
                        ui.add_space(6.0);
                        let r = ui
                            .horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - 72.0);
                                    ui.add(egui::Label::new(RichText::new(short).size(13.5).color(pal.text)).truncate());
                                    let p: String = if parent.chars().count() > 30 { format!("…{}", parent.chars().rev().take(29).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { parent.clone() };
                                    ui.add(egui::Label::new(RichText::new(p).size(11.5).color(pal.muted)).truncate());
                                });
                                ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                                    ui.label(RichText::new(fmt_bytes(*size)).font(FontId::new(13.5, num())).color(pal.text));
                                });
                            })
                            .response;
                        // ce qu'on peut en faire, dit clairement (pas seulement au survol)
                        verdict_block(ui, path);
                        ui.add_space(6.0);
                        r
                    });
                    let system = diskmap::verdict(path).0 == Verdict::System;
                    let click = ui.interact(r.rect, egui::Id::new(("bigfile", k)), Sense::click());
                    let click = if system { click } else { click.on_hover_cursor(egui::CursorIcon::PointingHand) };
                    if click.on_hover_text(path.display().to_string()).clicked() {
                        // un fichier système n'est jamais ouvert dans l'Explorateur
                        if system {
                            blocked = true;
                        } else {
                            open_in_explorer(path, true);
                        }
                    }
                    // séparateur sous tout l'élément (verdict compris)
                    let y = ui.cursor().min.y + 4.0;
                    ui.painter().hline(r.rect.x_range(), y, Stroke::new(1.0, pal.line));
                    ui.add_space(10.0);
                }
                ui.add_space(10.0);
                ui.add(egui::Label::new(RichText::new(tr("Cliquez pour l'afficher dans l'Explorateur.", "Click to show it in File Explorer.")).size(12.0).color(pal.muted)).wrap());
            });
        });
    blocked
}
