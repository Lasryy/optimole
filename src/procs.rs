//! Détection des programmes en cours d'exécution : on ne vide jamais le cache
//! d'une application ouverte (risque de corruption / perte d'état).

use std::collections::HashSet;
use std::path::PathBuf;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub struct Running {
    names: HashSet<String>,
    exes: Vec<PathBuf>,
}

impl Running {
    pub fn snapshot() -> Self {
        let mut sys = System::new();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        let mut names = HashSet::new();
        let mut exes = Vec::new();
        for p in sys.processes().values() {
            let n = p.name().to_string_lossy().to_lowercase();
            names.insert(n.trim_end_matches(".exe").to_string());
            if let Some(e) = p.exe() {
                exes.push(e.to_path_buf());
            }
        }
        Running { names, exes }
    }

    /// Renvoie le premier processus de la liste qui tourne.
    pub fn any<'a>(&self, procs: &[&'a str]) -> Option<&'a str> {
        procs
            .iter()
            .find(|p| self.names.contains(&p.to_lowercase()))
            .copied()
    }

    pub fn is_running(&self, name: &str) -> bool {
        self.names.contains(&name.to_lowercase())
    }

    /// Un programme tourne-t-il depuis ce dossier ? (ex. installeur NVIDIA)
    pub fn runs_from(&self, dir: &std::path::Path) -> bool {
        let d = crate::safety::norm(dir);
        self.exes
            .iter()
            .any(|e| crate::safety::under(&crate::safety::norm(e), &d))
    }
}
