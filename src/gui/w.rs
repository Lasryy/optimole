//! Système visuel d'OptiMole — « Taupinière ».
//! Neutres légèrement teintés de vert, un seul accent émeraude, Segoe UI Variable partout,
//! icônes Segoe Fluent. Listes en cartes-lignes (comme les Paramètres de Windows 11),
//! un seul bouton plein par écran, des chiffres qui bougent en douceur.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Margin, Pos2, Rect, Response, RichText,
    Sense, Shape, Stroke, StrokeKind, Ui,
};
use std::sync::atomic::{AtomicBool, Ordering};

// ───────────── Palettes ─────────────

pub struct Pal {
    /// Fond du contenu (le calque principal).
    pub bg: Color32,
    /// Fond de la fenêtre : barre latérale et bordure du calque.
    pub sidebar: Color32,
    /// Cartes et lignes de liste.
    pub surface: Color32,
    /// Pistes, survols, zones en creux.
    pub sunk: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    /// Émeraude des actions (boutons, liens, sélection).
    pub accent: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    /// Émeraude de la marque (logo, repères).
    pub brand: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const LIGHT: Pal = Pal {
    bg: c(0xF7F9F6),
    sidebar: c(0xECEFEB),
    surface: c(0xFDFEFC),
    sunk: c(0xE8ECE7),
    line: c(0xDCE2DA),
    text: c(0x131815),
    muted: c(0x535E56),
    faint: c(0x7A847D),
    accent: c(0x0B7F57),
    accent_hover: c(0x086A48),
    on_accent: c(0xF6FBF8),
    brand: c(0x12A06E),
    good: c(0x0B7F57),
    warn: c(0x9E5A00),
    bad: c(0xC0392B),
};

pub const DARK: Pal = Pal {
    bg: c(0x151916),
    sidebar: c(0x0E110F),
    surface: c(0x1B201C),
    sunk: c(0x242A25),
    line: c(0x2C332E),
    text: c(0xE7ECE8),
    muted: c(0x9DA8A0),
    faint: c(0x77827A),
    accent: c(0x3DD39A),
    accent_hover: c(0x66E0B1),
    on_accent: c(0x06251A),
    brand: c(0x3DD39A),
    good: c(0x3DD39A),
    warn: c(0xE8A84A),
    bad: c(0xF07B67),
};

static IS_DARK: AtomicBool = AtomicBool::new(false);

pub fn set_dark(dark: bool) {
    IS_DARK.store(dark, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    IS_DARK.load(Ordering::Relaxed)
}

pub fn p() -> &'static Pal {
    if is_dark() {
        &DARK
    } else {
        &LIGHT
    }
}

// ───────────── Icônes : Segoe Fluent (Windows), Phosphor embarquée (macOS) ─────────────
#[cfg(windows)]
mod glyphs {
    pub const I_HOME: char = '\u{E80F}';
    pub const I_BROOM: char = '\u{EA99}';
    pub const I_DRIVE: char = '\u{EDA2}';
    pub const I_TUNE: char = '\u{E9E9}';
    pub const I_GAME: char = '\u{E7FC}';
    pub const I_POWER: char = '\u{E7E8}';
    pub const I_REPAIR: char = '\u{E90F}';
    pub const I_HISTORY: char = '\u{E81C}';
    pub const I_WARN: char = '\u{E7BA}';
    pub const I_ERROR: char = '\u{EA39}';
    pub const I_INFO: char = '\u{E946}';
    pub const I_OK: char = '\u{E930}';
    pub const I_LOCK: char = '\u{E72E}';
    pub const I_SHIELD: char = '\u{EA18}';
    pub const I_HELP: char = '\u{E897}';
    pub const I_UPDATE: char = '\u{E777}';
    pub const I_CHECK: char = '\u{E73E}';
    pub const I_PULSE: char = '\u{E9D9}';
}
#[cfg(target_os = "macos")]
mod glyphs {
    pub const I_HOME: char = '\u{E2C2}';
    pub const I_BROOM: char = '\u{EC54}';
    pub const I_DRIVE: char = '\u{E29E}';
    pub const I_TUNE: char = '\u{E434}';
    pub const I_GAME: char = '\u{E26E}';
    pub const I_POWER: char = '\u{E3DA}';
    pub const I_REPAIR: char = '\u{E5D4}';
    pub const I_HISTORY: char = '\u{E1A0}';
    pub const I_WARN: char = '\u{E4E0}';
    pub const I_ERROR: char = '\u{E4F8}';
    pub const I_INFO: char = '\u{E2CE}';
    pub const I_OK: char = '\u{E184}';
    pub const I_LOCK: char = '\u{E2FA}';
    pub const I_SHIELD: char = '\u{E40C}';
    pub const I_HELP: char = '\u{E3E8}';
    pub const I_UPDATE: char = '\u{E036}';
    pub const I_CHECK: char = '\u{E182}';
    pub const I_PULSE: char = '\u{E000}';
}
#[allow(unused_imports)]
pub use glyphs::*;

// ───────────── Typographie ─────────────
/// Segoe UI Variable Text, graisse 600.
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}
/// Segoe UI Variable Display, graisse 650 : titres.
pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}
/// Segoe UI Variable Display, graisse 350 : grands chiffres.
pub fn display_light() -> FontFamily {
    FontFamily::Name("display-light".into())
}
/// Segoe UI Variable, graisse 500 : chiffres et petites étiquettes.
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

