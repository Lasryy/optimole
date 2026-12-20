//! Moteur d'OptiMole : nettoyage, optimisation, démarrage, maintenance,
//! diagnostic et sauvegarde. Partagé par l'application fenêtrée et l'outil en ligne de commande.
//!
//! Windows et macOS : les modules gardent le même nom et la même interface. Quand le travail n'a
//! rien de commun (registre contre `defaults`, tâches planifiées contre LaunchAgents…), macOS a son
//! propre fichier dans `src/mac/` ; sinon les différences sont dans le module, derrière `cfg`.

#[cfg(not(any(windows, target_os = "macos")))]
compile_error!("OptiMole fonctionne sous Windows et macOS.");

pub mod autocare;
#[cfg_attr(target_os = "macos", path = "mac/backup.rs")]
pub mod backup;
pub mod clean;
pub mod diagnose;
pub mod diskmap;
pub mod gamesession;
pub mod i18n;
pub mod lagwatch;
pub mod logx;
#[cfg_attr(target_os = "macos", path = "mac/maintenance.rs")]
pub mod maintenance;
#[cfg_attr(target_os = "macos", path = "mac/optimize.rs")]
pub mod optimize;
pub mod procs;
pub mod safety;
#[cfg_attr(target_os = "macos", path = "mac/startup.rs")]
pub mod startup;
#[cfg_attr(target_os = "macos", path = "mac/sys.rs")]
pub mod sys;
pub mod ui;
pub mod update;

#[derive(Clone, Copy, Default)]
pub struct Opts {
    /// Aperçu : rien n'est supprimé ni modifié.
    pub dry_run: bool,
    /// Accepte les choix par défaut sans poser de question.
    pub yes: bool,
}
