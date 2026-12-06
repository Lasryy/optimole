//! Système visuel d'OptiMole — « la taupe et son terrier ».
//! Palette terre (sable / terre sombre selon le thème de Windows), accent mousse,
//! argile pour le museau et l'attention. Titres et chiffres en Bahnschrift.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, Rect, Response, RichText,
    Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

// ───────────── Palettes ─────────────

pub struct Pal {
    pub bg: Color32,
    pub sidebar: Color32,
    pub surface: Color32,
    pub sunk: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub clay: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Sable : clair, chaud, papier.
pub const LIGHT: Pal = Pal {
    bg: c(0xF2EDE4),
    sidebar: c(0xEBE4D8),
    surface: c(0xFAF7F1),
    sunk: c(0xE5DDCF),
    line: c(0xDAD0C0),
    text: c(0x231F1A),
    muted: c(0x6C6356),
    faint: c(0x857A6B),
    accent: c(0x2E6A4C),
    accent_hover: c(0x245A3F),
    on_accent: c(0xF5F1E8),
    clay: c(0xB5562F),
    good: c(0x2E6A4C),
    warn: c(0x9C6410),
    bad: c(0xA8372B),
};

/// Terre : sombre, chaud, jamais noir pur.
pub const DARK: Pal = Pal {
    bg: c(0x191612),
    sidebar: c(0x141210),
    surface: c(0x211D18),
    sunk: c(0x2A2520),
    line: c(0x342E27),
    text: c(0xECE5DA),
    muted: c(0xA3998B),
    faint: c(0x8A8174),
    accent: c(0x8FC2A2),
    accent_hover: c(0xA6D2B6),
    on_accent: c(0x12231A),
    clay: c(0xD47C55),
    good: c(0x8FC2A2),
    warn: c(0xDDA94A),
    bad: c(0xE47A64),
};

static IS_DARK: AtomicBool = AtomicBool::new(false);

pub fn set_dark(dark: bool) {
    IS_DARK.store(dark, Ordering::Relaxed);
}

pub fn p() -> &'static Pal {
    if IS_DARK.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

// ───────────── Icône système (Segoe Fluent Icons / MDL2), usage parcimonieux ─────────────
pub const I_LOCK: char = '\u{E72E}';

// ───────────── Typographie ─────────────
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
/// Bahnschrift 600 : titres.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
/// Bahnschrift 300 : grands chiffres.
pub fn display_light() -> FontFamily {
    FontFamily::Name("display-light".into())
}
/// Bahnschrift 400 : chiffres et sur-titres.
pub fn num() -> FontFamily {
    FontFamily::Name("num".into())
}
pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

pub fn score_color(score: u32) -> Color32 {
    match score {
        80..=100 => p().good,
        55..=79 => p().warn,
        _ => p().bad,
    }
}

/// Sur-titre : petites capitales espacées en Bahnschrift.
pub fn overline(ui: &mut Ui, text: &str) {
    let mut job = egui::text::LayoutJob::default();
    let fmt = egui::TextFormat { font_id: FontId::new(12.0, num()), color: p().muted, extra_letter_spacing: 1.4, ..Default::default() };
    job.append(&text.to_uppercase(), 0.0, fmt);
    ui.label(job);
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(30.0, display())).color(p().text));
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.5).color(p().text)
}
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(14.5, semibold())).color(p().text)
}
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text).size(13.0).color(p().muted)
}
pub fn figure(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(FontId::new(size, num())).color(p().text)
}

pub fn icon(ui: &mut Ui, ch: char, size: f32, color: Color32) -> Response {
    ui.label(RichText::new(ch.to_string()).font(FontId::new(size, icons())).color(color))
}

/// Filet horizontal pleine largeur.
pub fn rule(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p().line));
    ui.add_space(1.0);
}

/// Petit marqueur carré coloré (sévérité, puces).
pub fn mark(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, 18.0), Sense::hover());
    ui.painter().rect_filled(Rect::from_center_size(rect.center(), vec2(8.0, 8.0)), CornerRadius::same(2), color);
}

/// Étiquette discrète : casse normale, filet fin.
pub fn tag(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::new(12.0, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = galley.size() + vec2(14.0, 4.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, alpha(color, 0.45)), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(7.0, 2.0), galley, color);
}

