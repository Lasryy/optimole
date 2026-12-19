//! Vue d'ensemble : état du PC, chiffres clés, ce qui le ralentit.

use eframe::egui::{self, vec2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke};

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

/// Note de santé : carte compacte, chiffre qui défile, mot d'état et barre.
fn health_card(ui: &mut egui::Ui, score: Option<u32>, width: f32) {
    let pal = p();
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.set_width(width - 36.0);
            ui.with_layout(Layout::top_down(egui::Align::Min), |ui| {
                overline(ui, tr("État de santé", "Health"));
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (txt, col) = match score {
                        Some(s) => {
                            let v = if reduced_motion() { s as f32 } else { ui.ctx().animate_value_with_time(egui::Id::new("score_num"), s as f32, 1.0) };
                            (format!("{}", v.round() as u32), score_color(s))
                        }
                        None => ("—".to_string(), pal.faint),
                    };
                    ui.label(RichText::new(txt).font(FontId::new(38.0, display())).color(col));
                    ui.vertical(|ui| {
                        ui.add_space(19.0);
                        ui.label(RichText::new("/100").font(FontId::new(14.0, num())).color(pal.muted));
                    });
                    if let Some(s) = score {
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            let word = match s {
                                85..=100 => tr("Très bon", "Great"),
                                70..=84 => tr("Bon", "Good"),
                                50..=69 => tr("Moyen", "Fair"),
                                _ => tr("À soigner", "Needs care"),
                            };
                            tag(ui, word, score_color(s));
                        });
                    }
                });
                ui.add_space(6.0);
                match score {
                    Some(s) => usage_bar(ui, s as f32 / 100.0, score_color(s), egui::Id::new("score-bar")),
                    None => progress_bar(ui, None, "score-wait"),
                }
            });
        });
}

/// Libellé de sévérité : icône + couleur + mot (la couleur seule ne suffit pas).
fn severity(sev: Sev) -> (char, Color32, &'static str) {
    let pal = p();
    match sev {
        Sev::Bad => (I_ERROR, pal.bad, tr("Urgent", "Urgent")),
        Sev::Warn => (I_WARN, pal.warn, tr("À surveiller", "Worth a look")),
        _ => (I_INFO, pal.muted, tr("Conseil", "Tip")),
    }
}

