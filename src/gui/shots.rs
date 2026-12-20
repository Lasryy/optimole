//! Mode capture (développement) : `OPTIMOLE_SHOTS=<dossier>` parcourt les pages
//! en thème clair puis sombre et enregistre une image de chacune, puis ferme l'app.
//! Lecture seule : aucune action n'est déclenchée.

use eframe::egui;
use std::path::PathBuf;

use super::{App, Page};
use optimole::i18n::{self, Lang};

pub struct Shots {
    dir: PathBuf,
    /// (page, thème sombre, nom du fichier, langue, étape du guide)
    plan: Vec<(Page, bool, &'static str, Lang, Option<usize>)>,
    idx: usize,
    since: f64,
    requested: bool,
}

impl Shots {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("OPTIMOLE_SHOTS")?);
        let _ = std::fs::create_dir_all(&dir);
        let only = std::env::var("OPTIMOLE_SHOTS_ONLY").ok();
        let mut s = Shots {
            dir,
            plan: vec![
                (Page::Clean, false, "00-loading", Lang::En, None),
                (Page::Home, false, "01-welcome", Lang::En, Some(0)),
                (Page::Home, false, "02-guide", Lang::En, Some(2)),
                (Page::Home, false, "03-overview-light", Lang::En, None),
                (Page::Home, true, "04-overview-dark", Lang::En, None),
                (Page::Clean, false, "05-cleaning", Lang::En, None),
                (Page::OneClick, false, "06-one-click", Lang::En, None),
                (Page::Optimize, true, "07-tuning-dark", Lang::En, None),
                (Page::Startup, false, "08-startup", Lang::En, None),
                (Page::Repair, true, "09-repair-dark", Lang::En, None),
                (Page::Disk, false, "12-disk-space", Lang::En, None),
                (Page::Game, true, "13-game-session", Lang::En, None),
                (Page::Slow, false, "14-slowdowns", Lang::En, None),
                (Page::Home, false, "10-vue-ensemble-fr", Lang::Fr, None),
                (Page::Clean, true, "11-limpieza-es", Lang::Es, None),
            ],
            idx: 0,
            since: -1.0,
            requested: false,
        };
        // OPTIMOLE_SHOTS_ONLY=12 : ne refaire que les captures dont le nom contient ce texte
        if let Some(f) = only {
            s.plan.retain(|p| p.2.contains(f.as_str()));
        }
        Some(s)
    }
}

fn busy(app: &App) -> bool {
    app.diag_job.is_some()
        || matches!(app.clean.phase, super::clean::Phase::Idle | super::clean::Phase::Scanning(_))
            && app.page == Page::Clean
        || (app.page == Page::OneClick && app.oneclick.preparing())
        || (app.page == Page::Optimize && app.tune.is_loading())
        || (app.page == Page::Disk && (app.disk.busy() || app.has_toast()))
        // la vue d'ensemble attend ~25 s de mesures pour que les courbes aient de la matière
        || (app.page == Page::Home && app.live.get().seq < 25)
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
    let (page, dark, _, lang, tour) = s.plan[s.idx];
    if s.since < 0.0 {
        if i18n::current() != lang {
            // langue de capture sans l'enregistrer
            i18n::set_for_tests(lang);
            app.diag = None;
            app.diag_job = None;
            app.clean = Default::default();
            app.tune = Default::default();
            app.startup = Default::default();
            app.oneclick = Default::default();
        }
        app.tour = tour;
        ctx.set_theme(if dark { egui::ThemePreference::Dark } else { egui::ThemePreference::Light });
        app.go(page, now);
        app.page_since = now;
        s.since = now;
    }
    let waited = now - s.since;
    let loading_shot = s.plan[s.idx].2.starts_with("00-");
    if loading_shot && s.since == now {
        app.clean = Default::default();
    }
    if app.page == Page::Disk && s.since == now {
        super::disk::start_scan(app, ctx);
    }
    let limit = if app.page == Page::Disk { 200.0 } else { 45.0 };
    let settled = now - app.page_since > 1.2; // la cascade d'apparition est terminée
    let ready = if loading_shot { waited > 0.8 } else { waited > 3.0 && settled && (!busy(app) || waited > limit) };
    if !s.requested && ready {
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