/// Panneau : surface simple, filet fin, coins discrets. À réserver aux vrais regroupements.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p().surface)
        .corner_radius(CornerRadius::same(10))
        .stroke(Stroke::new(1.0, p().line))
        .inner_margin(Margin::symmetric(22, 18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

static REDUCED: AtomicBool = AtomicBool::new(false);

/// Mouvement réduit (réglage « Effets d'animation » de Windows désactivé).
pub fn set_reduced_motion(r: bool) {
    REDUCED.store(r, Ordering::Relaxed);
}
pub fn reduced_motion() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

/// Apparition en cascade : chaque bloc monte de 14 px en se dévoilant (450 ms, décélération douce).
pub fn stagger<R>(ui: &mut Ui, since: f64, index: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    if reduced_motion() {
        return add(ui);
    }
    let now = ui.input(|i| i.time);
    let t = (((now - since) as f32 - index as f32 * 0.07) / 0.45).clamp(0.0, 1.0);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    let e = ease_out(t);
    ui.add_space((1.0 - e) * 14.0);
    let r = ui
        .scope(|ui| {
            ui.multiply_opacity(e);
            add(ui)
        })
        .inner;
    ui.add_space(-(1.0 - e) * 14.0);
    r
}

/// Ligne qui s'éclaire au survol (fond sable discret, 150 ms).
pub fn hover_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let r = ui.scope(add);
    let rect = r.response.rect.expand2(vec2(12.0, 6.0));
    let hovered = ui.rect_contains_pointer(rect);
    let t = ui.ctx().animate_bool_with_time(r.response.id.with("row-h"), hovered, 0.15);
    if t > 0.0 {
        ui.painter().set(bg, egui::epaint::RectShape::filled(rect, CornerRadius::same(8), alpha(p().sunk, 0.55 * t)));
    }
    r.inner
}

// ───────────── Boutons ─────────────

#[derive(PartialEq, Eq, Clone, Copy)]
enum Kind {
    Primary,
    Secondary,
}

fn button(ui: &mut Ui, text: &str, enabled: bool, kind: Kind, big: bool) -> Response {
    let font = FontId::new(if big { 15.5 } else { 14.0 }, semibold());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, p().text);
    let pad = if big { vec2(24.0, 13.0) } else { vec2(16.0, 9.0) };
    let size = galley.size() + pad * 2.0;
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.14);
    // appui : le bouton s'enfonce en douceur (80 ms) puis revient
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.08);
    let rect = rect.shrink2(vec2(2.0 * press, 1.5 * press));
    let cr = CornerRadius::same(8);
    let pal = p();
    let painter = ui.painter();
    let text_color = match (kind, enabled) {
        (_, false) => {
            painter.rect(rect, cr, pal.sunk, Stroke::NONE, StrokeKind::Inside);
            pal.faint
        }
        (Kind::Primary, true) => {
            painter.rect_filled(rect, cr, lerp_color(pal.accent, pal.accent_hover, hover));
            pal.on_accent
        }
        (Kind::Secondary, true) => {
            painter.rect(rect, cr, alpha(pal.sunk, hover), Stroke::new(1.0, lerp_color(pal.line, pal.muted, hover)), StrokeKind::Inside);
            pal.text
        }
    };
    painter.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, text_color);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn primary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, text, enabled, Kind::Primary, false)
}
pub fn primary_big(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, text, enabled, Kind::Primary, true)
}
pub fn secondary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, text, enabled, Kind::Secondary, false)
}

/// Lien texte avec flèche ; passe à la ligne si la place manque ; souligné au survol.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    link_text(ui, &format!("{text} →"))
}

/// Lien « retour » : flèche vers la gauche.
pub fn link_back(ui: &mut Ui, text: &str) -> Response {
    link_text(ui, &format!("← {text}"))
}

