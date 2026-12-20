//! Session de jeu : le temps de jouer, met en pause les applis de fond choisies (et renvoie leur
//! mémoire vers le disque), libère la mémoire en veille et active le mode performances ;
//! à la fin, tout est remis comme avant.
//!
//! Sécurité : l'état est écrit dans %LOCALAPPDATA%\OptiMole\session.json AVANT toute pause ;
//! si OptiMole se ferme brutalement, `recover()` relance les applis au démarrage suivant.
//! Les processus système, de sécurité, audio, anti-triche, pilotes et launchers ne sont jamais proposés.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::{logx, optimize, sys};

/// Ce qui dépend du système : mettre en pause, relancer, mode performances.
#[cfg(windows)]
mod os {
    use crate::{optimize, sys};

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn CloseHandle(h: isize) -> i32;
        fn K32EmptyWorkingSet(h: isize) -> i32;
    }

    #[link(name = "ntdll")]
    extern "system" {
        fn NtSuspendProcess(h: isize) -> i32;
        fn NtResumeProcess(h: isize) -> i32;
    }

    const PROCESS_SUSPEND_RESUME: u32 = 0x0800;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const PROCESS_SET_QUOTA: u32 = 0x0100;

    /// Met en pause et renvoie la mémoire de l'appli vers le disque : la RAM est libre pour le jeu.
    pub fn suspend(pid: u32) {
        unsafe {
            let h = OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
            if h != 0 {
                if NtSuspendProcess(h) == 0 {
                    K32EmptyWorkingSet(h);
                }
                CloseHandle(h);
            }
        }
    }

    pub fn resume(pid: u32) -> bool {
        unsafe {
            let h = OpenProcess(PROCESS_SUSPEND_RESUME, 0, pid);
            if h == 0 {
                return false;
            }
            let ok = NtResumeProcess(h) == 0;
            CloseHandle(h);
            ok
        }
    }

    /// Passe en « Performances élevées » ; renvoie le mode d'origine s'il a changé.
    pub fn performance_on() -> Option<String> {
        let cur = optimize::active_scheme_guid()?;
        let target = optimize::high_perf_scheme().ok()?;
        if target == cur {
            return None;
        }
        let _ = sys::run(&sys::system32("powercfg.exe"), &["/setactive", &target]);
        Some(cur)
    }

    pub fn performance_restore(plan: &str) {
        let _ = sys::run(&sys::system32("powercfg.exe"), &["/setactive", plan]);
    }

    /// Dossiers dont les processus sont des composants du système.
    pub fn system_dirs() -> Vec<String> {
        vec![crate::safety::norm(&sys::windir())]
    }
}

#[cfg(target_os = "macos")]
mod os {
    /// Met en pause (SIGSTOP) : macOS compresse puis libère la mémoire de l'appli tout seul.
    pub fn suspend(pid: u32) {
        unsafe {
            libc::kill(pid as i32, libc::SIGSTOP);
        }
    }

    pub fn resume(pid: u32) -> bool {
        unsafe { libc::kill(pid as i32, libc::SIGCONT) == 0 }
    }

    /// macOS gère seul l'énergie (Mode jeu automatique) : rien à changer.
    pub fn performance_on() -> Option<String> {
        None
    }

    pub fn performance_restore(_plan: &str) {}

    pub fn system_dirs() -> Vec<String> {
        ["/System", "/usr", "/sbin", "/bin", "/Library/Apple"].iter().map(|d| crate::safety::norm(std::path::Path::new(d))).collect()
    }
}

/// Jamais proposés : système, sécurité, audio, pilotes, périphériques, anti-triche, launchers, capture.
const NEVER: &[&str] = &[
    "system", "registry", "smss", "csrss", "wininit", "winlogon", "services", "lsass", "lsaiso", "svchost", "dwm",
    "explorer", "fontdrvhost", "sihost", "ctfmon", "taskhostw", "runtimebroker", "searchhost", "searchindexer",
    "startmenuexperiencehost", "shellexperiencehost", "textinputhost", "applicationframehost", "systemsettings",
    "audiodg", "conhost", "dllhost", "spoolsv", "wudfhost", "memory compression", "msmpeng", "nissrv",
    "securityhealthsystray", "securityhealthservice", "smartscreen", "lockapp", "widgets", "widgetservice",
    "optimole", "optimole-cli", "processgovernor", "processlasso", "nvcontainer", "nvdisplay.container",
    "nvidia broadcast", "nvidia overlay", "radeonsoftware", "amdrsserv", "rtkauduservice64", "rtkaudservice",
    "lghub", "lghub_agent", "lghub_system_tray", "razer", "razerappengine", "icue", "steam", "steamwebhelper",
    "epicgameslauncher", "eadesktop", "battle.net", "upc", "riotclientservices", "riotclientux", "vgc", "vgtray",
    "easyanticheat", "beservice", "faceit", "obs64", "obs32", "discord", "medal", "nvsphelper64", "gamebar",
    "gamebarftserver", "xboxgamebar", "ollama",
    // macOS : interface, son, réseau, sécurité, indexation
    "windowserver", "finder", "dock", "loginwindow", "kernel_task", "launchd", "coreaudiod", "systemuiserver",
    "controlcenter", "notificationcenter", "spotlight", "mds", "mds_stores", "mdworker", "coreservicesd", "cfprefsd",
    "airportd", "bluetoothd", "securityd", "trustd", "softwareupdated", "universalaccessd", "steam_osx", "steamwebhelper",
    // moteur web partagé par d'autres applis : le mettre en pause les figerait
    "msedgewebview2", "identity_helper",
];

