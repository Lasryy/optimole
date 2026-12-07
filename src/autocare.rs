//! Entretien automatique hebdomadaire et historique des nettoyages.
//!
//! - Une tâche planifiée Windows (droits normaux, jamais admin) lance `OptiMole.exe --auto` chaque dimanche
//!   à 13 h, ou dès que possible si le PC était éteint ; jamais sur batterie.
//! - `run()` fait le nettoyage sûr par défaut (cases cochées d'office, aucune appli ouverte touchée)
//!   et vide le cache DNS, puis note le résultat.
//! - L'historique (%LOCALAPPDATA%\OptiMole\stats.json) cumule l'espace libéré.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::{clean, logx, maintenance, sys};

pub const TASK: &str = "OptiMole\\Weekly care";

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Stats {
    pub total_freed: u64,
    pub cleanups: u32,
    pub first: Option<String>,
    pub last: Option<String>,
    /// Dernier entretien automatique : (date, octets libérés).
    pub last_auto: Option<(String, u64)>,
}

fn stats_file() -> std::path::PathBuf {
    logx::data_dir().join("stats.json")
}

pub fn stats() -> Stats {
    std::fs::read_to_string(stats_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Ajoute un nettoyage à l'historique.
pub fn record(freed: u64, auto: bool) {
    let _ = auto;
    let mut s = stats();
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    s.total_freed += freed;
    s.cleanups += 1;
    if s.first.is_none() {
        s.first = Some(now.clone());
    }
    s.last = Some(now.clone());
    if auto {
        s.last_auto = Some((now, freed));
    }
    if let Ok(j) = serde_json::to_string_pretty(&s) {
        let _ = std::fs::write(stats_file(), j);
    }
}

/// Note la date et le résultat du dernier entretien automatique (le total est déjà compté par le nettoyage).
fn mark_auto(freed: u64) {
    let mut s = stats();
    s.last_auto = Some((chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), freed));
    if let Ok(j) = serde_json::to_string_pretty(&s) {
        let _ = std::fs::write(stats_file(), j);
    }
}

/// Entretien silencieux (appelé par la tâche planifiée).
pub fn run() -> u64 {
    let set = clean::scan_all();
    let chosen: Vec<usize> = set
        .selectable()
        .into_iter()
        .filter(|&i| set.targets[i].default_on && (!set.targets[i].admin || sys::is_admin()))
        .filter(|&i| !matches!(set.targets[i].kind, clean::Kind::RecycleBin))
        .collect();
    let out = clean::clean_items(&set, &chosen, &mut |_, _, _| {});
    if let Some(dns) = maintenance::tasks().into_iter().find(|t| t.id == "dns") {
        let _ = maintenance::run_task(&dns, &mut |_, _| {});
    }
    mark_auto(out.freed);
    logx::log("AUTO", &format!("entretien automatique : {} libérés", crate::ui::fmt_bytes(out.freed)));
    out.freed
}

fn schtasks() -> std::path::PathBuf {
    sys::system32("schtasks.exe")
}

pub fn installed() -> bool {
    sys::run(&schtasks(), &["/Query", "/TN", TASK]).0
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Crée (ou remplace) la tâche hebdomadaire pour cet exécutable.
pub fn install(exe: &Path) -> Result<(), String> {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>OptiMole: weekly safe cleanup (caches, temporary files, DNS).</Description></RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-04T13:00:00</StartBoundary>
      <ScheduleByWeek><DaysOfWeek><Sunday /></DaysOfWeek><WeeksInterval>1</WeeksInterval></ScheduleByWeek>
    </CalendarTrigger>
  </Triggers>
  <Principals><Principal id="Author"><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <StartWhenAvailable>true</StartWhenAvailable>
    <DisallowStartIfOnBatteries>true</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>true</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT30M</ExecutionTimeLimit>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>--auto</Arguments></Exec></Actions>
</Task>
"#,
        xml_escape(&exe.display().to_string())
    );
    // schtasks attend un fichier UTF-16 avec BOM
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let path = logx::data_dir().join("weekly-care.xml");
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let p = path.display().to_string();
    let (ok, out) = sys::run(&schtasks(), &["/Create", "/TN", TASK, "/XML", &p, "/F"]);
    let _ = std::fs::remove_file(&path);
    if ok {
        logx::log("AUTO", "entretien hebdomadaire activé");
        Ok(())
    } else {
        Err(out.trim().to_string())
    }
}

pub fn remove() -> Result<(), String> {
    let (ok, out) = sys::run(&schtasks(), &["/Delete", "/TN", TASK, "/F"]);
    if ok {
        logx::log("AUTO", "entretien hebdomadaire désactivé");
        Ok(())
    } else {
        Err(out.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_xml_escapes_paths() {
        assert_eq!(xml_escape(r#"C:\A & B\<x>"#), r"C:\A &amp; B\&lt;x&gt;");
    }
}
