//! OptiMole — application fenêtrée (double-clic).
//! L'outil en ligne de commande est `optimole-cli.exe`.

#![windows_subsystem = "windows"]

mod gui;

fn main() -> eframe::Result {
    // Une erreur inattendue est notée dans le journal (l'appli n'a pas de console pour l'afficher).
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        optimole::logx::log("PLANTAGE", &format!("{msg} ({place})"));
    }));
    // Entretien silencieux lancé par la tâche planifiée : aucune fenêtre.
    if std::env::args().any(|a| a == "--auto") {
        optimole::autocare::run();
        return Ok(());
    }
    gui::run()
}