/// Couleur posée sur un fond : mélange opaque (évite les bords sales de la transparence).
pub fn tint(c: Color32, on: Color32, a: f32) -> Color32 {
    lerp_color(on, c, a)
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(4)
}

pub fn score_color(score: u32) -> Color32 {
    match score {
        70..=100 => p().good,
        50..=69 => p().warn,
        _ => p().bad,
    }
}

/// Étiquette de section : petite, demi-grasse, en retrait de couleur. Jamais en capitales.
pub fn overline(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(13.0, semibold())).color(p().muted));
}

/// Titre de groupe dans une page.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(16.0, semibold())).color(p().text));
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(FontId::new(28.0, display())).color(p().text));
}

pub fn body(text: impl Into<String>) -> RichText {
    RichText::new(text).size(14.0).color(p().text)
}
pub fn strong(text: impl Into<String>) -> RichText {
    RichText::new(text).font(FontId::new(14.0, semibold())).color(p().text)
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

/// Icône dessinée à une position précise (centre).
pub fn paint_icon(painter: &egui::Painter, center: Pos2, ch: char, size: f32, color: Color32) {
    painter.text(center, Align2::CENTER_CENTER, ch, FontId::new(size, icons()), color);
}

/// Filet horizontal pleine largeur.
pub fn rule(ui: &mut Ui) {
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), Stroke::new(1.0, p().line));
    ui.add_space(1.0);
}