fn link_text(ui: &mut Ui, text: &str) -> Response {
    let font = FontId::new(13.5, semibold());
    let wrap = ui.available_width().max(60.0);
    let galley = ui.painter().layout(text.to_string(), font, p().accent, wrap);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(0.0, 4.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.15);
    let painter = ui.painter();
    painter.galley(rect.min, galley.clone(), p().accent);
    if h > 0.0 {
        let y = rect.min.y + galley.size().y + 1.0;
        painter.hline(rect.min.x..=rect.min.x + galley.size().x * h, y, Stroke::new(1.0, p().accent));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ───────────── Interrupteur ─────────────
pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 22.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.16);
    let t = ease_out(t);
    let pal = p();
    let painter = ui.painter();
    let track = lerp_color(pal.line, pal.accent, t);
    let mut knob = lerp_color(pal.surface, pal.on_accent, t);
    if enabled {
        painter.rect_filled(rect, CornerRadius::same(11), track);
    } else {
        // indisponible : piste en pointillé visuel (contour), bouton pâle
        painter.rect_stroke(rect.shrink(0.5), CornerRadius::same(11), Stroke::new(1.0, alpha(track, 0.9)), StrokeKind::Inside);
        knob = if *on { alpha(pal.accent, 0.55) } else { pal.line };
    }
    // appui : le bouton du curseur s'étire vers sa destination
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.1);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    let stretch = 5.0 * press;
    let kx0 = if *on { x - stretch } else { x };
    let kx1 = if *on { x } else { x + stretch };
    painter.rect_filled(Rect::from_min_max(pos2(kx0 - 8.0, rect.center().y - 8.0), pos2(kx1 + 8.0, rect.center().y + 8.0)), CornerRadius::same(8), knob);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Onglets texte avec soulignement qui glisse. Renvoie true si changement.
pub fn tabs(ui: &mut Ui, id: &str, options: &[&str], selected: &mut usize) -> bool {
    let font = FontId::new(15.0, semibold());
    let gap = 28.0;
    let galleys: Vec<_> = options.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), font.clone(), p().text)).collect();
    let w: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() + gap * (options.len() as f32 - 1.0);
    let h = galleys[0].size().y + 12.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter().clone();
    let mut x = rect.min.x;
    let mut xs = Vec::new();
    let mut changed = false;
    for (i, g) in galleys.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.min.y), vec2(g.size().x, h));
        xs.push((x, g.size().x));
        let resp = ui.interact(r.expand2(vec2(gap / 2.0, 0.0)), egui::Id::new(id).with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() && *selected != i {
            *selected = i;
            changed = true;
        }
        let col = if i == *selected { p().text } else if resp.hovered() { p().muted } else { p().faint };
        painter.galley_with_override_text_color(pos2(x, rect.min.y), g.clone(), col);
        x += g.size().x + gap;
    }
    let pos = ui.ctx().animate_value_with_time(egui::Id::new(id).with("u"), xs[*selected].0, 0.22);
    let wid = ui.ctx().animate_value_with_time(egui::Id::new(id).with("w"), xs[*selected].1, 0.22);
    painter.hline(rect.min.x..=rect.max.x, rect.max.y - 1.0, Stroke::new(1.0, p().line));
    painter.rect_filled(Rect::from_min_size(pos2(pos, rect.max.y - 3.0), vec2(wid, 3.0)), CornerRadius::same(1), p().clay);
    changed
}

// ───────────── La taupe ─────────────

/// Petit « reniflement » du nez de la marque toutes les ~5 s ; ne redessine que pendant le geste.
fn sniff(ctx: &egui::Context) -> f32 {
    if reduced_motion() {
        return 0.0;
    }
    let t = ctx.input(|i| i.time) as f32;
    let period = 5.0;
    let ph = t % period;
    if ph < 0.6 {
        ctx.request_repaint();
        ((ph / 0.6) * PI * 2.0).sin().abs()
    } else {
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(period - ph));
        0.0
    }
}

