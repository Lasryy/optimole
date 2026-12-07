//! OptiMole — application fenêtrée (double-clic).
//! L'outil en ligne de commande est `optimole-cli.exe`.

#![windows_subsystem = "windows"]

mod gui;

fn main() -> eframe::Result {
    // Entretien silencieux lancé par la tâche planifiée : aucune fenêtre.
    if std::env::args().any(|a| a == "--auto") {
        optimole::autocare::run();
        return Ok(());
    }
    gui::run()
}
