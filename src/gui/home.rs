//! Vue d'ensemble : état du PC, chiffres clés, ce qui le ralentit.

use eframe::egui::{self, vec2, Color32, FontId, Layout, RichText, Sense, Stroke};

use super::w::*;
use super::{App, Page};
use optimole::diagnose::{Goto, Sev};
use optimole::i18n::tr;
use optimole::ui::fmt_bytes;

fn headline(score: u32) -> (&'static str, &'static str) {
    match score {
        85..=100 => (
            tr("Votre PC tourne bien.", "Your PC is running well."),
            tr("Quelques réglages peuvent encore le rendre plus vif.", "A few settings can still make it snappier."),
        ),
        70..=84 => (
            tr("Votre PC est en bon état.", "Your PC is in good shape."),
            tr("Un nettoyage et deux ou trois réglages le rendront plus fluide.", "A cleanup and a couple of settings will make it smoother."),
        ),
        50..=69 => (
            tr("Votre PC peut aller nettement plus vite.", "Your PC could be noticeably faster."),
            tr("Plusieurs choses le freinent. OptiMole peut en régler la plupart, sans rien casser.", "Several things hold it back. OptiMole can fix most of them without breaking anything."),
        ),
        _ => (
            tr("Votre PC a besoin d'un vrai coup de propre.", "Your PC needs a real cleanup."),
            tr("Des problèmes importants le ralentissent. Commencez par l'optimisation en 1 clic.", "Serious issues are slowing it down. Start with one-click optimise."),
        ),
    }
}