/// Pastille d'état ronde.
pub fn mark(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

/// Étiquette : pastille teintée, texte de la couleur, coins entièrement arrondis.
pub fn tag(ui: &mut Ui, text: &str, color: Color32) {
    let font = FontId::new(12.0, semibold());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = galley.size() + vec2(16.0, 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let fill = tint(color, p().surface, if is_dark() { 0.16 } else { 0.11 });
    ui.painter().rect_filled(rect, CornerRadius::same(255), fill);
    ui.painter().galley(rect.min + vec2(8.0, 3.0), galley, color);
}

/// Carte : surface, filet fin, coins de 8 px. À réserver aux vrais regroupements.
pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(p().surface)
        .corner_radius(CornerRadius::same(8))
        .stroke(Stroke::new(1.0, p().line))
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Ligne de liste en carte (comme les Paramètres de Windows 11) : surface, filet, survol teinté.
/// Les lignes se suivent avec 4 px d'écart : `row_card` ajoute l'espace après elle.
pub fn row_card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let pal = p();
    let bg = ui.painter().add(Shape::Noop);
    let r = Frame::new().inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    let rect = r.response.rect;
    let hovered = ui.rect_contains_pointer(rect);
    let t = ui.ctx().animate_bool_with_time(r.response.id.with("row-h"), hovered, 0.12);
    let fill = lerp_color(pal.surface, tint(pal.sunk, pal.surface, 0.35), t);
    let lift = egui::epaint::Shadow {
        offset: [0, (1.0 + 3.0 * t) as i8],
        blur: (4.0 + 12.0 * t) as u8,
        spread: 0,
        color: Color32::from_black_alpha(((if is_dark() { 70.0 } else { 16.0 }) * t) as u8),
    };
    let card = egui::epaint::RectShape::new(rect, CornerRadius::same(6), fill, Stroke::new(1.0, lerp_color(pal.line, pal.faint, 0.35 * t)), StrokeKind::Inside);
    ui.painter().set(bg, Shape::Vec(vec![Shape::Rect(lift.as_shape(rect, CornerRadius::same(6))), Shape::Rect(card)]));
    ui.add_space(4.0);
    r.inner
}

static REDUCED: AtomicBool = AtomicBool::new(false);

/// Mouvement réduit (réglage « Effets d'animation » de Windows désactivé).
pub fn set_reduced_motion(r: bool) {
    REDUCED.store(r, Ordering::Relaxed);
}
pub fn reduced_motion() -> bool {
    REDUCED.load(Ordering::Relaxed)
}

/// Apparition en cascade : chaque bloc monte de 10 px en se dévoilant (380 ms, décélération douce).
pub fn stagger<R>(ui: &mut Ui, since: f64, index: usize, add: impl FnOnce(&mut Ui) -> R) -> R {
    if reduced_motion() {
        return add(ui);
    }
    let now = ui.input(|i| i.time);
    let t = (((now - since) as f32 - index as f32 * 0.06) / 0.38).clamp(0.0, 1.0);
    if t < 1.0 {
        super::motion::request_frame(ui.ctx());
    }
    let e = ease_out(t);
    ui.add_space((1.0 - e) * 10.0);
    let r = ui
        .scope(|ui| {
            ui.multiply_opacity(e);
            add(ui)
        })
        .inner;
    ui.add_space(-(1.0 - e) * 10.0);
    r
}

/// Zone qui s'éclaire au survol (sans fond au repos).
pub fn hover_row<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let r = ui.scope(add);
    let rect = r.response.rect.expand2(vec2(10.0, 5.0));
    let hovered = ui.rect_contains_pointer(rect);
    let t = ui.ctx().animate_bool_with_time(r.response.id.with("row-h"), hovered, 0.12);
    if t > 0.0 {
        ui.painter().set(bg, egui::epaint::RectShape::filled(rect, CornerRadius::same(6), alpha(p().sunk, 0.7 * t)));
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
    let font = FontId::new(if big { 15.0 } else { 14.0 }, semibold());
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, p().text);
    let pad = if big { vec2(22.0, 11.0) } else { vec2(16.0, 8.0) };
    let size = galley.size() + pad * 2.0;
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.12);
    // appui : le bouton s'enfonce d'un pixel et s'assombrit (70 ms)
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.07);
    let rect = rect.translate(vec2(0.0, press));
    let cr = CornerRadius::same(6);
    let pal = p();
    let painter = ui.painter();
    let text_color = match (kind, enabled) {
        (_, false) => {
            painter.rect(rect, cr, pal.sunk, Stroke::NONE, StrokeKind::Inside);
            pal.faint
        }
        (Kind::Primary, true) => {
            let fill = lerp_color(lerp_color(pal.accent, pal.accent_hover, hover), pal.accent_hover, press);
            painter.rect_filled(rect, cr, fill);
            sheen(ui, rect, resp.id, resp.hovered());
            pal.on_accent
        }
        (Kind::Secondary, true) => {
            let fill = lerp_color(pal.surface, tint(pal.sunk, pal.surface, 0.7), hover.max(press));
            painter.rect(rect, cr, fill, Stroke::new(1.0, lerp_color(pal.line, pal.faint, hover * 0.6)), StrokeKind::Inside);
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

/// Reflet qui traverse un bouton une fois, à l'arrivée du pointeur (450 ms).
fn sheen(ui: &Ui, rect: Rect, id: egui::Id, hovered: bool) {
    if reduced_motion() {
        return;
    }
    let now = ui.input(|i| i.time);
    let key = id.with("sheen");
    let (was, start) = ui.ctx().data(|d| d.get_temp::<(bool, f64)>(key)).unwrap_or((false, -10.0));
    let start = if hovered && !was { now } else { start };
    ui.ctx().data_mut(|d| d.insert_temp(key, (hovered, start)));
    let t = ((now - start) / 0.45) as f32;
    if !(0.0..1.0).contains(&t) {
        return;
    }
    super::motion::request_frame(ui.ctx());
    let e = ease_out(t);
    let x = rect.min.x - 30.0 + (rect.width() + 60.0) * e;
    let band = vec![pos2(x, rect.min.y), pos2(x + 26.0, rect.min.y), pos2(x + 12.0, rect.max.y), pos2(x - 14.0, rect.max.y)];
    let a = 0.22 * (1.0 - t);
    ui.painter().with_clip_rect(rect.shrink(1.0)).add(Shape::convex_polygon(band, alpha(Color32::WHITE, a), Stroke::NONE));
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
pub fn secondary_big(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, text, enabled, Kind::Secondary, true)
}

/// Lien texte : émeraude, souligné au survol ; passe à la ligne si la place manque.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    link_text(ui, text)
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
    let col = lerp_color(p().accent, p().accent_hover, h);
    painter.galley_with_override_text_color(rect.min, galley.clone(), col);
    if h > 0.0 {
        let y = rect.min.y + galley.size().y + 1.0;
        painter.hline(rect.min.x..=rect.min.x + galley.size().x * h, y, Stroke::new(1.0, col));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Bouton-icône discret (aide, ouvrir) : carré arrondi qui s'éclaire au survol.
pub fn icon_button(ui: &mut Ui, ch: char, hint: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let h = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let pal = p();
    if h > 0.0 {
        ui.painter().rect_filled(rect, CornerRadius::same(6), alpha(pal.sunk, h));
    }
    paint_icon(ui.painter(), rect.center(), ch, 15.0, lerp_color(pal.muted, pal.text, h));
    resp.on_hover_text(hint).on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ───────────── Interrupteur (style Windows 11) ─────────────
pub fn toggle(ui: &mut Ui, on: &mut bool, enabled: bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(40.0, 20.0), if enabled { Sense::click() } else { Sense::hover() });
    if enabled && resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ease_out(ui.ctx().animate_bool_with_time(resp.id, *on, 0.16));
    let hover = ui.ctx().animate_bool_with_time(resp.id.with("h"), enabled && resp.hovered(), 0.12);
    let pal = p();
    let painter = ui.painter();
    let cr = CornerRadius::same(10);
    let (track_on, knob_off) = if enabled { (pal.accent, pal.muted) } else { (alpha(pal.accent, 0.4), pal.faint) };
    // éteint : contour + bouton sombre ; allumé : piste pleine + bouton clair
    painter.rect(
        rect,
        cr,
        alpha(track_on, t),
        Stroke::new(1.0, lerp_color(knob_off, track_on, t)),
        StrokeKind::Inside,
    );
    let press = ui.ctx().animate_bool_with_time(resp.id.with("p"), enabled && resp.is_pointer_button_down_on(), 0.1);
    let x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    let r = 5.0 + 1.0 * hover;
    let stretch = 4.0 * press;
    let knob = lerp_color(knob_off, pal.on_accent, t);
    let (x0, x1) = if *on { (x - stretch, x) } else { (x, x + stretch) };
    painter.rect_filled(Rect::from_min_max(pos2(x0 - r, rect.center().y - r), pos2(x1 + r, rect.center().y + r)), CornerRadius::same(8), knob);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Onglets texte : le soulignement émeraude glisse vers l'onglet choisi. Renvoie true si changement.
pub fn tabs(ui: &mut Ui, id: &str, options: &[&str], selected: &mut usize) -> bool {
    let font = FontId::new(14.0, semibold());
    let gap = 26.0;
    let galleys: Vec<_> = options.iter().map(|o| ui.painter().layout_no_wrap(o.to_string(), font.clone(), p().text)).collect();
    let w: f32 = galleys.iter().map(|g| g.size().x).sum::<f32>() + gap * (options.len() as f32 - 1.0);
    let h = galleys[0].size().y + 14.0;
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
        let col = if i == *selected || resp.hovered() { p().text } else { p().muted };
        painter.galley_with_override_text_color(pos2(x, rect.min.y), g.clone(), col);
        x += g.size().x + gap;
    }
    let pos = ui.ctx().animate_value_with_time(egui::Id::new(id).with("u"), xs[*selected].0, 0.22);
    let wid = ui.ctx().animate_value_with_time(egui::Id::new(id).with("w"), xs[*selected].1, 0.22);
    painter.rect_filled(Rect::from_min_size(pos2(pos, rect.max.y - 3.0), vec2(wid, 3.0)), CornerRadius::same(2), p().accent);
    changed
}

// ───────────── La marque « Taupinière » ─────────────
//
// Dans un carré de 256 : un dôme de terre (deux Bézier cubiques, base verticale), une galerie en arc
// au centre de la base, le museau de la taupe posé à l'entrée. Voir brand/optimole-mark.svg.

const DOME_BASE: f32 = 193.0;

fn cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let k = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
    pos2(k(p0.x, p1.x, p2.x, p3.x), k(p0.y, p1.y, p2.y, p3.y))
}

/// Contour du dôme dans le carré 256 (gauche → sommet → droite).
fn dome_points() -> Vec<Pos2> {
    let (p0, p1, p2, p3) = (pos2(22.0, DOME_BASE), pos2(22.0, 119.0), pos2(68.0, 63.0), pos2(128.0, 63.0));
    let mut v: Vec<Pos2> = (0..=20).map(|i| cubic(p0, p1, p2, p3, i as f32 / 20.0)).collect();
    let right: Vec<Pos2> = v.iter().rev().skip(1).map(|q| pos2(256.0 - q.x, q.y)).collect();
    v.extend(right);
    v
}

/// Dessine la marque dans `rect` (carré). `hole` = couleur du fond, visible dans la galerie.
pub fn draw_mark(painter: &egui::Painter, rect: Rect, dome: Color32, nose: Color32, hole: Color32) {
    let s = rect.width() / 256.0;
    let o = rect.min;
    let pt = |q: Pos2| o + vec2(q.x * s, q.y * s);
    painter.add(Shape::convex_polygon(dome_points().into_iter().map(pt).collect(), dome, Stroke::NONE));
    // galerie : demi-cercle de rayon 40 sur un rectangle 80 × 32
    let mut t: Vec<Pos2> = vec![pt(pos2(168.0, DOME_BASE)), pt(pos2(88.0, DOME_BASE))];
    for i in 0..=16 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
        t.push(pt(pos2(128.0 + 40.0 * a.cos(), 161.0 + 40.0 * a.sin())));
    }
    painter.add(Shape::convex_polygon(t, hole, Stroke::NONE));
    painter.circle_filled(pt(pos2(128.0, 175.0)), 17.0 * s, nose);
}

/// Marque aux couleurs du thème, posée sur `hole`.
pub fn logo_on(painter: &egui::Painter, rect: Rect, hole: Color32) {
    let pal = p();
    draw_mark(painter, rect, pal.brand, pal.text, hole);
}

/// Logo de la barre latérale : la marque seule.
pub fn logo(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    logo_on(ui.painter(), rect, p().sidebar);
}

/// Illustration des états vides et de réussite : la taupinière se pose sur une ligne de sol,
/// puis le museau sort (300 ms plus tard).
pub fn mole_scene(ui: &mut Ui, width: f32, id: &str) {
    let h = (width * 0.26).clamp(70.0, 120.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let t = if reduced_motion() { 1.6 } else { ui.ctx().animate_value_with_time(egui::Id::new(id), 1.6, 1.0) };
    let e = ease_out((t / 0.8).min(1.0));
    let nose = ease_out(((t - 0.7) / 0.5).clamp(0.0, 1.0));
    let pal = p();
    let painter = ui.painter();
    let ground = rect.min.y + h * 0.86;
    let size = h * 0.95;
    let cx = rect.min.x + size * 0.62;
    painter.hline(rect.min.x..=rect.min.x + (size * 1.6 + width * 0.2) * e, ground, Stroke::new(1.5, pal.line));
    let mrect = Rect::from_min_size(pos2(cx - size / 2.0, ground - size * DOME_BASE / 256.0 + (1.0 - e) * 8.0), vec2(size, size));
    let dome = alpha(pal.brand, e);
    let k = mrect.width() / 256.0;
    painter.add(Shape::convex_polygon(dome_points().into_iter().map(|q| mrect.min + vec2(q.x * k, q.y * k)).collect(), dome, Stroke::NONE));
    let mut tun: Vec<Pos2> = vec![mrect.min + vec2(168.0 * k, DOME_BASE * k), mrect.min + vec2(88.0 * k, DOME_BASE * k)];
    for i in 0..=16 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
        tun.push(mrect.min + vec2((128.0 + 40.0 * a.cos()) * k, (161.0 + 40.0 * a.sin()) * k));
    }
    painter.add(Shape::convex_polygon(tun, pal.bg, Stroke::NONE));
    if nose > 0.0 {
        painter.circle_filled(mrect.min + vec2(128.0 * k, (175.0 + (1.0 - nose) * 14.0) * k), 17.0 * k * nose, pal.text);
    }
    if t < 1.6 {
        super::motion::request_frame(ui.ctx());
    }
}

/// Moment de réussite (fin d'un nettoyage) : la taupinière jaillit du sol avec un léger rebond,
/// une gerbe de terre retombe en pluie fine, puis le museau sort. `id` doit changer à chaque réussite.
pub fn celebrate(ui: &mut Ui, width: f32, id: &str) {
    let h = 132.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let ctx = ui.ctx().clone();
    let pal = p();
    let painter = ui.painter().clone();
    let key = egui::Id::new(("celebrate", id));
    let now = ui.input(|i| i.time);
    let start = ctx.data_mut(|d| *d.get_temp_mut_or(key, now));
    let t = if reduced_motion() { 5.0 } else { (now - start) as f32 };
    let ground = rect.min.y + h - 14.0;
    let cx = rect.min.x + 70.0;
    // sol qui se dessine
    let g = ease_out((t / 0.6).min(1.0));
    painter.hline(rect.min.x..=rect.min.x + (width * 0.75) * g, ground, Stroke::new(1.5, pal.line));
    // la taupinière jaillit (ressort avec dépassement)
    let pop = super::motion::spring_from(&ctx, key.with("pop"), 0.0, 1.0, 180.0, 0.45);
    let size = 104.0 * pop.max(0.0);
    if size > 1.0 {
        let mrect = Rect::from_min_size(pos2(cx - size / 2.0, ground - size * DOME_BASE / 256.0), vec2(size, size));
        let k = size / 256.0;
        painter.add(Shape::convex_polygon(dome_points().into_iter().map(|q| mrect.min + vec2(q.x * k, q.y * k)).collect(), pal.brand, Stroke::NONE));
        let mut tun: Vec<Pos2> = vec![mrect.min + vec2(168.0 * k, DOME_BASE * k), mrect.min + vec2(88.0 * k, DOME_BASE * k)];
        for i in 0..=16 {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 16.0);
            tun.push(mrect.min + vec2((128.0 + 40.0 * a.cos()) * k, (161.0 + 40.0 * a.sin()) * k));
        }
        painter.add(Shape::convex_polygon(tun, pal.bg, Stroke::NONE));
        // le museau sort après 400 ms
        let nose = ease_out(((t - 0.4) / 0.35).clamp(0.0, 1.0));
        if nose > 0.0 {
            painter.circle_filled(mrect.min + vec2(128.0 * k, (175.0 + (1.0 - nose) * 18.0) * k), 17.0 * k * nose, pal.text);
        }
    }
    // gerbe de terre : chaque grain suit une parabole et s'efface (1,4 s)
    if t < 1.5 {
        let origin = pos2(cx, ground - 60.0);
        let crumbs = [pal.brand, pal.faint, lerp_color(pal.brand, pal.text, 0.4), pal.line];
        for i in 0..36 {
            let r1 = ((i as f32 * 12.9898).sin() * 43758.547).fract().abs();
            let r2 = ((i as f32 * 78.233).sin() * 12345.679).fract().abs();
            let ang = -std::f32::consts::PI * (0.12 + 0.76 * r1);
            let speed = 110.0 + 170.0 * r2;
            let tt = (t - 0.05 * r2).max(0.0);
            let pos = origin + vec2(ang.cos() * speed * tt, ang.sin() * speed * tt + 0.5 * 560.0 * tt * tt);
            let a = (1.0 - tt / 1.4).clamp(0.0, 1.0);
            if a > 0.0 && pos.y < ground {
                painter.circle_filled(pos, 1.6 + 2.2 * r1, alpha(crumbs[i % crumbs.len()], a));
            }
        }
        super::motion::request_frame(&ctx);
    }
}

