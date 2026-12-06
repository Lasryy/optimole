//! OptiMole — application fenêtrée (double-clic).
//! L'outil en ligne de commande est `optimole-cli.exe`.

#![windows_subsystem = "windows"]

mod gui;

fn main() -> eframe::Result {
    gui::run()
}
