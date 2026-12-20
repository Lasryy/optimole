//! Moniteur en direct de la vue d'ensemble : quatre mesures à chiffres roulants, puis la courbe des
//! 60 dernières secondes qui défile en continu (processeur en émeraude, mémoire en gris-vert),
//! un point qui bat à chaque nouveau relevé, les valeurs exactes au survol.

use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, Ui};

use super::live::{Snapshot, HISTORY};
use super::motion::{animating, paint_rolling, request_frame, spring_from};
use super::w::*;
use optimole::i18n::{tr, trf};
use optimole::ui::fmt_bytes;

/// Mesure cliquée.
pub enum Hit {
    Game,
    Disk,
}

pub(super) fn mem_color() -> Color32 {
    if is_dark() {
        Color32::from_rgb(0x93, 0xA6, 0x9C)
    } else {
        Color32::from_rgb(0x74, 0x88, 0x7E)
    }
}

/// Courbe lisse (Catmull-Rom) passant par tous les points.
pub(super) fn smooth(pts: &[Pos2]) -> Vec<Pos2> {
    let seg = 6;
    let mut out = Vec::with_capacity(pts.len() * seg + 1);
    for i in 0..pts.len().saturating_sub(1) {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let (p1, p2) = (pts[i], pts[i + 1]);
        let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[i + 1] };
        for s in 0..seg {
            let t = s as f32 / seg as f32;
            let (t2, t3) = (t * t, t * t * t);
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            // la courbe ne doit jamais sortir de la zone (pas de dépassement sous 0 %)
            out.push(pos2(f(p0.x, p1.x, p2.x, p3.x), f(p0.y, p1.y, p2.y, p3.y).clamp(p1.y.min(p2.y) - 6.0, p1.y.max(p2.y) + 6.0)));
        }
    }
    if let Some(l) = pts.last() {
        out.push(*l);
    }
    out
}

/// Aire sous la courbe : dégradé vertical qui s'efface vers le bas.
pub(super) fn area(painter: &egui::Painter, line: &[Pos2], bottom: f32, color: Color32) {
    let mut mesh = Mesh::default();
    let top = alpha(color, if is_dark() { 0.26 } else { 0.20 });
    let low = alpha(color, 0.0);
    for p in line {
        mesh.colored_vertex(*p, top);
        mesh.colored_vertex(pos2(p.x, bottom), low);
    }
    for i in 0..line.len().saturating_sub(1) as u32 {
        let k = i * 2;
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 3, k + 2);
    }
    painter.add(Shape::mesh(mesh));
}

pub(super) fn dotted_hline(painter: &egui::Painter, y: f32, x0: f32, x1: f32, color: Color32) {
    let mut x = x0;
    while x < x1 {
        painter.circle_filled(pos2(x, y), 0.75, color);
        x += 6.0;
    }
}

/// Une colonne de mesure : libellé (avec pastille de légende), valeur roulante, détail.
#[allow(clippy::too_many_arguments)]
fn stat(ui: &mut Ui, rect: Rect, legend: Option<Color32>, label: &str, value: &str, sub: &str, id: Id, clickable: bool, roll: bool) -> bool {
    let pal = p();
    let resp = ui.interact(rect, id.with("click"), if clickable { Sense::click() } else { Sense::hover() });
    let hov = ui.ctx().animate_bool_with_time(resp.id, clickable && resp.hovered(), 0.15);
    let painter = ui.painter();
    if hov > 0.0 {
        painter.rect_filled(rect.expand2(vec2(10.0, 6.0)), CornerRadius::same(8), alpha(pal.sunk, 0.6 * hov));
    }
    let mut x = rect.min.x;
    if let Some(c) = legend {
        painter.circle_filled(pos2(x + 4.0, rect.min.y + 9.0), 4.0, c);
        x += 14.0;
    }
    painter.text(pos2(x, rect.min.y + 9.0), Align2::LEFT_CENTER, label, FontId::new(13.0, semibold()), pal.muted);
    // chiffres roulants pour les mesures qui varient doucement ; le débit réseau change trop vite pour ça
    let font = FontId::new(30.0, display());
    let r = if roll {
        paint_rolling(ui.ctx(), painter, pos2(rect.min.x, rect.min.y + 22.0), value, font, pal.text, id)
    } else {
        painter.text(pos2(rect.min.x, rect.min.y + 22.0), Align2::LEFT_TOP, value, font, pal.text)
    };
    painter.text(pos2(rect.min.x, r.max.y + 2.0), Align2::LEFT_TOP, sub, FontId::new(12.5, egui::FontFamily::Proportional), pal.muted);
    if clickable {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    } else {
        false
    }
}