// ───────────── Progression ─────────────

/// Barre de progression : piste arrondie, remplissage émeraude qui s'anime en douceur.
/// `frac = None` → indéterminé : un segment glisse d'un bout à l'autre.
pub fn progress_bar(ui: &mut Ui, frac: Option<f32>, id: &str) {
    let w = ui.available_width();
    let h = 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let pal = p();
    let painter = ui.painter_at(rect);
    let cr = CornerRadius::same(2);
    painter.rect_filled(rect, cr, pal.sunk);
    match frac {
        Some(f) => {
            let f = if reduced_motion() { f } else { ui.ctx().animate_value_with_time(egui::Id::new(id), f.clamp(0.0, 1.0), 0.4) };
            if f > 0.0 {
                painter.rect_filled(Rect::from_min_size(rect.min, vec2((w * f).max(h), h)), cr, pal.accent);
            }
        }
        None => {
            let t = ui.input(|i| i.time) as f32;
            let seg = w * 0.26;
            let ph = if reduced_motion() { 0.5 } else { ease_in_out((t * 0.55).fract()) };
            let x = rect.min.x - seg + (w + seg) * ph;
            painter.rect_filled(Rect::from_min_size(pos2(x, rect.min.y), vec2(seg, h)), cr, pal.accent);
            super::motion::request_frame(ui.ctx());
        }
    }
}

