//! Maintenance et réparation : uniquement des outils officiels de Windows
//! (ipconfig, defrag, DISM, sfc, point de restauration). Aucune action
//! destructrice : pas de réinitialisation Winsock, pas de reconstruction
//! d'index ou de cache d'icônes à l'insu de l'utilisateur.

use console::style;

use crate::{logx, sys, ui, Opts};

/// Rappel de progression : (fraction 0..1 si connue, texte d'état).
pub type Progress<'a> = &'a mut dyn FnMut(Option<f32>, &str);

pub struct Task {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub admin: bool,
    pub long: Option<&'static str>,
    pub default_on: bool,
    /// Fait partie de la maintenance rapide (optimisation en 1 clic).
    pub quick: bool,
    pub run: fn(Progress) -> Result<String, String>,
}

fn flush_dns(p: Progress) -> Result<String, String> {
    p(None, "Vidage du cache DNS…");
    let (ok, out) = sys::run(&sys::system32("ipconfig.exe"), &["/flushdns"]);
    if ok {
        Ok("Cache DNS vidé".into())
    } else {
        Err(out.trim().to_string())
    }
}

fn purge_standby(p: Progress) -> Result<String, String> {
    p(None, "Libération de la mémoire en veille…");
    sys::purge_standby_list().map(|_| "Mémoire en veille libérée".into())
}

/// Lance un outil long en suivant son pourcentage d'avancement.
fn tracked(p: Progress, exe: &str, args: &[&str], label: &str) -> Option<i32> {
    p(Some(0.0), label);
    let mut last = 0.0f32;
    sys::run_streaming(&sys::system32(exe), args, &mut |line| {
        if let Some(f) = sys::parse_percent(line) {
            if f >= last {
                last = f;
                p(Some(f), label);
            }
        }
    })
}

fn retrim(p: Progress) -> Result<String, String> {
    match tracked(p, "defrag.exe", &["/C", "/L", "/U"], "Optimisation des SSD (TRIM)…") {
        Some(0) => Ok("TRIM envoyé aux SSD".into()),
        Some(c) => Err(format!("defrag a renvoyé le code {c} (normal s'il n'y a aucun SSD)")),
        None => Err("defrag introuvable".into()),
    }
}

fn dism_cleanup(p: Progress) -> Result<String, String> {
    match tracked(p, "Dism.exe", &["/Online", "/Cleanup-Image", "/StartComponentCleanup"], "Nettoyage des composants Windows…") {
        Some(0) => Ok("Anciennes versions des composants Windows nettoyées".into()),
        Some(c) => Err(format!("DISM a renvoyé le code {c}")),
        None => Err("DISM introuvable".into()),
    }
}

fn dism_restore(p: Progress) -> Result<String, String> {
    match tracked(p, "Dism.exe", &["/Online", "/Cleanup-Image", "/RestoreHealth"], "Vérification de l'image Windows…") {
        Some(0) => Ok("Image Windows vérifiée et réparée si besoin".into()),
        Some(c) => Err(format!("DISM a renvoyé le code {c}")),
        None => Err("DISM introuvable".into()),
    }
}

fn sfc(p: Progress) -> Result<String, String> {
    match tracked(p, "sfc.exe", &["/scannow"], "Vérification des fichiers système…") {
        Some(0) => Ok("Fichiers système vérifiés".into()),
        Some(c) => Err(format!("sfc a renvoyé le code {c} (détails : C:\\Windows\\Logs\\CBS\\CBS.log)")),
        None => Err("sfc introuvable".into()),
    }
}

