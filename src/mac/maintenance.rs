//! Réparation et entretien macOS : les outils du système, rien d'autre. Les actions qui demandent les
//! droits d'administration passent par la fenêtre de mot de passe de macOS.
//! Même interface que la version Windows.

use console::style;
use std::path::Path;

use crate::i18n::{tr, trc};
use crate::{logx, sys, ui, Opts};

pub type Progress<'a> = &'a mut dyn FnMut(Option<f32>, &str);

pub struct Task {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub admin: bool,
    pub long: Option<&'static str>,
    pub default_on: bool,
    /// Fait partie de l'entretien rapide (sans risque, moins d'une minute).
    pub quick: bool,
    pub run: fn(Progress) -> Result<String, String>,
}

fn flush_dns(p: Progress) -> Result<String, String> {
    p(None, tr("Vidage du cache DNS…", "Flushing the DNS cache…"));
    sys::run_admin("/usr/bin/dscacheutil -flushcache; /usr/bin/killall -HUP mDNSResponder")?;
    Ok(tr("Cache DNS vidé", "DNS cache flushed").into())
}

fn purge_memory(p: Progress) -> Result<String, String> {
    p(None, tr("Libération de la mémoire inactive…", "Freeing inactive memory…"));
    sys::purge_standby_list()?;
    Ok(tr("Mémoire inactive libérée", "Inactive memory freed").into())
}

fn periodic(p: Progress) -> Result<String, String> {
    p(None, tr("Scripts d'entretien de macOS (journaux, bases temporaires)…", "macOS maintenance scripts (logs, temporary databases)…"));
    sys::run_admin("/usr/sbin/periodic daily weekly monthly")?;
    Ok(tr("Entretien de macOS terminé", "macOS maintenance finished").into())
}

fn quicklook(p: Progress) -> Result<String, String> {
    p(None, tr("Réinitialisation des aperçus…", "Resetting previews…"));
    let (ok, out) = sys::run(Path::new("/usr/bin/qlmanage"), &["-r", "cache"]);
    if ok {
        Ok(tr("Cache des aperçus réinitialisé", "Preview cache reset").into())
    } else {
        Err(out.trim().to_string())
    }
}

fn restart_finder(p: Progress) -> Result<String, String> {
    p(None, tr("Redémarrage du Finder et du Dock…", "Restarting Finder and the Dock…"));
    let _ = sys::run(Path::new("/usr/bin/killall"), &["Finder"]);
    let _ = sys::run(Path::new("/usr/bin/killall"), &["Dock"]);
    Ok(tr("Finder et Dock redémarrés", "Finder and Dock restarted").into())
}

fn verify_disk(p: Progress) -> Result<String, String> {
    p(None, tr("Vérification du disque de démarrage (lecture seule)…", "Checking the startup disk (read-only)…"));
    let out = sys::run_admin("/usr/sbin/diskutil verifyVolume /")?;
    if out.to_lowercase().contains("appears to be ok") || out.contains("OK") {
        Ok(tr("Le disque est en bon état", "The disk is in good shape").into())
    } else {
        Ok(tr("Vérification terminée : voir le journal", "Check finished: see the log").into())
    }
}

fn spotlight(p: Progress) -> Result<String, String> {
    p(None, tr("Reconstruction de l'index Spotlight…", "Rebuilding the Spotlight index…"));
    sys::run_admin("/usr/bin/mdutil -E /")?;
    Ok(tr("Index Spotlight en reconstruction (en arrière-plan)", "Spotlight index rebuilding (in the background)").into())
}