/// Ancien nom conservé : la progression est une barre.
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
        let (rect, _) = ui.allocate_exact_size(vec2(w, 60.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect(rect.shrink2(vec2(0.0, 2.0)), CornerRadius::same(6), pal.surface, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        let y = rect.center().y;
        let pos = r as f32 / rows.max(1) as f32;
        let glow = (1.0 - ((sweep - pos).abs() * 4.0)).clamp(0.0, 1.0);
        let col = lerp_color(pal.sunk, pal.line, 0.5 * glow);
        painter.circle_filled(pos2(rect.min.x + 28.0, y), 9.0, col);
        let wa = w * (0.30 + 0.18 * ((r * 7 % 5) as f32 / 5.0));
        painter.rect_filled(Rect::from_min_size(pos2(rect.min.x + 52.0, y - 11.0), vec2(wa, 9.0)), CornerRadius::same(4), col);
        painter.rect_filled(Rect::from_min_size(pos2(rect.min.x + 52.0, y + 4.0), vec2(wa * 0.65, 7.0)), CornerRadius::same(3), lerp_color(col, pal.surface, 0.4));
        painter.rect_filled(Rect::from_min_size(pos2(rect.max.x - 86.0, y - 6.0), vec2(62.0, 11.0)), CornerRadius::same(5), col);
    }
    super::motion::request_frame(ui.ctx());
}

fn ease_in_out(t: f32) -> f32 {
    if t < 0.5 {
        8.0 * t.powi(4)
    } else {
        1.0 - (-2.0 * t + 2.0).powi(4) / 2.0
    }
}

/// Barre d'usage (mémoire, disque) : piste en creux, remplissage animé.
pub fn usage_bar(ui: &mut Ui, frac: f32, color: Color32, id: egui::Id) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 6.0), Sense::hover());
    let f = ui.ctx().animate_value_with_time(id, frac.clamp(0.0, 1.0), 0.6);
    ui.painter().rect_filled(rect, CornerRadius::same(3), p().sunk);
    if f > 0.0 {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2((w * f).max(6.0), 6.0)), CornerRadius::same(3), color);
    }
}