pub fn show(ui: &mut Ui, m: &Snapshot, sample_time: f64, since: f64) -> Option<Hit> {
    let pal = p();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let id = Id::new("pulse");
    let height = 296.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect(rect, CornerRadius::same(10), pal.surface, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
    let inner = rect.shrink2(vec2(24.0, 20.0));
    let mut hit = None;

    // ── mesures
    // la dernière colonne laisse la place à l'étiquette « En direct »
    let col_w = (inner.width() - 80.0 - 3.0 * 24.0) / 4.0;
    let col = |k: usize| Rect::from_min_size(pos2(inner.min.x + k as f32 * (col_w + 24.0), inner.min.y), vec2(col_w, 74.0));
    let d0 = m.drives.first().cloned().unwrap_or_default();
    if stat(ui, col(0), Some(pal.accent), tr("Processeur", "Processor"), &format!("{:.0} %", m.cpu), &trf("{0} threads", "{0} threads", &[&m.threads]), id.with("cpu"), true, true) {
        hit = Some(Hit::Game);
    }
    if stat(
        ui,
        col(1),
        Some(mem_color()),
        tr("Mémoire", "Memory"),
        &format!("{:.0} %", m.ram_frac() * 100.0),
        &trf("{0} sur {1}", "{0} of {1}", &[&fmt_bytes(m.ram_used), &fmt_bytes(m.ram_total)]),
        id.with("ram"),
        true,
        true,
    ) {
        hit = Some(Hit::Game);
    }
    if stat(
        ui,
        col(2),
        None,
        &trf("Disque {0}", "Drive {0}", &[&d0.letter]),
        &fmt_bytes(d0.free),
        &trf("libres sur {0}", "free of {0}", &[&fmt_bytes(d0.total)]),
        id.with("disk"),
        true,
        true,
    ) {
        hit = Some(Hit::Disk);
    }
    stat(ui, col(3), None, tr("Réseau", "Network"), &format!("{}/s", fmt_bytes(m.down)), &trf("envoi {0}/s", "upload {0}/s", &[&fmt_bytes(m.up)]), id.with("net"), false, false);
    // barre d'occupation du disque sous sa colonne
    let used = if d0.total > 0 { d0.used_frac() } else { 0.0 };
    let dc = if used > 0.9 { pal.bad } else if used > 0.8 { pal.warn } else { pal.accent };
    let bar = Rect::from_min_size(pos2(col(2).min.x, col(2).max.y + 10.0), vec2(col_w.min(220.0), 5.0));
    let fu = super::motion::spring(&ctx, id.with("disk-bar"), used, 70.0);
    painter.rect_filled(bar, CornerRadius::same(3), pal.sunk);
    painter.rect_filled(Rect::from_min_size(bar.min, vec2((bar.width() * fu).max(5.0), 5.0)), CornerRadius::same(3), dc);
    // activité du disque, discrète, sous la barre
    painter.text(
        pos2(bar.min.x, bar.max.y + 6.0),
        Align2::LEFT_TOP,
        format!("{} {}/s · {} {}/s", tr("lecture", "read"), fmt_bytes(d0.read), tr("écriture", "write"), fmt_bytes(d0.write)),
        FontId::new(11.5, num()),
        pal.faint,
    );

    // ── courbe des 60 dernières secondes
    let chart = Rect::from_min_max(pos2(inner.min.x, inner.min.y + 124.0), pos2(inner.max.x - 44.0, inner.max.y - 18.0));
    let faint = alpha(pal.faint, 0.55);
    for (k, pct) in [(0, "100 %"), (1, "50 %"), (2, "0 %")] {
        let y = chart.min.y + chart.height() * k as f32 / 2.0;
        dotted_hline(&painter, y, chart.min.x, chart.max.x, faint);
        painter.text(pos2(chart.max.x + 10.0, y), Align2::LEFT_CENTER, pct, FontId::new(11.0, num()), pal.faint);
    }
    painter.text(pos2(chart.min.x, chart.max.y + 6.0), Align2::LEFT_TOP, tr("il y a 60 s", "60 s ago"), FontId::new(11.0, num()), pal.faint);
    painter.text(pos2(chart.max.x, chart.max.y + 6.0), Align2::RIGHT_TOP, tr("maintenant", "now"), FontId::new(11.0, num()), pal.faint);

    let step = chart.width() / (HISTORY - 1) as f32;
    // défilement continu entre deux relevés ; figé si la fenêtre est en arrière-plan
    let offset = if animating() { ((now - sample_time) as f32).clamp(0.0, 1.0) } else { 0.0 };
    let series = |vals: &[f32], max: f32| -> Vec<Pos2> {
        let n = vals.len();
        vals.iter()
            .enumerate()
            .map(|(i, v)| pos2(chart.max.x - step * ((n - 1 - i) as f32 + offset), chart.max.y - (v / max).clamp(0.0, 1.0) * chart.height()))
            .collect()
    };
    let cpu: Vec<f32> = m.cpu_hist.iter().copied().collect();
    let ram: Vec<f32> = m.ram_hist.iter().copied().collect();
    // la courbe se dessine de gauche à droite à l'ouverture de la page
    let reveal = spring_from(&ctx, Id::new(("pulse-reveal", since.to_bits())), 0.0, 1.0, 40.0, 1.0);
    let clip = painter.with_clip_rect(Rect::from_min_max(chart.min - vec2(0.0, 8.0), pos2(chart.min.x + (chart.width() + 12.0) * reveal, chart.max.y + 1.0)));
    if ram.len() > 1 {
        clip.add(Shape::line(smooth(&series(&ram, 1.0)), Stroke::new(1.5, mem_color())));
    }
    if cpu.len() > 1 {
        let line = smooth(&series(&cpu, 100.0));
        area(&clip, &line, chart.max.y, pal.accent);
        clip.add(Shape::line(line.clone(), Stroke::new(2.0, pal.accent)));
        // point de tête : il bat à chaque relevé (onde qui s'étend et s'efface)
        if let Some(head) = series(&cpu, 100.0).last().copied() {
            let ph = ((now - sample_time) as f32).clamp(0.0, 1.0);
            if animating() && ph < 0.9 {
                clip.circle_stroke(head, 4.0 + 12.0 * ph, Stroke::new(1.5, alpha(pal.accent, 0.55 * (1.0 - ph / 0.9))));
            }
            clip.circle_filled(head, 4.5, pal.accent);
            clip.circle_filled(head, 1.8, pal.surface);
        }
    }

    // ── survol : ligne verticale et valeurs exactes
    let hover = ui.interact(chart, id.with("hover"), Sense::hover());
    if let Some(pp) = hover.hover_pos() {
        let back = ((chart.max.x - pp.x) / step + offset).round().max(0.0) as usize;
        if back < cpu.len() {
            let x = chart.max.x - step * (back as f32 - offset);
            painter.vline(x, chart.y_range(), Stroke::new(1.0, alpha(pal.text, 0.25)));
            let c = cpu[cpu.len() - 1 - back];
            let r = ram.get(ram.len().saturating_sub(1 + back)).copied().unwrap_or(0.0);
            let text = format!(
                "{} {:.0} %   ·   {} {:.0} %   ·   {}",
                tr("Processeur", "Processor"),
                c,
                tr("Mémoire", "Memory"),
                r * 100.0,
                if back == 0 { tr("maintenant", "now").to_string() } else { trf("il y a {0} s", "{0} s ago", &[&back]) }
            );
            let g = painter.layout_no_wrap(text, FontId::new(12.0, num()), pal.text);
            let w = g.size().x + 20.0;
            let bx = (x + 12.0).min(chart.max.x - w).max(chart.min.x);
            let tip = Rect::from_min_size(pos2(bx, chart.min.y - 4.0), vec2(w, 26.0));
            painter.add(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(if is_dark() { 80 } else { 24 }) }.as_shape(tip, CornerRadius::same(6)));
            painter.rect(tip, CornerRadius::same(6), pal.surface, Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
            painter.galley(tip.min + vec2(10.0, 13.0 - g.size().y / 2.0), g, pal.text);
        }
    }

    // ── « En direct »
    let chip = Rect::from_min_size(pos2(rect.max.x - 92.0, inner.min.y - 2.0), vec2(70.0, 22.0));
    let beat = if animating() { 1.0 - ((now - sample_time) as f32).clamp(0.0, 1.0) * 0.6 } else { 1.0 };
    painter.circle_filled(chip.min + vec2(10.0, 11.0), 3.5, alpha(pal.good, beat));
    painter.text(chip.min + vec2(20.0, 11.0), Align2::LEFT_CENTER, tr("En direct", "Live"), FontId::new(12.0, semibold()), pal.muted);

    if animating() {
        request_frame(&ctx);
    }
    hit
}
