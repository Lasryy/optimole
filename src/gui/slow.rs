//! Page Ralentissements : le détective. Quand le PC a peiné, pourquoi, et quel programme en est la cause.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Shape, Stroke};

use super::live::{self, Snapshot};
use super::pulse::{area, dotted_hline, mem_color, smooth};
use super::w::*;
use super::{pl, App, Page};
use optimole::i18n::{tr, trf};
use optimole::lagwatch::{self, Event, Kind as Lag, Minute};
use optimole::ui::fmt_bytes;

fn kind_style(k: Lag) -> (char, Color32) {
    let pal = p();
    match k {
        Lag::Cpu => (I_WARN, pal.warn),
        Lag::Memory => (I_ERROR, pal.bad),
        Lag::Disk => (I_DRIVE, pal.muted),
        Lag::Leak => (I_PULSE, pal.warn),
    }
}

fn peak_text(e: &Event) -> String {
    match e.kind {
        Lag::Cpu | Lag::Memory => format!("{:.0} %", e.peak),
        Lag::Disk => format!("{}/s", fmt_bytes(e.peak as u64)),
        Lag::Leak => format!("+{}", fmt_bytes(e.peak as u64)),
    }
}

/// « Mises à jour du système (TiWorker) », ou le nom du programme s'il n'est pas connu.
pub(super) fn culprit_label(c: &str) -> String {
    match lagwatch::explain(c) {
        Some(w) => format!("{} ({c})", w.who),
        None => c.to_string(),
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, now: f64) {
    let pal = p();
    let since = app.page_since;
    let m = app.live.get();
    let t = live::unix_now();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        super::page_header(
            ui,
            tr("Ralentissements", "Slowdowns"),
            tr("Ce qui fait ramer votre PC", "What makes your PC lag"),
            tr(
                "Tant qu'OptiMole est ouvert, même réduit, il surveille en silence. Quand le PC peine, il note quand, pourquoi et quel programme en est la cause.",
                "While OptiMole is open, even minimised, it quietly keeps watch. When the PC struggles, it notes when, why and which program caused it.",
            ),
        );

        // ── Maintenant
        stagger(ui, since, 0, |ui| now_card(ui, &m, t, now));
        ui.add_space(28.0);

        // ── Courbe des dernières heures
        stagger(ui, since, 1, |ui| {
            heading(ui, tr("Depuis l'ouverture d'OptiMole", "Since OptiMole opened"));
            ui.add_space(8.0);
            panel(ui, |ui| timeline(ui, &m.timeline, &m.slow, t, since));
        });
        ui.add_space(28.0);

        let events: Vec<&Event> = m.slow.iter().rev().collect();

        // ── Coupables qui reviennent
        let rec = lagwatch::recurring(&m.slow);
        if !rec.is_empty() {
            stagger(ui, since, 2, |ui| {
                heading(ui, tr("Ceux qui reviennent", "Repeat offenders"));
                ui.add_space(2.0);
                ui.label(muted(tr("Sur les 7 derniers jours.", "Over the last 7 days.")));
                ui.add_space(8.0);
                for (c, n, secs) in rec.iter().take(3) {
                    row_card(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 150.0).max(200.0));
                                ui.add(egui::Label::new(strong(culprit_label(c))).wrap());
                                if let Some(w) = lagwatch::explain(c) {
                                    ui.add(egui::Label::new(muted(w.advice)).wrap());
                                }
                            });
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.vertical(|ui| {
                                    ui.with_layout(Layout::top_down(egui::Align::Max), |ui| {
                                        ui.label(figure(pl(*n, "fois", "fois", "time", "times"), 15.0));
                                        ui.label(RichText::new(trf("{0} au total", "{0} in total", &[&lagwatch::duration(*secs)])).size(12.0).color(pal.muted));
                                    });
                                });
                            });
                        });
                    });
                }
            });
            ui.add_space(28.0);
        }

        // ── Journal
        stagger(ui, since, 3, |ui| {
            heading(ui, tr("Derniers ralentissements", "Recent slowdowns"));
            ui.add_space(8.0);
            if events.is_empty() {
                row_card(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                        paint_icon(ui.painter(), r.center(), I_OK, 16.0, pal.good);
                        ui.vertical(|ui| {
                            ui.label(strong(tr("Aucun ralentissement repéré", "No slowdown spotted")));
                            ui.add(egui::Label::new(muted(tr(
                                "Chaque fois que le processeur, la mémoire ou le disque saturent, le moment et le responsable apparaîtront ici.",
                                "Whenever the processor, memory or disk max out, the moment and the culprit will show up here.",
                            )))
                            .wrap());
                        });
                    });
                });
            }
            for e in events.iter().take(25) {
                if event_row(ui, e, t) {
                    app.go(Page::Game, now);
                }
            }
        });
        ui.add_space(40.0);
    });
}