/// Icône de fenêtre et de barre des tâches : la marque claire sur tuile émeraude
/// (version simplifiée pour les petites tailles, comme brand/optimole-app-icon-small.svg).
pub fn window_icon() -> egui::IconData {
    let n = 64u32;
    let ss = 4; // sur-échantillonnage pour l'anticrénelage
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let k = 256.0 / n as f32;
    // dôme de la coupe « petites tailles » : M16 200 C16 120 64 60 128 60 (et symétrique)
    let left: Vec<Pos2> = (0..=64).map(|i| cubic(pos2(16.0, 200.0), pos2(16.0, 120.0), pos2(64.0, 60.0), pos2(128.0, 60.0), i as f32 / 64.0)).collect();
    let x_left = |y: f32| -> Option<f32> {
        if !(60.0..=200.0).contains(&y) {
            return None;
        }
        left.windows(2).find(|w| (w[0].y >= y && w[1].y <= y) || (w[0].y <= y && w[1].y >= y)).map(|w| {
            let t = if (w[1].y - w[0].y).abs() < 1e-4 { 0.0 } else { (y - w[0].y) / (w[1].y - w[0].y) };
            w[0].x + (w[1].x - w[0].x) * t
        })
    };
    // 0 = tuile, 1 = dôme (papier), 2 = museau (encre)
    let paint = |mx: f32, my: f32| -> u8 {
        if ((mx - 128.0).powi(2) + (my - 178.0).powi(2)).sqrt() <= 22.0 {
            return 2;
        }
        let in_tunnel = (80.0..=176.0).contains(&mx) && (162.0..=200.0).contains(&my) || ((mx - 128.0).powi(2) + (my - 162.0).powi(2)).sqrt() <= 48.0 && my <= 162.0;
        if in_tunnel {
            return 0;
        }
        match x_left(my) {
            Some(xl) if mx >= xl && mx <= 256.0 - xl => 1,
            _ => 0,
        }
    };
    let (scale, off_x, off_y) = (0.74f32, 33.3f32, 29.3f32);
    for y in 0..n {
        for x in 0..n {
            let (mut acc, mut cov) = ([0f32; 3], 0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let fx = (x as f32 + (sx as f32 + 0.5) / ss as f32) * k;
                    let fy = (y as f32 + (sy as f32 + 0.5) / ss as f32) * k;
                    // tuile arrondie (rayon 58)
                    let qx = (fx - fx.clamp(58.0, 198.0)).abs();
                    let qy = (fy - fy.clamp(58.0, 198.0)).abs();
                    if (qx * qx + qy * qy).sqrt() > 58.0 {
                        continue;
                    }
                    cov += 1.0;
                    let col = match paint((fx - off_x) / scale, (fy - off_y) / scale) {
                        1 => c(0xF4F6F3),
                        2 => c(0x131815),
                        _ => c(0x0B7F57),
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
