//! Moteur de mouvement : ressorts physiques, chiffres qui roulent, petites secousses d'icônes.
//! Tout respecte le « mouvement réduit » de Windows (valeur finale immédiate).

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Pos2, Rect, Sense, Ui};

use super::w::reduced_motion;
use std::sync::atomic::{AtomicU8, Ordering};

/// 0 = fenêtre en arrière-plan (aucune animation), 1 = au premier plan mais inactive depuis une minute
/// (animations lentes), 2 = au premier plan et utilisée.
static PACE: AtomicU8 = AtomicU8::new(2);

/// À appeler à chaque image depuis l'application.
pub fn set_pace(focused: bool, idle: bool) {
    PACE.store(if !focused { 0 } else if idle { 1 } else { 2 }, Ordering::Relaxed);
}

/// Les animations peuvent-elles tourner ? (non si la fenêtre n'est pas au premier plan)
pub fn animating() -> bool {
    !reduced_motion() && PACE.load(Ordering::Relaxed) > 0
}

/// Demande l'image suivante d'une animation : jamais si la fenêtre est réduite ou en arrière-plan
/// (sinon la boucle d'affichage tournerait à vide), 30 images/s au plus sinon.
pub fn request_frame(ctx: &egui::Context) {
    if PACE.load(Ordering::Relaxed) > 0 {
        ctx.request_repaint_after(frame_delay());
    }
}

/// Délai entre deux images d'une animation continue : 30 images/s, 10 si l'utilisateur est inactif.
pub fn frame_delay() -> std::time::Duration {
    std::time::Duration::from_millis(if PACE.load(Ordering::Relaxed) >= 2 { 33 } else { 100 })
}

#[derive(Clone, Copy, Default)]
struct SpringState {
    x: f32,
    v: f32,
    init: bool,
}

/// Ressort amorti vers `target` : rapide, sans rebond marqué (amortissement proche du critique).
/// `stiffness` ~ 170 (vif) à 90 (doux). Redessine tant que le mouvement n'est pas fini.
pub fn spring(ctx: &egui::Context, id: Id, target: f32, stiffness: f32) -> f32 {
    spring_damped(ctx, id, target, stiffness, 0.86)
}

/// Variante avec un taux d'amortissement choisi (1 = critique, < 1 = léger dépassement).
pub fn spring_damped(ctx: &egui::Context, id: Id, target: f32, stiffness: f32, damping_ratio: f32) -> f32 {
    if !animating() {
        // en arrière-plan : la valeur saute à sa cible, rien ne redessine la fenêtre
        ctx.data_mut(|d| d.insert_temp(id, SpringState { x: target, v: 0.0, init: true }));
        return target;
    }
    let dt = ctx.input(|i| i.stable_dt).clamp(1.0 / 240.0, 1.0 / 20.0);
    let mut s = ctx.data_mut(|d| *d.get_temp_mut_or_default::<SpringState>(id));
    if !s.init {
        s = SpringState { x: target, v: 0.0, init: true };
    }
    // intégration en sous-pas : stable même à 20 images/s
    let steps = 4;
    let h = dt / steps as f32;
    let c = 2.0 * damping_ratio * stiffness.sqrt();
    for _ in 0..steps {
        let a = stiffness * (target - s.x) - c * s.v;
        s.v += a * h;
        s.x += s.v * h;
    }
    let settled = (target - s.x).abs() < 0.001 * (1.0 + target.abs()) && s.v.abs() < 0.01 * (1.0 + target.abs());
    if settled {
        s.x = target;
        s.v = 0.0;
    } else {
        request_frame(ctx);
    }
    ctx.data_mut(|d| d.insert_temp(id, s));
    s.x
}

/// Ressort qui part d'une valeur donnée la première fois (pour une entrée en scène).
pub fn spring_from(ctx: &egui::Context, id: Id, from: f32, target: f32, stiffness: f32, damping_ratio: f32) -> f32 {
    if animating() && ctx.data(|d| d.get_temp::<SpringState>(id)).is_none() {
        ctx.data_mut(|d| d.insert_temp(id, SpringState { x: from, v: 0.0, init: true }));
    }
    spring_damped(ctx, id, target, stiffness, damping_ratio)
}