/// État en ce moment : fluide, ou ralentissement en cours (avec le suspect).
fn now_card(ui: &mut egui::Ui, m: &Snapshot, t: i64, now: f64) {
    let pal = p();
    panel(ui, |ui| {
        ui.horizontal(|ui| {
            let busy = m.slow_now.first();
            let color = match busy {
                Some((k, _)) => kind_style(*k).1,
                None => pal.good,
            };
            // pastille : elle respire pendant un ralentissement
            let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
            if busy.is_some() && !reduced_motion() {
                let ph = (now.fract()) as f32;
                ui.painter().circle_stroke(r.center(), 5.0 + 9.0 * ph, Stroke::new(1.5, alpha(color, 0.6 * (1.0 - ph))));
                super::motion::request_frame(ui.ctx());
            }
            ui.painter().circle_filled(r.center(), 5.0, color);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                let (h, sub) = match busy {
                    Some((k, c)) => (
                        trf("{0} en ce moment", "{0} right now", &[&lagwatch::kind_title(*k)]),
                        match c {
                            Some(c) => trf("Suspect : {0}", "Suspect: {0}", &[&culprit_label(c)]),
                            None => tr("Recherche du responsable…", "Looking for the culprit…").to_string(),
                        },
                    ),
                    None => (
                        tr("Tout est fluide en ce moment", "Everything is smooth right now").to_string(),
                        if m.watch_since > 0 {
                            trf("Surveillance depuis : {0}", "Watching since: {0}", &[&lagwatch::when(m.watch_since, t)])
                        } else {
                            String::new()
                        },
                    ),
                };
                ui.label(RichText::new(h).font(FontId::new(20.0, display())).color(pal.text));
                ui.label(muted(sub));
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let today = m.slow.iter().filter(|e| t - e.end < 86_400).count();
                ui.vertical(|ui| {
                    ui.with_layout(Layout::top_down(egui::Align::Max), |ui| {
                        ui.label(figure(today.to_string(), 26.0));
                        ui.label(RichText::new(tr("sur 24 h", "in 24 h")).size(12.0).color(pal.muted));
                    });
                });
            });
        });
    });
}

/// Une ligne du journal. Renvoie vrai si l'utilisateur veut lancer une session de jeu.
fn event_row(ui: &mut egui::Ui, e: &Event, t: i64) -> bool {
    let pal = p();
    let (ic, color) = kind_style(e.kind);
    let why = e.culprit.as_deref().and_then(lagwatch::explain);
    // la session de jeu ne sert que contre un programme qu'elle peut mettre en pause
    let pausable = matches!(e.kind, Lag::Cpu | Lag::Memory) && e.culprit.is_some() && why.as_ref().is_none_or(|w| w.pausable);
    let mut go = false;
    row_card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(1.0);
                let (r, _) = ui.allocate_exact_size(vec2(28.0, 22.0), Sense::hover());
                paint_icon(ui.painter(), r.center(), ic, 16.0, color);
            });
            let right = if pausable { 250.0 } else { 110.0 };
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - right).max(220.0));
                ui.horizontal_wrapped(|ui| {
                    ui.label(strong(lagwatch::kind_title(e.kind)));
                    if let Some(c) = &e.culprit {
                        ui.label(RichText::new("·").color(pal.faint));
                        ui.label(RichText::new(culprit_label(c)).size(14.0).color(pal.text));
                    }
                });
                let span = if e.kind == Lag::Leak {
                    trf("en {0}", "over {0}", &[&lagwatch::duration(e.secs())])
                } else {
                    trf("pendant {0}", "for {0}", &[&lagwatch::duration(e.secs())])
                };
                ui.label(RichText::new(format!("{} · {span}", lagwatch::when(e.start, t))).font(FontId::new(12.5, num())).color(pal.muted));
                ui.add_space(3.0);
                let advice = why.as_ref().map(|w| w.advice).unwrap_or_else(|| lagwatch::kind_advice(e.kind));
                ui.add(egui::Label::new(RichText::new(advice).size(13.0).color(pal.muted)).wrap());
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                if pausable && secondary(ui, tr("Session de jeu", "Game session"), true).on_hover_text(tr("Mettre ce genre d'appli en pause pendant que vous jouez", "Pause apps like this while you play")).clicked() {
                    go = true;
                }
                ui.add_space(8.0);
                ui.label(figure(peak_text(e), 15.0)).on_hover_text(tr("Valeur la plus haute", "Highest value"));
            });
        });
    });
    go
}

