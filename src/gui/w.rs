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
    pub mole: Color32,
    pub strata: [Color32; 3],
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
    faint: c(0xA2988A),
    accent: c(0x2E6A4C),
    accent_hover: c(0x245A3F),
    on_accent: c(0xF5F1E8),
    clay: c(0xB5562F),
    good: c(0x2E6A4C),
    warn: c(0x9C6410),
    bad: c(0xA8372B),
    mole: c(0x3B332B),
    strata: [c(0xDCCFBA), c(0xCDBDA4), c(0xBBA88C)],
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
    faint: c(0x6E665B),
    accent: c(0x8FC2A2),
    accent_hover: c(0xA6D2B6),
    on_accent: c(0x12231A),
    clay: c(0xD47C55),
    good: c(0x8FC2A2),
    warn: c(0xDDA94A),
    bad: c(0xE47A64),
    mole: c(0xB7AA98),
    strata: [c(0x2C2722), c(0x342D26), c(0x3D352C)],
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

/// Étiquette discrète : texte en petites capitales, filet fin.
pub fn tag(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::new(11.0, num());
    let galley = ui.painter().layout_no_wrap(text.to_uppercase(), font, color);
    let size = galley.size() + vec2(12.0, 5.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, alpha(color, 0.5)), StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(6.0, 2.5), galley, color);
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

/// Apparition décalée (fondu) des éléments d'une page.
pub fn stagger<R>(ui: &mut Ui, since: f64, index: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    let now = ui.input(|i| i.time);
    let t = (((now - since) as f32 - index as f32 * 0.05) / 0.35).clamp(0.0, 1.0);
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.scope(|ui| {
        ui.multiply_opacity(ease_out(t));
        add(ui)
    })
    .inner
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
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.12);
    let down = enabled && resp.is_pointer_button_down_on();
    let rect = if down { rect.shrink(1.0) } else { rect };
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

/// Lien texte avec flèche ; souligné au survol.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    let font = FontId::new(13.5, semibold());
    let galley = ui.painter().layout_no_wrap(format!("{text} →"), font, p().accent);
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
    let mut track = lerp_color(pal.line, pal.accent, t);
    let mut knob = lerp_color(pal.surface, pal.on_accent, t);
    if !enabled {
        track = alpha(track, 0.45);
        knob = alpha(knob, 0.7);
    }
    painter.rect_filled(rect, CornerRadius::same(11), track);
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), t);
    painter.circle_filled(pos2(x, rect.center().y), 8.0, knob);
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

/// Dessine la taupe posée sur `ground` (centre du bas), largeur `w`.
/// `peek` ∈ [0,1] : 0 = cachée sous terre, 1 = sortie.
pub fn draw_mole(painter: &egui::Painter, ground: Pos2, w: f32, peek: f32, facing_right: bool) {
    let pal = p();
    let h = w * 0.5 * peek.clamp(0.0, 1.0);
    if h < 0.5 {
        return;
    }
    let dir = if facing_right { 1.0 } else { -1.0 };
    let cx = ground.x;
    // Point du profil (x relatif à la largeur, y relatif à la hauteur, vers le haut).
    let pt = |rx: f32, ry: f32| pos2(cx + dir * rx * w, ground.y - ry * h);
    // Silhouette : dos rond qui s'effile vers un museau pointu (forme de taupe, pas de souris).
    let mut outline = Vec::with_capacity(40);
    outline.push(pt(-0.46, 0.0));
    for i in 0..=24 {
        // dos : de la queue (−0.5) au sommet du crâne (+0.3), point haut vers +0.1
        let t = i as f32 / 24.0;
        let rx = -0.5 + 0.8 * t;
        let ry = (PI * (0.04 + 0.6 * t)).sin().powf(0.75);
        outline.push(pt(rx, ry));
    }
    // front puis museau effilé
    outline.push(pt(0.40, 0.72));
    outline.push(pt(0.50, 0.50));
    outline.push(pt(0.58, 0.34));
    outline.push(pt(0.60, 0.26));
    outline.push(pt(0.52, 0.16));
    outline.push(pt(0.40, 0.0));
    if !facing_right {
        outline.reverse();
    }
    painter.add(Shape::convex_polygon(outline, pal.mole, Stroke::NONE));
    // patte-pelle avant (le signe distinctif de la taupe) : large, rose argile, trois griffes
    if peek > 0.6 {
        let paw = pt(0.36, 0.08);
        let r = w * 0.1;
        painter.circle_filled(paw, r, pal.clay);
        if w >= 24.0 {
            let claw = Stroke::new((w * 0.025).max(1.0), pal.clay);
            for k in [-0.7f32, 0.0, 0.7] {
                let a = paw + vec2(dir * r * 0.9, k * r * 0.55);
                painter.line_segment([a, a + vec2(dir * r * 0.75, k * r * 0.25)], claw);
            }
        }
    }
    // museau rose argile
    let nose = pt(0.61, 0.30);
    painter.circle_filled(nose, (w * 0.055).max(1.5), pal.clay);
    // moustaches, à partir d'une taille lisible
    if w >= 30.0 {
        let ws = Stroke::new(1.0, alpha(pal.mole, 0.8));
        for k in [-1.0f32, 1.0] {
            let a = pt(0.54, 0.34);
            painter.line_segment([a, a + vec2(dir * w * 0.2, -k * h * 0.14 - h * 0.05)], ws);
        }
    }
    // œil minuscule (les taupes voient à peine)
    painter.circle_filled(pt(0.38, 0.60), (w * 0.03).max(1.1), pal.bg);
}

