//! Vue d'ensemble : état du PC, chiffres clés, ce qui le ralentit.

use eframe::egui::{self, vec2, Color32, FontId, Layout, RichText, Sense, Stroke};

use super::w::*;
use super::{App, Page};
use optimole::diagnose::{Goto, Sev};
use optimole::i18n::{tr, trf};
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
        let analysing = app.diag.is_none();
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

        let m = app.live.get();
        ui.add_space(26.0);

        // ── Chiffres clés en direct (mis à jour toutes les 1,5 s), séparés par des filets
        stagger(ui, since, 2, |ui| {
            ui.horizontal(|ui| {
                overline(ui, tr("En direct", "Live"));
                // point qui respire doucement : les chiffres bougent vraiment
                let t = ui.input(|i| i.time) as f32;
                let a = if reduced_motion() { 1.0 } else { 0.45 + 0.55 * (t * 2.0).sin().abs() };
                let (r, _) = ui.allocate_exact_size(vec2(8.0, 14.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.0, alpha(pal.good, a));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(120));
            });
            ui.add_space(6.0);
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
                let cpu_c = if m.cpu > 80.0 { pal.bad } else if m.cpu > 50.0 { pal.warn } else { pal.accent };
                col(ui, tr("Processeur", "CPU"), format!("{:.0} %", m.cpu), format!("{} threads", m.threads), Some((m.cpu / 100.0, cpu_c)), "b_cpu");
                let ram_pct = m.ram_used as f32 / m.ram_total.max(1) as f32;
                let ram_c = if ram_pct > 0.85 { pal.bad } else if ram_pct > 0.7 { pal.warn } else { pal.accent };
                col(ui, tr("Mémoire", "Memory"), format!("{:.0} %", ram_pct * 100.0), format!("{} / {}", fmt_bytes(m.ram_used), fmt_bytes(m.ram_total)), Some((ram_pct, ram_c)), "b_ram");
                if let Some(dr) = m.drives.first().cloned() {
                    let (letter, free, total) = (dr.letter.trim_end_matches(':').to_string(), dr.free, dr.total);
                    let used = dr.used_frac();
                    let c = if used > 0.9 { pal.bad } else if used > 0.8 { pal.warn } else { pal.accent };
                    let others: Vec<String> = m.drives.iter().skip(1).map(|d| format!("{} {}", d.letter.trim_end_matches(':'), fmt_bytes(d.free))).collect();
                    let sub = if others.is_empty() {
                        format!("{} · {}", tr("libres", "free"), fmt_bytes(total))
                    } else {
                        format!("{} · {}", tr("libres", "free"), others.join(" · "))
                    };
                    col(ui, &format!("{} {letter}", tr("Disque", "Drive")), fmt_bytes(free), sub, Some((used, c)), "b_disk");
                }
                col(
                    ui,
                    tr("Réseau", "Network"),
                    format!("{}/s", fmt_bytes(m.down)),
                    trf("↓ réception · ↑ {0}/s", "↓ download · ↑ {0}/s", &[&fmt_bytes(m.up)]),
                    None,
                    "b_net",
                );
            });
        });

        ui.add_space(34.0);

        // ── Ce qui ralentit le PC (dès que l'analyse est prête)
        stagger(ui, since, 3, |ui| {
            let Some(d) = app.diag.clone().filter(|_| !analysing) else {
                overline(ui, tr("Analyse en cours", "Checking"));
                ui.add_space(8.0);
                skeleton(ui, 3);
                return;
            };
            let issues: Vec<_> = d.findings.iter().filter(|f| f.sev != Sev::Ok).cloned().collect();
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

        // ── Programmes gourmands, en direct
        stagger(ui, since, 4, |ui| {
            overline(ui, tr("Ce qui occupe la mémoire en ce moment", "What's using memory right now"));
            ui.add_space(10.0);
            let max = m.top.first().map(|x| x.1).unwrap_or(1).max(1);
            for (i, (name, mem, cnt, cpu)) in m.top.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (name_rect, _) = ui.allocate_exact_size(vec2(230.0, 22.0), Sense::hover());
                    let g = ui.painter().layout_no_wrap(name.clone(), FontId::new(14.5, egui::FontFamily::Proportional), pal.text);
                    let gw = g.size().x;
                    ui.painter().galley(egui::pos2(name_rect.min.x, name_rect.center().y - g.size().y / 2.0), g, pal.text);
                    if *cnt > 1 {
                        ui.painter().text(egui::pos2(name_rect.min.x + gw + 6.0, name_rect.center().y), egui::Align2::LEFT_CENTER, format!("×{cnt}"), FontId::new(12.0, num()), pal.muted);
                    }
                    let w = ui.available_width() - 170.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(w, 22.0), Sense::hover());
                    let f = ui.ctx().animate_value_with_time(egui::Id::new(("mem", name.as_str())), *mem as f32 / max as f32, 0.6);
                    let bar = egui::Rect::from_min_size(egui::pos2(rect.min.x, rect.center().y - 1.5), vec2(rect.width() * f, 3.0));
                    ui.painter().rect_filled(bar, egui::CornerRadius::same(1), if i == 0 { pal.clay } else { pal.faint });
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(figure(fmt_bytes(*mem), 15.0));
                        ui.label(RichText::new(format!("{:.0} %", cpu)).font(FontId::new(12.5, num())).color(pal.muted));
                    });
                });
            }
            ui.add_space(16.0);
            let st = optimole::autocare::stats();
            if st.cleanups > 0 {
                ui.label(RichText::new(trf(
                    "Depuis le premier nettoyage : {0} libérés en {1} fois",
                    "Since the first cleanup: {0} freed over {1} runs",
                    &[&fmt_bytes(st.total_freed), &st.cleanups],
                ))
                .size(13.0)
                .color(pal.muted));
            }
            if let Some((date, freed)) = &st.last_auto {
                ui.label(RichText::new(trf("Dernier entretien automatique : {0} ({1})", "Last automatic care: {0} ({1})", &[date, &fmt_bytes(*freed)])).size(13.0).color(pal.muted));
            }
            if let Some(d) = &app.diag {
                ui.label(RichText::new(format!("{}  ·  {}", d.os, d.cpu_name)).size(12.0).color(pal.muted));
            }
        });
        ui.add_space(40.0);
    });
}