/// Texte dont chaque chiffre roule verticalement vers sa nouvelle valeur (compteur mécanique).
/// Les autres caractères sont posés tels quels. Renvoie le rectangle occupé.
pub fn rolling_text(ui: &mut Ui, text: &str, font: FontId, color: Color32, id: Id) -> Rect {
    let size = rolling_size(ui.painter(), text, &font);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().clone();
    paint_rolling(ui.ctx(), &painter, rect.min, text, font, color, id)
}

/// Taille qu'occupera un texte à chiffres roulants.
pub fn rolling_size(painter: &egui::Painter, text: &str, font: &FontId) -> egui::Vec2 {
    let digit_w = painter.layout_no_wrap("0".into(), font.clone(), Color32::WHITE).size().x;
    let h = painter.layout_no_wrap("0".into(), font.clone(), Color32::WHITE).size().y;
    let w: f32 = text
        .chars()
        .map(|c| if c.is_ascii_digit() { digit_w } else { painter.layout_no_wrap(c.to_string(), font.clone(), Color32::WHITE).size().x })
        .sum();
    vec2(w, h)
}

/// Chiffres roulants dessinés à une position précise (sans réserver de place dans la mise en page).
pub fn paint_rolling(ctx: &egui::Context, painter: &egui::Painter, pos: Pos2, text: &str, font: FontId, color: Color32, id: Id) -> Rect {
    let digit_w = painter.layout_no_wrap("0".into(), font.clone(), color).size().x;
    let h = painter.layout_no_wrap("0".into(), font.clone(), color).size().y;
    // largeur : chiffres à chasse fixe, le reste à sa largeur réelle
    let chars: Vec<char> = text.chars().collect();
    let widths: Vec<f32> = chars
        .iter()
        .map(|c| if c.is_ascii_digit() { digit_w } else { painter.layout_no_wrap(c.to_string(), font.clone(), color).size().x })
        .collect();
    let total: f32 = widths.iter().sum();
    let rect = Rect::from_min_size(pos, vec2(total, h));
    let clip = painter.with_clip_rect(rect.expand2(vec2(2.0, 0.0)).intersect(painter.clip_rect()));
    let mut x = rect.min.x;
    let n = chars.len();
    for (i, (c, w)) in chars.iter().zip(&widths).enumerate() {
        // repérés depuis la droite : « 9,9 » → « 10,0 » garde les unités en place
        let key = id.with(("d", n - i));
        if let Some(d) = c.to_digit(10) {
            let v = spring_damped(ctx, key, d as f32, 140.0, 0.9);
            let base = v.floor();
            let frac = v - base;
            let a = (base as i32).rem_euclid(10);
            let b = (a + 1).rem_euclid(10);
            let y = rect.min.y;
            clip.text(pos2(x, y - frac * h), Align2::LEFT_TOP, a.to_string(), font.clone(), color);
            if frac > 0.001 {
                clip.text(pos2(x, y + (1.0 - frac) * h), Align2::LEFT_TOP, b.to_string(), font.clone(), color);
            }
        } else {
            clip.text(pos2(x, rect.min.y), Align2::LEFT_TOP, c.to_string(), font.clone(), color);
        }
        x += w;
    }
    rect
}

/// Secousse amortie déclenchée au survol (icônes de navigation) : renvoie un angle en radians.
pub fn wiggle(ctx: &egui::Context, id: Id, hovered: bool) -> f32 {
    if reduced_motion() {
        return 0.0;
    }
    let now = ctx.input(|i| i.time);
    let key = id.with("wiggle");
    let (was, start) = ctx.data(|d| d.get_temp::<(bool, f64)>(key)).unwrap_or((false, -10.0));
    let start = if hovered && !was { now } else { start };
    ctx.data_mut(|d| d.insert_temp(key, (hovered, start)));
    let t = (now - start) as f32;
    if t > 0.6 {
        return 0.0;
    }
    request_frame(ctx);
    // oscillation amortie : ~2,5 allers-retours, 14° au départ
    0.24 * (t * 26.0).sin() * (1.0 - t / 0.6).powi(2)
}
