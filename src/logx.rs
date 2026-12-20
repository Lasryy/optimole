//! Journal des opérations : %LOCALAPPDATA%\OptiMole\logs\optimole-AAAA-MM-JJ.log

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    // Windows : %LOCALAPPDATA% ; macOS : ~/Library/Application Support
    #[cfg(windows)]
    let base = crate::sys::env_path("LOCALAPPDATA").unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "macos")]
    let base = crate::sys::home().join("Library/Application Support");
    let d = base.join("OptiMole");
    let _ = fs::create_dir_all(&d);
    d
}

pub fn log_path() -> PathBuf {
    let d = data_dir().join("logs");
    let _ = fs::create_dir_all(&d);
    d.join(format!("optimole-{}.log", chrono::Local::now().format("%Y-%m-%d")))
}

/// Ajoute une ligne au journal (les erreurs d'écriture sont ignorées :
/// le journal ne doit jamais bloquer une opération).
pub fn log(action: &str, detail: &str) {
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_path()) {
        let _ = writeln!(
            f,
            "{} [{}] {}",
            chrono::Local::now().format("%H:%M:%S"),
            action,
            detail
        );
    }
}