pub fn tasks() -> Vec<Task> {
    vec![
        Task {
            id: "dns",
            name: tr("Vider le cache DNS", "Flush the DNS cache"),
            desc: tr("Corrige les sites qui ne chargent pas ou mal.", "Fixes websites that won't load or load slowly."),
            admin: true,
            long: None,
            default_on: true,
            quick: true,
            run: flush_dns,
        },
        Task {
            id: "purge",
            name: tr("Libérer la mémoire inactive", "Free inactive memory"),
            desc: tr("Anti-saccades : vide la mémoire que macOS garde « au cas où ». Rien n'est perdu.", "Anti-stutter: empties memory macOS keeps “just in case”. Nothing is lost."),
            admin: true,
            long: None,
            default_on: true,
            quick: true,
            run: purge_memory,
        },
        Task {
            id: "periodic",
            name: tr("Scripts d'entretien de macOS", "macOS maintenance scripts"),
            desc: tr("Les tâches de nettoyage que macOS lance normalement la nuit : journaux, bases temporaires.", "The cleanup jobs macOS normally runs at night: logs, temporary databases."),
            admin: true,
            long: Some("~1 min"),
            default_on: false,
            quick: false,
            run: periodic,
        },
        Task {
            id: "quicklook",
            name: tr("Réinitialiser les aperçus", "Reset previews"),
            desc: tr("Répare les vignettes et les aperçus (barre d'espace) qui ne s'affichent plus.", "Fixes thumbnails and Quick Look previews that no longer show."),
            admin: false,
            long: None,
            default_on: false,
            quick: false,
            run: quicklook,
        },
        Task {
            id: "finder",
            name: tr("Redémarrer le Finder et le Dock", "Restart Finder and the Dock"),
            desc: tr("Débloque le bureau, le Dock ou un Finder figé. Les fenêtres se rouvrent seules.", "Unfreezes the desktop, the Dock or a stuck Finder; their windows reopen by themselves."),
            admin: false,
            long: None,
            default_on: false,
            quick: false,
            run: restart_finder,
        },
        Task {
            id: "verify",
            name: tr("Vérifier le disque", "Check the disk"),
            desc: tr("Contrôle en lecture seule du disque de démarrage, comme l'Utilitaire de disque.", "Read-only check of the startup disk, like Disk Utility."),
            admin: true,
            long: Some("~5 min"),
            default_on: false,
            quick: false,
            run: verify_disk,
        },
        Task {
            id: "spotlight",
            name: tr("Reconstruire l'index Spotlight", "Rebuild the Spotlight index"),
            desc: tr("Seulement si la recherche ne trouve plus vos fichiers : l'indexation reprend en arrière-plan.", "Only if search no longer finds your files: indexing restarts in the background."),
            admin: true,
            long: Some(tr("plusieurs heures", "several hours")),
            default_on: false,
            quick: false,
            run: spotlight,
        },
    ]
}

pub fn run_task(t: &Task, p: Progress) -> Result<String, String> {
    let r = (t.run)(p);
    match &r {
        Ok(m) => logx::log("MAINTENANCE", &format!("{} : {m}", t.name)),
        Err(e) => logx::log("ECHEC", &format!("{} : {e}", t.name)),
    }
    r
}

/// Instantané local Time Machine avant les réglages (l'équivalent du point de restauration).
pub fn restore_point() -> Result<String, String> {
    match sys::run_admin("/usr/bin/tmutil localsnapshot") {
        Ok(_) => {
            logx::log("RESTAURATION", "instantané Time Machine créé");
            Ok(tr("Instantané Time Machine créé", "Time Machine snapshot created").into())
        }
        Err(e) => Err(format!("{} ({e})", tr("Instantané non créé", "Snapshot not created"))),
    }
}

/// Version console.
pub fn create_restore_point() -> bool {
    match restore_point() {
        Ok(m) => {
            ui::ok(&m);
            true
        }
        Err(e) => {
            ui::warn(&e);
            false
        }
    }
}

pub fn run(opts: &Opts, only_quick: bool) {
    ui::header(trc("Réparation et entretien", "Repair and maintenance"));
    let all = tasks();
    let avail: Vec<usize> = (0..all.len()).filter(|&i| !only_quick || all[i].quick).collect();
    for &i in &avail {
        let t = &all[i];
        let tag = if t.admin { " [admin]" } else { "" };
        println!("  {} {}{}", style("•").cyan(), style(t.name).bold(), style(tag).dim());
        ui::dim(t.desc);
    }
    let items: Vec<String> = avail.iter().map(|&i| all[i].name.to_string()).collect();
    let defaults: Vec<bool> = avail.iter().map(|&i| all[i].default_on).collect();
    let chosen: Vec<usize> = if opts.yes {
        avail.iter().zip(&defaults).filter(|(_, d)| **d).map(|(i, _)| *i).collect()
    } else {
        match ui::multi_select(trc("Que voulez-vous lancer ?", "What do you want to run?"), &items, &defaults) {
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
        let r = run_task(t, &mut |_, msg| ui::dim(msg));
        match r {
            Ok(m) => ui::ok(&m),
            Err(e) => ui::warn(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let t = tasks();
        let mut ids: Vec<_> = t.iter().map(|x| x.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), t.len());
    }
}