/// Logo : la taupe sort d'une ligne de sol, deux mottes de terre.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size * 1.3, size), Sense::hover());
    let painter = ui.painter();
    let ground = pos2(rect.center().x, rect.max.y - size * 0.18);
    painter.hline(rect.min.x..=rect.max.x, ground.y, Stroke::new(1.5, p().mole));
    painter.circle_filled(pos2(rect.min.x + size * 0.12, ground.y + size * 0.12), size * 0.045, p().faint);
    painter.circle_filled(pos2(rect.max.x - size * 0.2, ground.y + size * 0.1), size * 0.035, p().faint);
    draw_mole(painter, ground, size * 0.82, 1.0, true);
}

/// Grande illustration : la taupe sort de terre (états vides / réussite).
pub fn mole_scene(ui: &mut Ui, width: f32, id: &str) {
    let h = width * 0.42;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let t = ui.ctx().animate_value_with_time(egui::Id::new(id), 1.0, 0.9);
    let pal = p();
    let painter = ui.painter();
    let ground_y = rect.min.y + h * 0.66;
    let cx = rect.min.x + width * 0.32;
    // la taupe sort de son trou (dessinée avant le monticule, qui cache le bas de son corps)
    let mw = width * 0.3;
    draw_mole(painter, pos2(cx, ground_y - mw * 0.09), width * 0.22, ease_out(t), true);
    // monticule de terre fraîche, devant elle
    let mound: Vec<Pos2> = (0..=28)
        .map(|i| {
            let a = PI + PI * i as f32 / 28.0;
            pos2(cx + mw / 2.0 * a.cos(), ground_y + mw * 0.13 * a.sin())
        })
        .collect();
    painter.add(Shape::convex_polygon(mound, pal.strata[2], Stroke::NONE));
    // sol : une ligne, puis des strates en traits fins de longueurs décalées
    painter.hline(rect.x_range(), ground_y, Stroke::new(1.5, pal.mole));
    let strata = [(0.0f32, 0.55f32, 8.0f32), (0.12, 0.9, 16.0), (0.05, 0.7, 24.0), (0.3, 1.0, 32.0)];
    for (k, (a, b, dy)) in strata.iter().enumerate() {
        let col = alpha(pal.faint, 0.7 - k as f32 * 0.13);
        painter.hline((rect.min.x + width * a)..=(rect.min.x + width * b), ground_y + dy, Stroke::new(1.0, col));
    }
    // quelques mottes
    for (dx, dy, r) in [(-0.2f32, -3.0f32, 2.2f32), (0.22, -2.0, 1.6), (0.3, -4.0, 1.2)] {
        painter.circle_filled(pos2(cx + width * dx, ground_y + dy), r, pal.faint);
    }
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
}

// ───────────── Progression : le tunnel ─────────────

/// Tunnel creusé par la taupe ; `frac = None` → elle cherche (aller-retour).
pub fn tunnel(ui: &mut Ui, frac: Option<f32>, id: &str) {
    let w = ui.available_width();
    let h = 34.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let pal = p();
    let painter = ui.painter();
    let ground = rect.min.y + 14.0;
    let band = Rect::from_min_max(pos2(rect.min.x, ground), pos2(rect.max.x, rect.max.y));
    // sol en strates
    let lh = band.height() / 3.0;
    for (k, col) in pal.strata.iter().enumerate() {
        painter.rect_filled(Rect::from_min_size(pos2(band.min.x, band.min.y + lh * k as f32), vec2(w, lh)), CornerRadius::ZERO, *col);
    }
    painter.hline(rect.x_range(), ground, Stroke::new(1.0, pal.mole));
    let time = ui.input(|i| i.time) as f32;
    let (x, facing) = match frac {
        Some(f) => {
            let f = ui.ctx().animate_value_with_time(egui::Id::new(id), f.clamp(0.0, 1.0), 0.4);
            let x = rect.min.x + 14.0 + (w - 28.0) * f;
            // galerie creusée : sous la surface, couleur mousse
            let tun = Rect::from_min_max(pos2(rect.min.x, ground + lh * 0.9), pos2(x, ground + lh * 2.1));
            painter.rect_filled(tun, CornerRadius::same(3), pal.accent);
            (x, true)
        }
        None => {
            let s = (time * 0.9).sin();
            let x = rect.center().x + s * (w / 2.0 - 30.0);
            (x, (time * 0.9).cos() > 0.0)
        }
    };
    // la taupe dodeline en creusant
    let bob = (time * 9.0).sin() * 1.2;
    draw_mole(painter, pos2(x, ground + bob.abs() * 0.5), 32.0, 1.0, facing);
    // petites mottes projetées derrière elle
    for k in 0..3 {
        let ph = (time * 2.5 + k as f32 * 0.33).fract();
        let back = if facing { -1.0 } else { 1.0 };
        let px = x + back * (14.0 + ph * 16.0);
        let py = ground - (ph * PI).sin() * 9.0;
        painter.circle_filled(pos2(px, py), 1.8, alpha(pal.faint, 1.0 - ph));
    }
    ui.ctx().request_repaint();
}