/// Colonne de mesure en direct : icône + libellé, valeur, détail, puis courbe ou barre.
fn live_col(ui: &mut egui::Ui, w: f32, ic: char, label: &str, value: String, sub: String, add: impl FnOnce(&mut egui::Ui)) {
    let pal = p();
    ui.vertical(|ui| {
        ui.set_width(w);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            icon(ui, ic, 13.0, pal.muted);
            ui.label(RichText::new(label).font(FontId::new(13.0, semibold())).color(pal.muted));
        });
        ui.add_space(2.0);
        ui.label(RichText::new(value).font(FontId::new(24.0, display())).color(pal.text));
        ui.add(egui::Label::new(RichText::new(sub).size(12.5).color(pal.muted)).truncate());
        ui.add_space(8.0);
        add(ui);
    });
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let since = app.page_since;
    let pal = p();
    let ctx = ui.ctx().clone();
    let m = app.live.get();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let analysing = app.diag.is_none();
        let score = app.diag.as_ref().map(|d| d.score);

        // ── État du PC et actions ; note de santé à droite
        stagger(ui, since, 0, |ui| {
            ui.add_space(4.0);
            overline(ui, tr("Vue d'ensemble", "Overview"));
            ui.add_space(2.0);
            ui.horizontal_top(|ui| {
                let right_w = 236.0;
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - right_w - 32.0).max(320.0));
                    let (h, s) = match (analysing, &app.diag) {
                        (true, _) => (
                            tr("OptiMole examine votre PC…", "OptiMole is checking your PC…"),
                            tr("Processeur, mémoire, disques, démarrage. Rien n'est modifié.", "CPU, memory, drives, startup. Nothing is changed."),
                        ),
                        (false, Some(d)) => headline(d.score),
                        (false, None) => (tr("Analyse indisponible.", "Check unavailable."), tr("Relancez l'analyse.", "Run the check again.")),
                    };
                    ui.add(egui::Label::new(RichText::new(h).font(FontId::new(28.0, display())).color(pal.text)).wrap());
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(s).size(14.0).color(pal.muted)).wrap());
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if primary_big(ui, tr("Optimiser en 1 clic", "One-click optimise"), !analysing).clicked() {
                            app.oneclick = Default::default();
                            app.go(Page::OneClick, now);
                        }
                        ui.add_space(2.0);
                        let checking = app.diag_job.is_some();
                        if secondary_big(ui, tr("Analyser à nouveau", "Check again"), !checking).clicked() {
                            app.start_diag(&ctx);
                        }
                        if checking && !analysing {
                            ui.add_space(6.0);
                            ui.label(muted(tr("Mise à jour…", "Updating…")));
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| health_card(ui, score, right_w));
            });
        });

        ui.add_space(30.0);

        // ── Mesures en direct (relevé chaque seconde en arrière-plan)
        stagger(ui, since, 1, |ui| {
            ui.horizontal(|ui| {
                heading(ui, tr("En direct", "Live"));
                // point qui respire doucement : les chiffres bougent vraiment
                let t = ui.input(|i| i.time) as f32;
                let a = if reduced_motion() { 1.0 } else { 0.35 + 0.65 * (t * 1.8).sin().abs() };
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 20.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 3.5, alpha(pal.good, a));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            });
            ui.add_space(8.0);
            panel(ui, |ui| {
                let gap = 33.0;
                let col_w = ((ui.available_width() - 3.0 * gap) / 4.0).max(120.0);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let sep = |ui: &mut egui::Ui| {
                        let r = ui.available_rect_before_wrap();
                        let (s, _) = ui.allocate_exact_size(vec2(gap, 96.0), Sense::hover());
                        ui.painter().vline(s.center().x, r.top()..=r.top() + 96.0, Stroke::new(1.0, pal.line));
                    };
                    let cpu_c = if m.cpu > 85.0 { pal.bad } else if m.cpu > 60.0 { pal.warn } else { pal.accent };
                    let cpu_hist: Vec<f32> = m.cpu_hist.iter().copied().collect();
                    live_col(ui, col_w, I_CHIP, tr("Processeur", "Processor"), format!("{:.0} %", m.cpu), trf("{0} threads", "{0} threads", &[&m.threads]), |ui| {
                        history_chart(ui, &cpu_hist, 100.0, cpu_c, 30.0)
                    });
                    sep(ui);
                    let ram = m.ram_frac();
                    let ram_c = if ram > 0.88 { pal.bad } else if ram > 0.75 { pal.warn } else { pal.accent };
                    let ram_hist: Vec<f32> = m.ram_hist.iter().copied().collect();
                    live_col(
                        ui,
                        col_w,
                        I_MEMORY,
                        tr("Mémoire", "Memory"),
                        format!("{:.0} %", ram * 100.0),
                        trf("{0} sur {1}", "{0} of {1}", &[&fmt_bytes(m.ram_used), &fmt_bytes(m.ram_total)]),
                        |ui| history_chart(ui, &ram_hist, 1.0, ram_c, 30.0),
                    );
                    sep(ui);
                    if let Some(d) = m.drives.first().cloned() {
                        let used = d.used_frac();
                        let c = if used > 0.9 { pal.bad } else if used > 0.8 { pal.warn } else { pal.accent };
                        let others: Vec<String> = m.drives.iter().skip(1).map(|o| format!("{} {}", o.letter, fmt_bytes(o.free))).collect();
                        let sub = if others.is_empty() {
                            trf("libres sur {0}", "free of {0}", &[&fmt_bytes(d.total)])
                        } else {
                            format!("{} · {}", trf("libres sur {0}", "free of {0}", &[&fmt_bytes(d.total)]), others.join(" · "))
                        };
                        let io = format!("↓ {}/s  ↑ {}/s", fmt_bytes(d.read), fmt_bytes(d.write));
                        live_col(ui, col_w, I_DRIVE, &trf("Disque {0}", "Drive {0}", &[&d.letter]), fmt_bytes(d.free), sub, |ui| {
                            usage_bar(ui, used, c, egui::Id::new("b_disk"));
                            ui.add_space(6.0);
                            ui.label(RichText::new(io).font(FontId::new(12.0, num())).color(pal.muted));
                        });
                        sep(ui);
                    }
                    let net_hist: Vec<f32> = m.net_hist.iter().map(|v| *v as f32).collect();
                    let net_max = net_hist.iter().copied().fold(64.0 * 1024.0, f32::max);
                    live_col(
                        ui,
                        col_w,
                        I_NET,
                        tr("Réseau", "Network"),
                        format!("{}/s", fmt_bytes(m.down)),
                        trf("réception · envoi {0}/s", "download · upload {0}/s", &[&fmt_bytes(m.up)]),
                        |ui| history_chart(ui, &net_hist, net_max, pal.accent, 30.0),
                    );
                });
            });
        });

        ui.add_space(30.0);

        // ── Ce qui ralentit le PC (dès que l'analyse est prête)
        stagger(ui, since, 2, |ui| {
            let Some(d) = app.diag.clone() else {
                heading(ui, tr("Analyse en cours", "Checking"));
                ui.add_space(8.0);
                skeleton(ui, 3);
                return;
            };
            let issues: Vec<_> = d.findings.iter().filter(|f| f.sev != Sev::Ok).cloned().collect();
            heading(ui, if issues.is_empty() { tr("Rien à signaler", "All clear") } else { tr("Ce qui le ralentit", "What's slowing it down") });
            ui.add_space(8.0);
            if issues.is_empty() {
                row_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                        paint_icon(ui.painter(), r.center(), I_OK, 16.0, pal.good);
                        ui.label(body(tr("Tout est en ordre.", "Everything looks good.")));
                    });
                });
            }
            for f in &issues {
                let (ic, color, word) = severity(f.sev);
                row_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                        paint_icon(ui.painter(), r.center(), ic, 16.0, color);
                        resp.on_hover_text(word);
                        let right = if f.goto.is_some() { 130.0 } else { 0.0 };
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - right).max(200.0));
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
                                if secondary(ui, verb, true).clicked() {
                                    app.go(g.into(), now);
                                }
                            });
                        }
                    });
                });
            }
        });

        ui.add_space(30.0);

        // ── Programmes gourmands, en direct
        stagger(ui, since, 3, |ui| {
            heading(ui, tr("Ce qui occupe la mémoire en ce moment", "What's using memory right now"));
            ui.add_space(8.0);
            panel(ui, |ui| {
                let max = m.top.first().map(|x| x.1).unwrap_or(1).max(1);
                if m.top.is_empty() {
                    skeleton(ui, 2);
                }
                for (i, (name, mem, cnt, cpu)) in m.top.iter().take(6).enumerate() {
                    if i > 0 {
                        ui.add_space(8.0);
                    }
                    ui.horizontal(|ui| {
                        let (name_rect, _) = ui.allocate_exact_size(vec2(210.0, 22.0), Sense::hover());
                        let g = ui.painter().layout_no_wrap(name.clone(), FontId::new(14.0, egui::FontFamily::Proportional), pal.text);
                        let gw = g.size().x.min(170.0);
                        ui.painter().with_clip_rect(name_rect.shrink2(vec2(0.0, -4.0))).galley(egui::pos2(name_rect.min.x, name_rect.center().y - g.size().y / 2.0), g, pal.text);
                        if *cnt > 1 {
                            ui.painter().text(egui::pos2(name_rect.min.x + gw + 6.0, name_rect.center().y), egui::Align2::LEFT_CENTER, format!("×{cnt}"), FontId::new(12.0, num()), pal.faint);
                        }
                        let w = ui.available_width() - 180.0;
                        let (rect, _) = ui.allocate_exact_size(vec2(w.max(60.0), 22.0), Sense::hover());
                        let f = ui.ctx().animate_value_with_time(egui::Id::new(("mem", name.as_str())), *mem as f32 / max as f32, 0.6);
                        let track = egui::Rect::from_min_size(egui::pos2(rect.min.x, rect.center().y - 3.0), vec2(rect.width(), 6.0));
                        ui.painter().rect_filled(track, CornerRadius::same(3), pal.sunk);
                        ui.painter().rect_filled(egui::Rect::from_min_size(track.min, vec2((track.width() * f).max(6.0), 6.0)), CornerRadius::same(3), if i == 0 { pal.accent } else { alpha(pal.accent, 0.45) });
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(trf("{0} % CPU", "{0} % CPU", &[&format!("{:.0}", cpu)])).font(FontId::new(12.0, num())).color(pal.muted));
                            ui.add_space(6.0);
                            ui.label(figure(fmt_bytes(*mem), 14.0));
                        });
                    });
                }
            });
            ui.add_space(14.0);
            let st = optimole::autocare::stats();
            let mut notes: Vec<String> = Vec::new();
            if st.cleanups > 0 {
                notes.push(trf("Depuis le premier nettoyage : {0} libérés en {1} fois", "Since the first cleanup: {0} freed over {1} runs", &[&fmt_bytes(st.total_freed), &st.cleanups]));
            }
            if let Some((date, freed)) = &st.last_auto {
                notes.push(trf("Dernier entretien automatique : {0} ({1})", "Last automatic care: {0} ({1})", &[date, &fmt_bytes(*freed)]));
            }
            if let Some(d) = &app.diag {
                notes.push(format!("{} · {}", d.os, d.cpu_name));
            }
            for n in notes {
                ui.label(RichText::new(n).size(12.5).color(pal.muted));
            }
        });
        ui.add_space(40.0);
    });
}