/// La marque posée sur une ligne : `ground` = point de contact (bas, sous le centre du O).
pub fn draw_mark_on(painter: &egui::Painter, ground: Pos2, size: f32, hole: Color32) {
    let pal = p();
    // dans le carré 256 de la marque, le bas du O est à y≈216 et son centre à x≈112
    let rect = Rect::from_min_size(pos2(ground.x - size * 112.0 / 256.0, ground.y - size * 216.0 / 256.0), vec2(size, size));
    let s = sniff(painter.ctx());
    draw_mark(painter, rect, pal.text, pal.clay, hole);
    if s > 0.0 {
        // halo léger autour du nez pendant le reniflement
        let k = rect.width() / 256.0;
        let nose = rect.min + vec2((233.0 + 4.0) * k, (90.0 - 12.0) * k);
        painter.circle_stroke(nose, 12.5 * k * (1.0 + 0.6 * s), Stroke::new(1.0, alpha(pal.clay, 0.5 * (1.0 - s * 0.5))));
    }
}

/// Marque OptiMole « O-taupe » : un O épais dont le bord s'étire en museau, nez argile détaché.
/// `rect` = carré où dessiner ; `body`, `hole` = couleurs du corps et de l'œil du O.
pub fn draw_mark(painter: &egui::Painter, rect: Rect, body: Color32, nose: Color32, hole: Color32) {
    // Géométrie d'origine dans un carré de 256 (voir brand/optimole-mark.svg).
    let s = rect.width() / 256.0;
    let o = rect.min + vec2(4.0 * s, -12.0 * s);
    let pt = |x: f32, y: f32| o + vec2(x * s, y * s);
    let (cx, cy, r) = (108.0f32, 140.0f32, 88.0f32);
    let mut pts = vec![pt(220.0, 96.0), pt(189.8, 172.4)];
    let (a0, a1) = (21.6f32.to_radians(), 295.6f32.to_radians());
    for i in 1..48 {
        let a = a0 + (a1 - a0) * i as f32 / 48.0;
        pts.push(pt(cx + r * a.cos(), cy + r * a.sin()));
    }
    pts.push(pt(146.0, 60.6));
    painter.add(Shape::convex_polygon(pts, body, Stroke::NONE));
    painter.circle_filled(pt(cx, cy), 26.0 * s, hole);
    painter.circle_filled(pt(233.0, 90.0), 12.5 * s, nose);
}

/// Logo de la barre latérale : la marque seule.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let pal = p();
    draw_mark(ui.painter(), rect, pal.text, pal.clay, pal.sidebar);
}

/// Illustration des états vides / de réussite : la marque se pose sur la ligne de sol.
pub fn mole_scene(ui: &mut Ui, width: f32, id: &str) {
    let h = width * 0.3;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let t = if reduced_motion() { 1.0 } else { ui.ctx().animate_value_with_time(egui::Id::new(id), 1.0, 0.7) };
    let e = ease_out(t);
    let pal = p();
    let painter = ui.painter();
    let ground_y = rect.min.y + h * 0.82;
    // sol : une ligne, puis trois strates fines de longueurs décalées
    painter.hline(rect.min.x..=rect.min.x + width * e, ground_y, Stroke::new(1.5, pal.line));
    for (k, (a, b)) in [(0.06f32, 0.62f32), (0.18, 0.92), (0.0, 0.46)].iter().enumerate() {
        let y = ground_y + 8.0 * (k as f32 + 1.0);
        painter.hline((rect.min.x + width * a)..=(rect.min.x + width * b * e), y, Stroke::new(1.0, alpha(pal.line, 0.9 - k as f32 * 0.25)));
    }
    // la marque descend se poser
    let size = h * 0.78;
    let x = rect.min.x + width * 0.18;
    draw_mark_on(painter, pos2(x, ground_y - (1.0 - e) * 18.0), size, pal.bg);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
}

// ───────────── Progression ─────────────