/// Courbe du processeur et de la mémoire (une valeur par minute), ralentissements surlignés.
fn timeline(ui: &mut egui::Ui, minutes: &[Minute], events: &[Event], t: i64, since: f64) {
    let pal = p();
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 190.0), Sense::hover());
    let painter = ui.painter_at(rect.expand(4.0));
    let chart = Rect::from_min_max(pos2(rect.min.x, rect.min.y + 28.0), pos2(rect.max.x - 44.0, rect.max.y - 20.0));

    // légende
    let mut x = rect.min.x;
    for (label, c) in [(tr("Processeur", "Processor"), pal.accent), (tr("Mémoire", "Memory"), mem_color()), (tr("Ralentissement", "Slowdown"), pal.warn)] {
        painter.circle_filled(pos2(x + 4.0, rect.min.y + 8.0), 4.0, c);
        let g = painter.layout_no_wrap(label.to_string(), FontId::new(12.0, egui::FontFamily::Proportional), pal.muted);
        let gw = g.size().x;
        painter.galley(pos2(x + 14.0, rect.min.y + 8.0 - g.size().y / 2.0), g, pal.muted);
        x += gw + 32.0;
    }

    let faint = alpha(pal.faint, 0.55);
    for (k, pct) in [(0, "100 %"), (1, "50 %"), (2, "0 %")] {
        let y = chart.min.y + chart.height() * k as f32 / 2.0;
        dotted_hline(&painter, y, chart.min.x, chart.max.x, faint);
        painter.text(pos2(chart.max.x + 10.0, y), Align2::LEFT_CENTER, pct, FontId::new(11.0, num()), pal.faint);
    }

    // fenêtre : depuis la première minute (30 min au moins, 24 h au plus)
    let first = minutes.first().map(|m| m.t).unwrap_or(t);
    let window = (t - first).clamp(1800, 86_400);
    let t0 = t - window;
    let xof = |at: i64| chart.min.x + chart.width() * ((at - t0) as f32 / window as f32).clamp(0.0, 1.0);

    // graduations horaires
    let step = match window {
        w if w <= 3600 => 600,
        w if w <= 2 * 3600 => 900,
        w if w <= 8 * 3600 => 3600,
        _ => 3 * 3600,
    };
    let local = |at: i64| {
        use chrono::TimeZone;
        chrono::Local.timestamp_opt(at, 0).single().map(|d| d.format("%H:%M").to_string()).unwrap_or_default()
    };
    let offset = chrono::Local::now().offset().local_minus_utc() as i64;
    let mut g = ((t0 + offset) / step + 1) * step - offset;
    while g < t - step / 3 {
        painter.text(pos2(xof(g), chart.max.y + 6.0), Align2::CENTER_TOP, local(g), FontId::new(11.0, num()), pal.faint);
        g += step;
    }
    painter.text(pos2(chart.max.x, chart.max.y + 6.0), Align2::RIGHT_TOP, tr("maintenant", "now"), FontId::new(11.0, num()), pal.faint);

    // ralentissements : bandes verticales
    let mut bands: Vec<(Rect, &Event)> = Vec::new();
    for e in events.iter().filter(|e| e.end >= t0 && e.kind != Lag::Leak) {
        let (x0, x1) = (xof(e.start), xof(e.end));
        let r = Rect::from_min_max(pos2(x0.min(x1 - 3.0), chart.min.y), pos2(x1.max(x0 + 3.0), chart.max.y));
        let c = kind_style(e.kind).1;
        painter.rect_filled(r, CornerRadius::same(2), alpha(c, if is_dark() { 0.16 } else { 0.12 }));
        painter.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 2.5)), CornerRadius::same(1), c);
        bands.push((r, e));
    }

    // courbes, coupées là où OptiMole était fermé
    let reveal = super::motion::spring_from(ui.ctx(), egui::Id::new(("slow-reveal", since.to_bits())), 0.0, 1.0, 40.0, 1.0);
    let clip = painter.with_clip_rect(Rect::from_min_max(chart.min - vec2(0.0, 8.0), pos2(chart.min.x + (chart.width() + 12.0) * reveal, chart.max.y + 1.0)));
    let mut runs: Vec<&[Minute]> = Vec::new();
    let mut start = 0;
    for i in 1..=minutes.len() {
        if i == minutes.len() || minutes[i].t - minutes[i - 1].t > 180 {
            runs.push(&minutes[start..i]);
            start = i;
        }
    }
    for run in runs.iter().filter(|r| r.len() > 1) {
        let y = |v: f32| chart.max.y - v.clamp(0.0, 1.0) * chart.height();
        let ram: Vec<_> = run.iter().map(|m| pos2(xof(m.t + 30), y(m.ram))).collect();
        clip.add(Shape::line(smooth(&ram), Stroke::new(1.5, mem_color())));
        let cpu = smooth(&run.iter().map(|m| pos2(xof(m.t + 30), y(m.cpu / 100.0))).collect::<Vec<_>>());
        area(&clip, &cpu, chart.max.y, pal.accent);
        clip.add(Shape::line(cpu, Stroke::new(2.0, pal.accent)));
    }
    if minutes.len() < 2 {
        painter.text(chart.center(), Align2::CENTER_CENTER, tr("La courbe se remplit minute après minute.", "The chart fills in minute by minute."), FontId::new(13.0, egui::FontFamily::Proportional), pal.muted);
    }

    // survol : valeurs de la minute, ou le ralentissement survolé
    let pointer = ui.input(|i| i.pointer.hover_pos());
    if let Some(pp) = pointer.filter(|pp| chart.contains(*pp) && ui.is_rect_visible(chart)) {
        let at = t0 + ((pp.x - chart.min.x) / chart.width() * window as f32) as i64;
        let text = if let Some((_, e)) = bands.iter().find(|(r, _)| r.contains(pp)) {
            match e.culprit.as_deref() {
                Some(c) => format!("{} · {} · {}", local(e.start), lagwatch::kind_title(e.kind), culprit_label(c)),
                None => format!("{} · {}", local(e.start), lagwatch::kind_title(e.kind)),
            }
        } else if let Some(m) = minutes.iter().min_by_key(|m| (m.t + 30 - at).abs()).filter(|m| (m.t + 30 - at).abs() < 120) {
            format!("{}   ·   {} {:.0} %   ·   {} {:.0} %", local(m.t), tr("Processeur", "Processor"), m.cpu, tr("Mémoire", "Memory"), m.ram * 100.0)
        } else {
            return;
        };
        painter.vline(pp.x, chart.y_range(), Stroke::new(1.0, alpha(pal.text, 0.25)));
        let g = painter.layout_no_wrap(text, FontId::new(12.0, num()), pal.text);
        let w = g.size().x + 20.0;
        let bx = (pp.x + 12.0).min(chart.max.x - w).max(chart.min.x);
        let tip = Rect::from_min_size(pos2(bx, chart.min.y - 4.0), vec2(w, 26.0));
        painter.add(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(if is_dark() { 80 } else { 24 }) }.as_shape(tip, CornerRadius::same(6)));
        painter.rect(tip, CornerRadius::same(6), pal.surface, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        painter.galley(tip.min + vec2(10.0, 13.0 - g.size().y / 2.0), g, pal.text);
    }
}
