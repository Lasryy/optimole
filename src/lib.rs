//! Moteur d'OptiMole : nettoyage, optimisation, démarrage, maintenance,
//! diagnostic et sauvegarde. Partagé par l'application fenêtrée
//! (`OptiMole.exe`) et l'outil en ligne de commande (`optimole-cli.exe`).

pub mod autocare;
pub mod backup;
pub mod clean;
pub mod diagnose;
pub mod diskmap;
pub mod gamesession;
pub mod i18n;
pub mod logx;
pub mod maintenance;
pub mod optimize;
pub mod procs;
pub mod safety;
pub mod startup;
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