/// Grande note : chiffre fin en Bahnschrift, « /100 » posé sur la même ligne de base.
fn big_score(ui: &mut egui::Ui, score: Option<u32>) {
    let pal = p();
    let (txt, col) = match score {
        Some(s) => {
            let v = ui.ctx().animate_value_with_time(egui::Id::new("score_num"), s as f32, 1.2);
            (format!("{}", v.round() as u32), score_color(s))
        }
        None => ("—".to_string(), pal.faint),
    };
    let big = ui.painter().layout_no_wrap(txt, FontId::new(104.0, display_light()), col);
    let small = ui.painter().layout_no_wrap("/100".into(), FontId::new(20.0, num()), pal.muted);
    let size = vec2(big.size().x + small.size().x + 6.0, big.size().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let baseline = rect.min.y + big.size().y * 0.66;
    ui.painter().galley(rect.min, big.clone(), col);
    let sx = rect.min.x + big.size().x + 6.0;
    ui.painter().galley(egui::pos2(sx, baseline - small.size().y * 0.8), small, pal.muted);
}

/// Libellé de sévérité en toutes lettres (la couleur seule ne suffit pas).
fn severity(sev: Sev) -> (&'static str, Color32) {
    let pal = p();
    match sev {
        Sev::Bad => (tr("Urgent", "Urgent"), pal.bad),
        Sev::Warn => (tr("À surveiller", "Worth a look"), pal.warn),
        _ => (tr("Conseil", "Tip"), pal.muted),
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let since = app.page_since;
    let pal = p();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let analysing = app.diag_job.is_some() || app.diag.is_none();
        let score = if analysing { None } else { app.diag.as_ref().map(|d| d.score) };

        // ── Accroche (gauche) + note (droite)
        ui.add_space(6.0);
        stagger(ui, since, 0, |ui| {
            ui.horizontal(|ui| {
                let left_w = ui.available_width() - 230.0;
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    overline(ui, &format!("01 · {}", tr("Vue d'ensemble", "Overview")));
                    ui.add_space(8.0);
                    let (h, s) = match (analysing, &app.diag) {
                        (true, _) => (
                            tr("La taupe inspecte votre PC…", "The mole is inspecting your PC…"),
                            tr("Processeur, mémoire, disques, démarrage. Rien n'est modifié.", "CPU, memory, drives, startup. Nothing is changed."),
                        ),
                        (false, Some(d)) => headline(d.score),
                        (false, None) => (tr("Analyse indisponible.", "Check unavailable."), tr("Relancez l'analyse.", "Run the check again.")),
                    };
                    ui.add(egui::Label::new(RichText::new(h).font(FontId::new(34.0, display())).color(pal.text)).wrap());
                    ui.add_space(6.0);
                    ui.add(egui::Label::new(RichText::new(s).size(15.5).color(pal.muted)).wrap());
                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        if primary_big(ui, tr("Optimiser en 1 clic", "One-click optimise"), !analysing).clicked() {
                            app.oneclick = Default::default();
                            app.go(Page::OneClick, now);
                        }
                        ui.add_space(14.0);
                        ui.vertical(|ui| {
                            ui.add_space(12.0);
                            if !analysing && link(ui, tr("Analyser à nouveau", "Check again")).clicked() {
                                let ctx = ui.ctx().clone();
                                app.start_diag(&ctx);
                            }
                        });
                    });
                });
                ui.with_layout(Layout::top_down(egui::Align::Max), |ui| {
                    overline(ui, tr("État de santé", "Health"));
                    big_score(ui, score);
                });
            });
        });

        ui.add_space(18.0);
        stagger(ui, since, 1, |ui| ground_meter(ui, score, "meter"));

        let Some(d) = app.diag.clone() else { return };
        if analysing {
            return;
        }
        ui.add_space(26.0);

        // ── Chiffres clés, séparés par des filets
        stagger(ui, since, 2, |ui| {
            let sysd = optimole::sys::system_drive().display().to_string();
            let disk = d.disks.iter().find(|x| x.mount.eq_ignore_ascii_case(&sysd)).or(d.disks.first()).cloned();
            let col_w = (ui.available_width() - 3.0 * 25.0) / 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let mut first = true;
                let mut col = |ui: &mut egui::Ui, label: &str, value: String, sub: String, bar: Option<(f32, Color32)>, id: &str| {
                    if !first {
                        let r = ui.available_rect_before_wrap();
                        let (sep, _) = ui.allocate_exact_size(vec2(1.0, 82.0), Sense::hover());
                        ui.painter().vline(sep.center().x, r.top()..=r.top() + 82.0, Stroke::new(1.0, pal.line));
                    }
                    first = false;
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        overline(ui, label);
                        ui.label(figure(value, 28.0));
                        ui.label(muted(sub));
                        ui.add_space(4.0);
                        if let Some((f, c)) = bar {
                            usage_bar(ui, f, c, egui::Id::new(id));
                        }
                    });
                };
                let cpu_c = if d.cpu_pct > 80.0 { pal.bad } else if d.cpu_pct > 50.0 { pal.warn } else { pal.accent };
                col(ui, tr("Processeur", "CPU"), format!("{:.0} %", d.cpu_pct), format!("{} threads", d.threads), Some((d.cpu_pct / 100.0, cpu_c)), "b_cpu");
                let ram_c = if d.ram_pct > 85 { pal.bad } else if d.ram_pct > 70 { pal.warn } else { pal.accent };
                col(ui, tr("Mémoire", "Memory"), format!("{} %", d.ram_pct), format!("{} / {}", fmt_bytes(d.ram_used), fmt_bytes(d.ram_total)), Some((d.ram_pct as f32 / 100.0, ram_c)), "b_ram");
                if let Some(k) = disk {
                    let used = 1.0 - k.free as f32 / k.total.max(1) as f32;
                    let c = if used > 0.9 { pal.bad } else if used > 0.8 { pal.warn } else { pal.accent };
                    let letter = k.mount.trim_end_matches('\\').trim_end_matches(':').to_string();
                    col(ui, &format!("{} {letter}", tr("Disque", "Drive")), fmt_bytes(k.free), format!("{} · {}", tr("libres", "free"), fmt_bytes(k.total)), Some((used, c)), "b_disk");
                }
                col(ui, tr("Au démarrage", "At startup"), format!("{}", d.startup_count), tr("programmes lancés", "programs launched").into(), None, "b_start");
            });
        });

        ui.add_space(34.0);

        // ── Ce qui ralentit le PC
        let issues: Vec<_> = d.findings.iter().filter(|f| f.sev != Sev::Ok).cloned().collect();
        stagger(ui, since, 3, |ui| {
            overline(ui, if issues.is_empty() { tr("Rien à signaler", "All clear") } else { tr("Ce qui le ralentit", "What's slowing it down") });
            ui.add_space(8.0);
            panel(ui, |ui| {
                if issues.is_empty() {
                    ui.label(body(tr("Tout est en ordre.", "Everything looks good.")));
                }
                for (k, f) in issues.iter().enumerate() {
                    if k > 0 {
                        ui.add_space(12.0);
                        rule(ui);
                        ui.add_space(12.0);
                    }
                    let (label, color) = severity(f.sev);
                    hover_row(ui, |ui| ui.horizontal(|ui| {
                        ui.allocate_ui(vec2(112.0, 22.0), |ui| tag(ui, label, color));
                        let right = if f.goto.is_some() { 120.0 } else { 0.0 };
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - right);
                            ui.add(egui::Label::new(strong(&f.title)).wrap());
                            if let Some(fx) = &f.fix {
                                ui.add(egui::Label::new(muted(fx)).wrap());
                            }
                        });
                        if let Some(g) = f.goto {
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                let verb = match g {
                                    Goto::Clean => tr("Nettoyer", "Clean up"),
                                    Goto::Optimize => tr("Régler", "Tune"),
                                    Goto::Startup => tr("Alléger", "Trim"),
                                    Goto::Repair => tr("Réparer", "Repair"),
                                };
                                if link(ui, verb).clicked() {
                                    app.go(g.into(), now);
                                }
                            });
                        }
                    }));
                }
            });
        });

        ui.add_space(34.0);

        // ── Programmes gourmands
        stagger(ui, since, 4, |ui| {
            overline(ui, tr("Ce qui occupe la mémoire en ce moment", "What's using memory right now"));
            ui.add_space(10.0);
            let max = d.top_mem.first().map(|x| x.1).unwrap_or(1).max(1);
            for (i, (name, mem, cnt)) in d.top_mem.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (name_rect, _) = ui.allocate_exact_size(vec2(230.0, 22.0), Sense::hover());
                    let g = ui.painter().layout_no_wrap(name.clone(), FontId::new(14.5, egui::FontFamily::Proportional), pal.text);
                    let gw = g.size().x;
                    ui.painter().galley(egui::pos2(name_rect.min.x, name_rect.center().y - g.size().y / 2.0), g, pal.text);
                    if *cnt > 1 {
                        ui.painter().text(egui::pos2(name_rect.min.x + gw + 6.0, name_rect.center().y), egui::Align2::LEFT_CENTER, format!("×{cnt}"), FontId::new(12.0, num()), pal.muted);
                    }
                    let w = ui.available_width() - 100.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                    let f = ui.ctx().animate_value_with_time(egui::Id::new(("mem", i)), *mem as f32 / max as f32, 0.9);
                    let bar = egui::Rect::from_min_size(egui::pos2(rect.min.x, rect.center().y - 1.5), vec2(rect.width() * f, 3.0));
                    ui.painter().rect_filled(bar, egui::CornerRadius::same(1), if i == 0 { pal.clay } else { pal.faint });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(figure(fmt_bytes(*mem), 15.0));
                    });
                });
            }
            ui.add_space(14.0);
            ui.label(RichText::new(format!("{}  ·  {}", d.os, d.cpu_name)).size(12.0).color(pal.muted));
        });
        ui.add_space(40.0);
    });
}