/// Barre de progression : piste arrondie, remplissage mousse qui s'anime en douceur.
/// `frac = None` → indéterminé : un segment glisse d'un bout à l'autre.
pub fn progress_bar(ui: &mut Ui, frac: Option<f32>, id: &str) {
    let w = ui.available_width();
    let h = 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let pal = p();
    let painter = ui.painter_at(rect);
    let cr = CornerRadius::same(3);
    painter.rect_filled(rect, cr, pal.sunk);
    match frac {
        Some(f) => {
            let f = if reduced_motion() { f } else { ui.ctx().animate_value_with_time(egui::Id::new(id), f.clamp(0.0, 1.0), 0.4) };
            if f > 0.0 {
                let fill = Rect::from_min_size(rect.min, vec2((w * f).max(h), h));
                painter.rect_filled(fill, cr, pal.accent);
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let seg = w * 0.26;
            let ph = if reduced_motion() { 0.5 } else { ease_in_out((t * 0.55).fract()) };
            let x = rect.min.x - seg + (w + seg) * ph;
            painter.rect_filled(Rect::from_min_size(pos2(x, rect.min.y), vec2(seg, h)), cr, pal.accent);
            ui.ctx().request_repaint();
        }
    }
}

/// Ancien nom conservé : la progression est désormais une barre.
pub fn tunnel(ui: &mut Ui, frac: Option<f32>, id: &str) {
    progress_bar(ui, frac, id);
}

/// Écran de chargement « squelette » : lignes fantômes à la forme d'une liste, reflet qui passe.
pub fn skeleton(ui: &mut Ui, rows: usize) {
    let pal = p();
    let w = ui.available_width();
    let t = ui.input(|i| i.time) as f32;
    let sweep = if reduced_motion() { -1.0 } else { (t * 0.6).fract() };
    for r in 0..rows {
        let (rect, _) = ui.allocate_exact_size(vec2(w, 58.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let y = rect.center().y;
        // reflet : plus clair quand la vague passe sur cette ligne
        let pos = r as f32 / rows.max(1) as f32;
        let glow = (1.0 - ((sweep - pos).abs() * 4.0)).clamp(0.0, 1.0);
        let col = lerp_color(pal.sunk, pal.line, 0.35 * glow);
        painter.rect_filled(Rect::from_center_size(pos2(rect.min.x + 20.0, y), vec2(40.0, 22.0)), CornerRadius::same(11), col);
        let wa = w * (0.32 + 0.18 * ((r * 7 % 5) as f32 / 5.0));
        painter.rect_filled(Rect::from_min_size(pos2(rect.min.x + 56.0, y - 12.0), vec2(wa, 10.0)), CornerRadius::same(5), col);
        painter.rect_filled(Rect::from_min_size(pos2(rect.min.x + 56.0, y + 4.0), vec2(wa * 0.7, 8.0)), CornerRadius::same(4), lerp_color(col, pal.bg, 0.35));
        painter.rect_filled(Rect::from_min_size(pos2(rect.max.x - 70.0, y - 8.0), vec2(70.0, 12.0)), CornerRadius::same(5), col);
        painter.hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, pal.line));
    }
    ui.ctx().request_repaint();
}

fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        8.0 * t.powi(4)
    } else {
        1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
    }
}

/// Règle graduée « ligne de sol » : la marque se pose à la position de la note.
pub fn ground_meter(ui: &mut Ui, score: Option<u32>, id: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
    let pal = p();
    let painter = ui.painter();
    let ground = rect.min.y + 50.0;
    for i in 0..=20 {
        let x = rect.min.x + w * i as f32 / 20.0;
        let major = i % 5 == 0;
        painter.vline(x, ground..=ground + if major { 10.0 } else { 5.0 }, Stroke::new(1.0, if major { pal.muted } else { pal.faint }));
        if major {
            let anchor = if i == 0 { Align2::LEFT_TOP } else if i == 20 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
            painter.text(pos2(x, ground + 14.0), anchor, format!("{}", i * 5), FontId::new(11.0, num()), pal.muted);
        }
    }
    painter.hline(rect.x_range(), ground, Stroke::new(1.5, pal.line));
    match score {
        Some(s) => {
            let v = if reduced_motion() { s as f32 } else { ui.ctx().animate_value_with_time(egui::Id::new(id), s as f32, 1.2) };
            let x = rect.min.x + w * v / 100.0;
            painter.hline(rect.min.x..=x, ground, Stroke::new(3.0, score_color(s)));
            draw_mark_on(painter, pos2(x.clamp(rect.min.x + 14.0, rect.max.x - 22.0), ground - 1.5), 30.0, pal.bg);
            if (v - s as f32).abs() > 0.3 {
                ui.ctx().request_repaint();
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let seg = w * 0.2;
            let ph = if reduced_motion() { 0.5 } else { ease_in_out((t * 0.5).fract()) };
            let x0 = (rect.min.x - seg + (w + seg) * ph).max(rect.min.x);
            let x1 = (rect.min.x + (w + seg) * ph).min(rect.max.x);
            if x1 > x0 {
                painter.hline(x0..=x1, ground, Stroke::new(3.0, pal.accent));
            }
            ui.ctx().request_repaint();
        }
    }
}

/// Petite barre d'usage (RAM, disque) : sert l'information, pas la décoration.
pub fn usage_bar(ui: &mut Ui, frac: f32, color: Color32, id: egui::Id) {
    let w = ui.available_width().min(180.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 4.0), Sense::hover());
    let f = ui.ctx().animate_value_with_time(id, frac.clamp(0.0, 1.0), 0.9);
    ui.painter().rect_filled(rect, CornerRadius::same(2), p().sunk);
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w * f, 4.0)), CornerRadius::same(2), color);
}