/// Proposés cochés : synchronisation et utilitaires qui n'ont pas besoin de tourner pendant une partie.
const SUGGESTED: &[&str] = &[
    "onedrive", "dropbox", "googledrivefs", "creative cloud", "adobe desktop service", "ccxprocess", "coresync",
    "ms-teams", "teams", "slack", "skype", "zoom", "everything", "phoneexperiencehost",
];

#[derive(Clone, Debug)]
pub struct Candidate {
    pub name: String,
    pub pids: Vec<u32>,
    pub memory: u64,
    pub suggested: bool,
}

/// Applis de l'utilisateur qu'on peut mettre en pause, regroupées par nom, les plus gourmandes d'abord.
pub fn candidates() -> Vec<Candidate> {
    let mut s = System::new();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory().with_exe(sysinfo::UpdateKind::OnlyIfNotSet));
    let me = std::process::id();
    let system = os::system_dirs();
    let mut groups: BTreeMap<String, Candidate> = BTreeMap::new();
    for (pid, p) in s.processes() {
        let pid = pid.as_u32();
        if pid == me || pid <= 4 {
            continue;
        }
        let name = p.name().to_string_lossy().trim_end_matches(".exe").to_string();
        let key = name.to_lowercase();
        if NEVER.iter().any(|n| key == *n || key.starts_with(&format!("{n} "))) {
            continue;
        }
        // tout ce qui vit dans C:\Windows est un composant système
        if let Some(exe) = p.exe() {
            let exe = crate::safety::norm(exe);
            if system.iter().any(|d| crate::safety::under(&exe, d)) {
                continue;
            }
        } else {
            continue; // processus d'un autre utilisateur ou protégé : on n'y touche pas
        }
        let e = groups.entry(key.clone()).or_insert(Candidate {
            name: name.clone(),
            pids: Vec::new(),
            memory: 0,
            suggested: SUGGESTED.iter().any(|s| key.contains(s)),
        });
        e.pids.push(pid);
        e.memory += p.memory();
    }
    let mut v: Vec<Candidate> = groups.into_values().filter(|c| c.memory > 20 * 1024 * 1024).collect();
    v.sort_by(|a, b| b.memory.cmp(&a.memory));
    v
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Session {
    pub started: String,
    pub paused: Vec<(String, u32)>,
    pub previous_plan: Option<String>,
    pub available_before: u64,
}

fn file() -> std::path::PathBuf {
    logx::data_dir().join("session.json")
}

fn save(s: &Session) {
    if let Ok(j) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(file(), j);
    }
}

pub fn active() -> Option<Session> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok())
}

fn available_memory() -> u64 {
    let mut s = System::new();
    s.refresh_memory();
    s.available_memory()
}

/// Démarre la session. `names` = groupes choisis dans `candidates()`.
pub fn start(chosen: &[Candidate], purge_standby: bool, performance: bool) -> Session {
    let mut session = Session {
        started: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        available_before: available_memory(),
        ..Default::default()
    };
    // mode performances (sauf si Process Lasso gère l'alimentation)
    if performance && !optimize::process_lasso_running() {
        session.previous_plan = os::performance_on();
    }
    // l'état est enregistré avant chaque pause : rien ne reste en pause en cas de plantage
    for c in chosen {
        for &pid in &c.pids {
            session.paused.push((c.name.clone(), pid));
            save(&session);
            os::suspend(pid);
        }
    }
    if purge_standby && sys::is_admin() {
        let _ = sys::purge_standby_list();
    }
    save(&session);
    logx::log("SESSION", &format!("début : {} processus en pause", session.paused.len()));
    session
}

/// Termine la session : relance les applis et remet le mode d'alimentation.
pub fn end() -> usize {
    let Some(s) = active() else { return 0 };
    let mut resumed = 0;
    for (_, pid) in &s.paused {
        if os::resume(*pid) {
            resumed += 1;
        }
    }
    if let Some(plan) = &s.previous_plan {
        os::performance_restore(plan);
    }
    let _ = std::fs::remove_file(file());
    logx::log("SESSION", &format!("fin : {resumed} processus relancés"));
    resumed
}

/// Au démarrage : une session restée ouverte (plantage, coupure) est terminée proprement.
pub fn recover() -> bool {
    if active().is_some() {
        end();
        true
    } else {
        false
    }
}

/// Mémoire disponible maintenant (pour mesurer le gain).
pub fn available_now() -> u64 {
    available_memory()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_processes_are_never_offered() {
        let names: Vec<String> = candidates().into_iter().map(|c| c.name.to_lowercase()).collect();
        for n in ["explorer", "svchost", "csrss", "dwm", "audiodg", "steam", "discord", "vgc"] {
            assert!(!names.contains(&n.to_string()), "{n} ne doit pas être proposé");
        }
    }
}
