//! Mode capture (développement) : `OPTIMOLE_SHOTS=<dossier>` parcourt les pages
//! en thème clair puis sombre et enregistre une image de chacune, puis ferme l'app.
//! Lecture seule : aucune action n'est déclenchée.

use eframe::egui;
use std::path::PathBuf;

use super::{App, Page};

pub struct Shots {
    dir: PathBuf,
    plan: Vec<(Page, bool, &'static str)>,
    idx: usize,
    since: f64,
    requested: bool,
}

impl Shots {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("OPTIMOLE_SHOTS")?);
        let _ = std::fs::create_dir_all(&dir);
        Some(Shots {
            dir,
            plan: vec![
                (Page::Home, false, "1-vue-ensemble-clair"),
                (Page::Home, true, "2-vue-ensemble-sombre"),
                (Page::Clean, false, "3-nettoyage-clair"),
                (Page::OneClick, false, "4-un-clic-clair"),
                (Page::Optimize, true, "5-optimisation-sombre"),
                (Page::Startup, false, "6-demarrage-clair"),
                (Page::Repair, true, "7-reparation-sombre"),
                (Page::Restore, false, "8-restauration-clair"),
            ],
            idx: 0,
            since: -1.0,
            requested: false,
        })
    }
}

fn busy(app: &App) -> bool {
    app.diag_job.is_some()
        || matches!(app.clean.phase, super::clean::Phase::Idle | super::clean::Phase::Scanning(_))
            && app.page == Page::Clean
        || (app.page == Page::OneClick && app.oneclick.preparing())
        || (app.page == Page::Optimize && app.tune.is_loading())
}

pub fn step(app: &mut App, ctx: &egui::Context, now: f64) {
    let Some(mut s) = app.shots.take() else { return };
    // Image reçue ?
    let shot = ctx.input(|i| {
        i.raw.events.iter().find_map(|e| match e {
            egui::Event::Screenshot { image, .. } => Some(image.clone()),
            _ => None,
        })
    });
    if let Some(img) = shot {
        let name = s.plan[s.idx].2;
        save_bmp(&s.dir.join(format!("{name}.bmp")), &img);
        s.idx += 1;
        s.requested = false;
        s.since = -1.0;
    }
    if s.idx >= s.plan.len() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        return;
    }
    let (page, dark, _) = s.plan[s.idx];
    if s.since < 0.0 {
        ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        app.go(page, now);
        app.page_since = now;
        s.since = now;
    }
    let waited = now - s.since;
    if !s.requested && waited > 3.0 && (!busy(app) || waited > 45.0) && waited > 3.0 {
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        s.requested = true;
    }
    ctx.request_repaint();
    app.shots = Some(s);
}

fn save_bmp(path: &std::path::Path, img: &egui::ColorImage) {
    let [w, h] = img.size;
    let row = w * 4;
    let size = 54 + row * h;
    let mut b = Vec::with_capacity(size);
    b.extend_from_slice(b"BM");
    b.extend_from_slice(&(size as u32).to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&54u32.to_le_bytes());
    b.extend_from_slice(&40u32.to_le_bytes());
    b.extend_from_slice(&(w as i32).to_le_bytes());
    b.extend_from_slice(&(-(h as i32)).to_le_bytes()); // de haut en bas
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]);
    for px in &img.pixels {
        b.extend_from_slice(&[px.b(), px.g(), px.r(), 255]);
    }
    let _ = std::fs::write(path, b);
}