/// Règle graduée « ligne de sol » : la taupe se tient à la position de la note.
pub fn ground_meter(ui: &mut Ui, score: Option<u32>, id: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 84.0), Sense::hover());
    let pal = p();
    let painter = ui.painter();
    let ground = rect.min.y + 50.0;
    // graduations tous les 5, chiffres tous les 25
    for i in 0..=20 {
        let x = rect.min.x + w * i as f32 / 20.0;
        let major = i % 5 == 0;
        painter.vline(x, ground..=ground + if major { 10.0 } else { 5.0 }, Stroke::new(1.0, if major { pal.muted } else { pal.faint }));
        if major {
            painter.text(pos2(x, ground + 14.0), if i == 0 { Align2::LEFT_TOP } else if i == 20 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP }, format!("{}", i * 5), FontId::new(11.0, num()), pal.faint);
        }
    }
    painter.hline(rect.x_range(), ground, Stroke::new(1.5, pal.line));
    match score {
        Some(s) => {
            let v = ui.ctx().animate_value_with_time(egui::Id::new(id), s as f32, 1.2);
            let x = rect.min.x + w * v / 100.0;
            painter.hline(rect.min.x..=x, ground, Stroke::new(3.0, score_color(s)));
            let walking = (v - s as f32).abs() > 0.3;
            let bob = if walking { (ui.input(|i| i.time) as f32 * 14.0).sin().abs() * 1.5 } else { 0.0 };
            draw_mole(painter, pos2(x.clamp(rect.min.x + 26.0, rect.max.x - 26.0), ground - bob), 48.0, 1.0, true);
            if walking {
                ui.ctx().request_repaint();
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let x = rect.center().x + (t * 1.3).sin() * (w / 2.0 - 40.0);
            draw_mole(painter, pos2(x, ground), 48.0, 0.35 + 0.25 * (t * 3.0).sin().abs(), (t * 1.3).cos() > 0.0);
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

/// Icône de fenêtre/barre des tâches : la taupe sur fond transparent.
pub fn window_icon() -> egui::IconData {
    let n = 64u32;
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let body = c(0x8A6A4F);
    let nose = c(0xD47C55);
    let ground = c(0x5C4A3A);
    let (cx, gy, rx, ry) = (30.0f32, 46.0f32, 26.0f32, 24.0f32);
    for y in 0..n {
        for x in 0..n {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let mut col: Option<(Color32, f32)> = None;
            // corps (demi-ellipse au-dessus du sol), anti-crénelage simple
            if fy <= gy {
                let d = ((fx - cx) / rx).powi(2) + ((fy - gy) / ry).powi(2);
                if d <= 1.0 {
                    col = Some((body, ((1.0 - d) * rx).clamp(0.0, 1.0)));
                }
            }
            // œil
            if ((fx - 44.0).powi(2) + (fy - 32.0).powi(2)).sqrt() < 2.2 {
                col = Some((c(0x241D17), 1.0));
            }
            // museau
            let dn = ((fx - 55.0).powi(2) + (fy - 39.0).powi(2)).sqrt();
            if dn < 4.6 {
                col = Some((nose, (4.6 - dn).clamp(0.0, 1.0)));
            }
            // sol
            if (fy - 47.5).abs() < 1.6 && fx > 2.0 && fx < 62.0 {
                col = Some((ground, 1.0));
            }
            if let Some((cc, a)) = col {
                let i = ((y * n + x) * 4) as usize;
                rgba[i] = cc.r();
                rgba[i + 1] = cc.g();
                rgba[i + 2] = cc.b();
                rgba[i + 3] = (a * 255.0) as u8;
            }
        }
    }
    egui::IconData { rgba, width: n, height: n }
}