/// Icône de fenêtre/barre des tâches : la marque sable sur carré terre (comme brand/optimole-app-icon.svg).
pub fn window_icon() -> egui::IconData {
    let n = 64u32;
    let ss = 4; // sur-échantillonnage pour l'anticrénelage
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let k = 256.0 / n as f32;
    let inside_mark = |x: f32, y: f32| -> u8 {
        // coordonnées dans le carré 256 de l'icône → repère de la marque (translate 34,40 ; échelle 0,72)
        let mx = (x - 34.0) / 0.72 - 4.0;
        let my = (y - 40.0) / 0.72 + 12.0;
        let (cx, cy, r) = (108.0f32, 140.0f32, 88.0f32);
        if ((mx - 235.0).powi(2) + (my - 88.0).powi(2)).sqrt() <= 15.0 {
            return 2; // nez
        }
        let d = ((mx - cx).powi(2) + (my - cy).powi(2)).sqrt();
        if d <= 24.0 {
            return 0; // œil du O
        }
        let in_circle = d <= r;
        // triangle museau : pointe (220,96), tangentes (146,60.6) et (189.8,172.4), centre
        let tri = |ax: f32, ay: f32, bx: f32, by: f32, cx2: f32, cy2: f32| {
            let s1 = (bx - ax) * (my - ay) - (by - ay) * (mx - ax);
            let s2 = (cx2 - bx) * (my - by) - (cy2 - by) * (mx - bx);
            let s3 = (ax - cx2) * (my - cy2) - (ay - cy2) * (mx - cx2);
            (s1 >= 0.0 && s2 >= 0.0 && s3 >= 0.0) || (s1 <= 0.0 && s2 <= 0.0 && s3 <= 0.0)
        };
        if in_circle || tri(220.0, 96.0, 146.0, 60.6, cx, cy) || tri(220.0, 96.0, 189.8, 172.4, cx, cy) {
            1
        } else {
            0
        }
    };
    for y in 0..n {
        for x in 0..n {
            let (mut acc, mut cov) = ([0f32; 3], 0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = (x as f32 + (sx as f32 + 0.5) / ss as f32) * k;
                    let fy = (y as f32 + (sy as f32 + 0.5) / ss as f32) * k;
                    // carré arrondi (rayon 58)
                    let qx = (fx - fx.clamp(58.0, 198.0)).abs();
                    let qy = (fy - fy.clamp(58.0, 198.0)).abs();
                    if (qx * qx + qy * qy).sqrt() > 58.0 {
                        continue;
                    }
                    cov += 1.0;
                    let col = match inside_mark(fx, fy) {
                        1 => c(0xF2EDE4),
                        2 => c(0xD47C55),
                        _ => c(0x231F1A),
                    };
                    acc[0] += col.r() as f32;
                    acc[1] += col.g() as f32;
                    acc[2] += col.b() as f32;
                }
            }
            let i = ((y * n + x) * 4) as usize;
            if cov > 0.0 {
                rgba[i] = (acc[0] / cov) as u8;
                rgba[i + 1] = (acc[1] / cov) as u8;
                rgba[i + 2] = (acc[2] / cov) as u8;
                rgba[i + 3] = (cov / (ss * ss) as f32 * 255.0) as u8;
            }
        }
    }
    egui::IconData { rgba, width: n, height: n }
}