fn restart_explorer(p: Progress) -> Result<String, String> {
    p(None, "Redémarrage de l'Explorateur…");
    let _ = sys::run(&sys::system32("taskkill.exe"), &["/F", "/IM", "explorer.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(800));
    std::process::Command::new(sys::windir().join("explorer.exe"))
        .spawn()
        .map(|_| "Explorateur Windows relancé".into())
        .map_err(|e| e.to_string())
}

pub fn tasks() -> Vec<Task> {
    vec![
        Task {
            id: "dns",
            name: "Vider le cache DNS",
            desc: "Corrige les sites qui ne chargent plus ou chargent lentement.",
            admin: false,
            long: None,
            default_on: true,
            quick: true,
            run: flush_dns,
        },
        Task {
            id: "standby",
            name: "Libérer la mémoire en veille",
            desc: "Anti-saccades : vide le cache mémoire « en veille ». Aucune donnée perdue, Windows le reconstruit.",
            admin: true,
            long: None,
            default_on: true,
            quick: true,
            run: purge_standby,
        },
        Task {
            id: "trim",
            name: "Optimiser les SSD (TRIM)",
            desc: "Garde les SSD rapides en leur signalant l'espace libre. Sans effet sur les disques durs.",
            admin: true,
            long: Some("~1 min"),
            default_on: true,
            quick: true,
            run: retrim,
        },
        Task {
            id: "dism_cleanup",
            name: "Nettoyer les anciennes mises à jour",
            desc: "Outil officiel DISM : libère souvent plusieurs Go. Les mises à jour installées restent.",
            admin: true,
            long: Some("5 à 15 min"),
            default_on: false,
            quick: false,
            run: dism_cleanup,
        },
        Task {
            id: "sfc",
            name: "Réparer les fichiers système",
            desc: "Vérifie et répare les fichiers Windows corrompus (plantages, lenteurs inexpliquées).",
            admin: true,
            long: Some("10 à 20 min"),
            default_on: false,
            quick: false,
            run: sfc,
        },
        Task {
            id: "dism_restore",
            name: "Réparer l'image Windows",
            desc: "À lancer si la réparation des fichiers système échoue. Nécessite Internet.",
            admin: true,
            long: Some("10 à 30 min"),
            default_on: false,
            quick: false,
            run: dism_restore,
        },
        Task {
            id: "explorer",
            name: "Relancer l'Explorateur Windows",
            desc: "Débloque une barre des tâches ou un bureau figé. Les fenêtres de dossiers se fermeront.",
            admin: false,
            long: None,
            default_on: false,
            quick: false,
            run: restart_explorer,
        },
    ]
}

/// Exécute une tâche avec journalisation.
pub fn run_task(t: &Task, p: Progress) -> Result<String, String> {
    if t.admin && !sys::is_admin() {
        return Err("Droits administrateur requis".into());
    }
    let r = (t.run)(p);
    match &r {
        Ok(_) => logx::log("MAINTENANCE", t.name),
        Err(e) => logx::log("ECHEC", &format!("{} : {e}", t.name)),
    }
    r
}

/// Crée un point de restauration système (filet de sécurité supplémentaire).
pub fn restore_point() -> Result<String, String> {
    if !sys::is_admin() {
        return Err("droits administrateur requis".into());
    }
    let (ok, out) = sys::powershell(
        "Checkpoint-Computer -Description 'OptiMole' -RestorePointType 'MODIFY_SETTINGS' \
         -WarningVariable w -ErrorAction Stop 3>$null; if ($w) { 'WARN' }",
    );
    if ok && out.contains("WARN") {
        Ok("Un point de restauration récent existe déjà (Windows en autorise un par 24 h)".into())
    } else if ok {
        logx::log("RESTAURATION", "point de restauration créé");
        Ok("Point de restauration système créé".into())
    } else {
        logx::log("ECHEC", &format!("Checkpoint-Computer: {}", out.trim()));
        Err("Point de restauration non créé (protection du système désactivée sur C: ?)".into())
    }
}

/// Version console.
pub fn create_restore_point() -> bool {
    let sp = ui::spinner("Création d'un point de restauration système…");
    let r = restore_point();
    sp.finish_and_clear();
    match r {
        Ok(m) => {
            ui::ok(&m);
            true
        }
        Err(e) => {
            ui::warn(&e);
            ui::dim("Les réglages d'OptiMole restent annulables via « Annuler des optimisations ».");
            false
        }
    }
}

pub fn run(opts: &Opts, only_quick: bool) {
    ui::header("Réparation et maintenance");
    if !sys::is_admin() {
        ui::require_admin_note();
    }
    let all = tasks();
    let avail: Vec<usize> = (0..all.len()).filter(|&i| !only_quick || all[i].quick).collect();

    for &i in &avail {
        let t = &all[i];
        let mut tags = String::new();
        if t.admin {
            tags.push_str(" [admin]");
        }
        if let Some(l) = t.long {
            tags.push_str(&format!(" [{l}]"));
        }
        println!("  {} {}{}", style("•").cyan(), style(t.name).bold(), style(tags).dim());
        ui::dim(t.desc);
    }
    println!();

    let items: Vec<String> = avail.iter().map(|&i| all[i].name.to_string()).collect();
    let defaults: Vec<bool> = avail
        .iter()
        .map(|&i| all[i].default_on && (!all[i].admin || sys::is_admin()))
        .collect();
    let chosen: Vec<usize> = if opts.yes {
        avail.iter().zip(&defaults).filter(|(_, d)| **d).map(|(i, _)| *i).collect()
    } else {
        match ui::multi_select("Que voulez-vous lancer ?", &items, &defaults) {
            Some(s) => s.into_iter().map(|k| avail[k]).collect(),
            None => return,
        }
    };

    for i in chosen {
        let t = &all[i];
        if opts.dry_run {
            ui::dry(t.name);
            continue;
        }
        ui::sub(t.name);
        let pb = ui::progress(100, "");
        let r = run_task(t, &mut |f, msg| {
            pb.set_message(msg.to_string());
            if let Some(f) = f {
                pb.set_position((f * 100.0) as u64);
            }
        });
        pb.finish_and_clear();
        match r {
            Ok(m) => ui::ok(&m),
            Err(e) => ui::warn(&e),
        }
    }
}
