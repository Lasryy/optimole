//! « Pourquoi mon PC rame ? » : analyse en lecture seule (rien n'est modifié)
//! et recommandations concrètes.

use crate::i18n::{tr, trc};
use console::style;
use std::collections::HashMap;
use std::time::Duration;
use sysinfo::{DiskKind, Disks, ProcessRefreshKind, ProcessesToUpdate, System};

#[cfg(windows)]
use crate::optimize;
use crate::{startup, sys, ui};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Sev {
    Ok,
    Info,
    Warn,
    Bad,
}

/// Page de l'application qui règle le problème.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goto {
    Clean,
    Optimize,
    Startup,
    Repair,
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub sev: Sev,
    pub title: String,
    pub fix: Option<String>,
    pub goto: Option<Goto>,
}

fn f(sev: Sev, title: impl Into<String>, fix: Option<&str>, goto: Option<Goto>) -> Finding {
    Finding { sev, title: title.into(), fix: fix.map(String::from), goto }
}

#[derive(Clone, Debug)]
pub struct DiskInfo {
    pub mount: String,
    pub kind: &'static str,
    pub free: u64,
    pub total: u64,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub os: String,
    pub cpu_name: String,
    pub threads: usize,
    pub cpu_pct: f32,
    pub ram_pct: u32,
    pub ram_total: u64,
    pub ram_used: u64,
    pub disks: Vec<DiskInfo>,
    pub uptime_days: u64,
    pub startup_count: usize,
    pub junk: u64,
    /// (nom, mémoire, nombre de processus)
    pub top_mem: Vec<(String, u64, u32)>,
    /// (nom, % CPU)
    pub top_cpu: Vec<(String, f32)>,
    pub findings: Vec<Finding>,
    pub score: u32,
}

fn dir_size(dir: &std::path::Path, budget: &mut u32) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                if *budget == 0 {
                    return total;
                }
                *budget -= 1;
                if let Ok(md) = std::fs::symlink_metadata(e.path()) {
                    if crate::safety::is_reparse(&md) {
                        continue;
                    }
                    if md.is_dir() {
                        stack.push(e.path());
                    } else {
                        total += md.len();
                    }
                }
            }
        }
    }
    total
}

fn json_str(v: &serde_json::Value, k: &str) -> String {
    match v.get(k) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

#[cfg(windows)]
fn hklm_key_exists(path: &str) -> bool {
    winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(path).is_ok()
}

/// Collecte toutes les mesures (≈ 3 à 5 s). Lecture seule.
pub fn collect() -> Report {
    use Goto::*;
    let mut out: Vec<Finding> = Vec::new();

    // ── CPU / RAM / processus (2 mesures espacées d'1 s pour le CPU)
    let mut s = System::new();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    s.refresh_cpu_usage();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    std::thread::sleep(Duration::from_millis(1000));
    s.refresh_cpu_usage();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    s.refresh_memory();
    let ncpu = s.cpus().len().max(1) as f32;

    let mut by_name: HashMap<String, (f32, u64, u32)> = HashMap::new();
    for p in s.processes().values() {
        let n = p.name().to_string_lossy().to_string();
        let key = n.trim_end_matches(".exe").to_string();
        if key.to_lowercase().contains("idle") {
            continue;
        }
        let e = by_name.entry(key).or_insert((0.0, 0, 0));
        e.0 += p.cpu_usage() / ncpu;
        e.1 += p.memory();
        e.2 += 1;
    }
    let cpu = s.global_cpu_usage();
    let total = s.total_memory().max(1);
    let avail = s.available_memory();
    let used = total.saturating_sub(avail);
    let used_pct = (used as f64 / total as f64 * 100.0) as u32;

    let disks_raw = Disks::new_with_refreshed_list();

    // ── Santé disques + pilotes GPU (PowerShell, lecture seule)
    #[cfg(target_os = "macos")]
    let hw = serde_json::Value::Null;
    #[cfg(windows)]
    let (_, json) = sys::powershell(
        "$d=@(Get-PhysicalDisk | Select-Object FriendlyName,MediaType,HealthStatus); \
         $g=@(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,@{n='DriverDate';e={if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}}}); \
         @{disks=$d;gpus=$g} | ConvertTo-Json -Depth 3 -Compress",
    );
    #[cfg(windows)]
    let hw: serde_json::Value = serde_json::from_str(json.trim()).unwrap_or(serde_json::Value::Null);

    // ── Fichiers inutiles (estimation rapide, plafonnée)
    let mut budget = 200_000u32;
    let mut junk = 0u64;
    #[cfg(target_os = "macos")]
    {
        let home = sys::home();
        for p in [home.join("Library/Caches"), home.join("Library/Logs"), home.join("Library/Developer/Xcode/DerivedData")] {
            junk += dir_size(&p, &mut budget);
        }
        if let Some(t) = sys::env_path("TMPDIR") {
            junk += dir_size(&t, &mut budget);
        }
    }
    #[cfg(windows)]
    if let Some(t) = sys::env_path("TEMP") {
        junk += dir_size(&t, &mut budget);
    }
    #[cfg(windows)]
    if let Some(l) = sys::env_path("LOCALAPPDATA") {
        for sub in [
            r"Microsoft\Windows\INetCache",
            r"Google\Chrome\User Data\Default\Cache",
            r"Microsoft\Edge\User Data\Default\Cache",
            r"BraveSoftware\Brave-Browser\User Data\Default\Cache",
            r"Steam\htmlcache\Default\Cache",
            "CrashDumps",
        ] {
            junk += dir_size(&l.join(sub), &mut budget);
        }
    }

    // ───────── Constats ─────────
    let up_days = sys::uptime_secs() / 86_400;
    if cfg!(target_os = "macos") {
        if up_days >= 7 {
            out.push(f(Sev::Info, crate::i18n::trf("Mac allumé depuis {0} jours", "Mac on for {0} days", &[&up_days]),
                Some(tr("Un redémarrage de temps en temps libère la mémoire et applique les mises à jour.", "Restarting now and then frees memory and applies updates.")), None));
        } else {
            out.push(f(Sev::Ok, tr("Redémarré récemment", "Restarted recently"), None, None));
        }
    } else if up_days >= 7 {
        out.push(f(Sev::Warn, crate::i18n::trf("PC allumé depuis {0} jours sans vrai redémarrage", "PC on for {0} days without a real restart", &[&up_days]),
            Some(tr("Faites « Redémarrer » (et non « Arrêter » : avec le Démarrage rapide, l'arrêt ne vide pas la mémoire).", "Use “Restart”, not “Shut down”: with Fast Startup, shutting down doesn't clear memory.")), None));
    } else if up_days >= 3 {
        out.push(f(Sev::Info, crate::i18n::trf("PC allumé depuis {0} jours", "PC on for {0} days", &[&up_days]), Some(tr("Un redémarrage par semaine garde Windows fluide.", "Restarting once a week keeps Windows smooth.")), None));
    } else {
        out.push(f(Sev::Ok, tr("Redémarré récemment", "Restarted recently"), None, None));
    }
    #[cfg(windows)]
    if hklm_key_exists(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired")
        || hklm_key_exists(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending")
    {
        out.push(f(Sev::Warn, tr("Une mise à jour Windows attend un redémarrage", "A Windows update is waiting for a restart"),
            Some(tr("Redémarrez pour terminer l'installation (elle consomme des ressources en attendant).", "Restart to finish installing it (it uses resources while it waits).")), None));
    }

    let ram = crate::i18n::trf("Mémoire utilisée : {0} % de {1}", "Memory in use: {0}% of {1}", &[&used_pct, &ui::fmt_bytes(total)]);
    if used_pct >= 85 {
        out.push(f(Sev::Bad, ram, Some(tr("Fermez les programmes gourmands ; libérez la mémoire en veille.", "Close heavy programs and free standby memory.")), Some(Repair)));
    } else if used_pct >= 70 {
        out.push(f(Sev::Warn, ram, Some(tr("Désactivez les programmes inutiles au démarrage.", "Turn off startup programs you don't need.")), Some(Startup)));
    } else {
        out.push(f(Sev::Ok, ram, None, None));
    }
    if total < 8 * 1024 * 1024 * 1024 && cfg!(windows) {
        out.push(f(Sev::Info, tr("Moins de 8 Go de mémoire vive", "Less than 8 GB of RAM"), Some(tr("Pour Windows 11 + navigateur + jeux, 16 Go sont recommandés.", "For Windows 11 plus a browser and games, 16 GB is recommended.")), None));
    }

    let cpu_t = crate::i18n::trf("Processeur utilisé : {0} %", "CPU in use: {0}%", &[&format!("{:.0}", cpu)]);
    if cpu >= 80.0 {
        out.push(f(Sev::Bad, cpu_t, Some(tr("Un programme monopolise le processeur (voir les plus gourmands).", "One program is hogging the CPU (see the heaviest ones).")), None));
    } else if cpu >= 50.0 {
        out.push(f(Sev::Warn, cpu_t, None, None));
    } else {
        out.push(f(Sev::Ok, cpu_t, None, None));
    }

    let sysdrive = sys::system_drive();
    let mut disks = Vec::new();
    for d in disks_raw.list() {
        if d.is_removable() || d.total_space() == 0 || !sys::is_user_volume(d.mount_point()) {
            continue;
        }
        let mp = d.mount_point().display().to_string();
        let free_pct = d.available_space() as f64 / d.total_space() as f64 * 100.0;
        let kind = match d.kind() {
            DiskKind::SSD => "SSD",
            DiskKind::HDD => tr("Disque dur", "Hard drive"),
            _ => tr("Disque", "Drive"),
        };
        disks.push(DiskInfo { mount: mp.clone(), kind, free: d.available_space(), total: d.total_space() });
        let t = format!("{} {} — {} {} {} ({:.0} %)", tr("Disque", "Drive"), mp.trim_end_matches('\\'), ui::fmt_bytes(d.available_space()), tr("libres sur", "free of"), ui::fmt_bytes(d.total_space()), free_pct);
        if free_pct < 10.0 && cfg!(target_os = "macos") {
            out.push(f(Sev::Bad, t, Some(tr("Disque presque plein : macOS ralentit fortement. Lancez le nettoyage.", "Drive almost full: macOS slows down badly. Run a cleanup.")), Some(Clean)));
        } else if free_pct < 10.0 {
            out.push(f(Sev::Bad, t, Some(tr("Disque presque plein : Windows ralentit fortement. Lancez le nettoyage.", "Drive almost full: Windows slows down badly. Run a cleanup.")), Some(Clean)));
        } else if free_pct < 20.0 {
            out.push(f(Sev::Warn, t, Some(tr("Gardez au moins 15-20 % d'espace libre.", "Keep at least 15–20% free space.")), Some(Clean)));
        } else {
            out.push(f(Sev::Ok, t, None, None));
        }
        if cfg!(windows) && d.kind() == DiskKind::HDD && crate::safety::norm(d.mount_point()) == crate::safety::norm(&sysdrive) {
            out.push(f(Sev::Warn, tr("Windows est installé sur un disque dur mécanique", "Windows is installed on a mechanical hard drive"),
                Some(tr("Passer à un SSD est de loin l'amélioration la plus efficace (démarrage x3 à x5).", "Moving to an SSD is by far the best upgrade (3–5× faster startup).")), None));
        }
    }
    if let Some(list) = hw.get("disks").and_then(|d| d.as_array()) {
        for d in list {
            let health = json_str(d, "HealthStatus");
            let healthy = health == "0" || health.eq_ignore_ascii_case("healthy") || health.is_empty();
            if !healthy {
                out.push(f(Sev::Bad, crate::i18n::trf("Disque « {0} » en mauvaise santé ({1})", "Drive “{0}” is unhealthy ({1})", &[&json_str(d, "FriendlyName"), &health]),
                    Some(tr("Sauvegardez vos données MAINTENANT : un disque défaillant ralentit tout et risque la perte de fichiers.", "Back up your data NOW: a failing drive slows everything down and can lose files.")), None));
            }
        }
    }

    if let Some(list) = hw.get("gpus").and_then(|d| d.as_array()) {
        let today = chrono::Local::now().date_naive();
        for g in list {
            let name = json_str(g, "Name");
            let lname = name.to_lowercase();
            if lname.contains("basic display") || lname.contains("microsoft basic") {
                out.push(f(Sev::Bad, crate::i18n::trf("Aucun vrai pilote graphique ({0})", "No real graphics driver ({0})", &[&name]), Some(tr("Installez le pilote de votre carte graphique (NVIDIA/AMD/Intel).", "Install your graphics card driver (NVIDIA/AMD/Intel).")), None));
                continue;
            }
            if let Ok(date) = chrono::NaiveDate::parse_from_str(&json_str(g, "DriverDate"), "%Y-%m-%d") {
                if (today - date).num_days() > 365 && !lname.contains("virtual") && !lname.contains("parsec") {
                    out.push(f(Sev::Info, crate::i18n::trf("Pilote graphique de plus d'un an : {0}", "Graphics driver over a year old: {0}", &[&name]),
                        Some(tr("Mettez-le à jour (NVIDIA App / AMD Adrenalin / Intel) : gains de FPS et moins de saccades.", "Update it (NVIDIA App / AMD Adrenalin / Intel): more FPS and less stutter.")), None));
                }
            }
        }
    }

    #[cfg(windows)]
    let paging = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
        .and_then(|k| k.get_value::<Vec<String>, _>("PagingFiles"))
        .unwrap_or_else(|_| vec!["?".into()]);
    #[cfg(windows)]
    if paging.iter().all(|p| p.trim().is_empty()) {
        out.push(f(Sev::Bad, tr("Mémoire virtuelle (fichier d'échange) désactivée", "Virtual memory (page file) is turned off"),
            Some(tr("Réactivez-la : Paramètres système avancés › Performances › Mémoire virtuelle › « Gestion automatique ».", "Turn it back on: Advanced system settings › Performance › Virtual memory › “Automatically manage”.")), None));
    }

    let n = startup::count_enabled();
    if n > 10 {
        out.push(f(Sev::Warn, crate::i18n::trf("{0} programmes se lancent au démarrage", "{0} programs launch at startup", &[&n]), Some(tr("Désactivez ceux dont vous n'avez pas besoin.", "Turn off the ones you don't need.")), Some(Startup)));
    } else if n > 5 {
        out.push(f(Sev::Info, crate::i18n::trf("{0} programmes se lancent au démarrage", "{0} programs launch at startup", &[&n]), Some(tr("Quelques-uns peuvent sûrement être désactivés.", "A few can probably be turned off.")), Some(Startup)));
    } else {
        out.push(f(Sev::Ok, crate::i18n::trf("{0} programmes au démarrage", "{0} startup programs", &[&n]), None, None));
    }

    #[cfg(target_os = "macos")]
    {
        let (_, pm) = sys::run(std::path::Path::new("/usr/bin/pmset"), &["-g"]);
        if pm.lines().any(|l| l.split_whitespace().collect::<Vec<_>>() == ["lowpowermode", "1"]) {
            out.push(f(Sev::Info, tr("Mode économie d'énergie actif", "Low Power Mode is on"),
                Some(tr("Le Mac ralentit pour économiser la batterie : désactivez-le dans Réglages › Batterie pour jouer.", "The Mac slows down to save battery: turn it off in Settings › Battery to play games.")), None));
        } else {
            out.push(f(Sev::Ok, tr("Mode d'alimentation adapté", "Power plan is fine"), None, None));
        }
    }
    #[cfg(windows)]
    let (_, pw) = sys::run(&sys::system32("powercfg.exe"), &["/getactivescheme"]);
    #[cfg(windows)]
    match sys::find_guid(&pw).as_deref() {
        Some("a1841308-3541-4fab-bc81-f71556f20b4a") => out.push(f(Sev::Bad, tr("Mode « Économie d'énergie » actif", "“Power saver” mode is on"),
            Some(tr("Le processeur est bridé en permanence.", "The CPU is permanently throttled.")), Some(Optimize))),
        Some("381b4222-f694-41f0-9685-ff5bb260df2e") if !sys::has_battery() => out.push(f(Sev::Info, tr("Mode d'alimentation « Utilisation normale »", "“Balanced” power plan"),
            Some(tr("Sur un PC fixe, « Performances élevées » réduit la latence.", "On a desktop PC, “High performance” lowers latency.")), Some(Optimize))),
        _ => out.push(f(Sev::Ok, tr("Mode d'alimentation adapté", "Power plan is fine"), None, None)),
    }

    #[cfg(windows)]
    if let Some(t) = optimize::catalog().iter().find(|t| t.id == "game_dvr_off") {
        if optimize::is_applied(t) == Some(false) {
            out.push(f(Sev::Warn, tr("Enregistrement en arrière-plan de la Xbox Game Bar actif", "Xbox Game Bar background recording is on"), Some(tr("Peut coûter des FPS en jeu.", "Can cost FPS in games.")), Some(Optimize)));
        }
    }

    if junk > 1024 * 1024 * 1024 {
        out.push(f(Sev::Warn, crate::i18n::trf("Environ {0} de fichiers temporaires et caches", "About {0} of temporary files and caches", &[&ui::fmt_bytes(junk)]), Some(tr("Libérez cet espace avec le nettoyage.", "Free that space with a cleanup.")), Some(Clean)));
    } else if junk > 0 {
        out.push(f(Sev::Ok, crate::i18n::trf("Fichiers temporaires : {0} (raisonnable)", "Temporary files: {0} (reasonable)", &[&ui::fmt_bytes(junk)]), None, None));
    }
    if let Some((rb, _)) = sys::recycle_bin_info() {
        if rb > 5 * 1024 * 1024 * 1024 {
            out.push(f(Sev::Info, crate::i18n::trf("La corbeille contient {0}", "The Recycle Bin holds {0}", &[&ui::fmt_bytes(rb)]), Some(tr("Videz-la si vous n'en avez plus besoin.", "Empty it if you no longer need its contents.")), Some(Clean)));
        }
    }
    if sysdrive.join("Windows.old").is_dir() {
        out.push(f(Sev::Info, tr("Ancienne installation de Windows présente (Windows.old)", "An old Windows installation is present (Windows.old)"),
            Some(tr("Si tout fonctionne : Paramètres › Système › Stockage › Fichiers temporaires › « Installation précédente de Windows ».", "If everything works: Settings › System › Storage › Temporary files › “Previous Windows installation”.")), None));
    }

    let mut score: i32 = 100;
    for x in &out {
        score -= match x.sev {
            Sev::Bad => 20,
            Sev::Warn => 8,
            Sev::Info => 2,
            Sev::Ok => 0,
        };
    }
    out.sort_by(|a, b| b.sev.cmp(&a.sev));

    let mut v: Vec<(String, (f32, u64, u32))> = by_name.into_iter().collect();
    v.sort_by(|a, b| b.1 .1.cmp(&a.1 .1));
    let top_mem = v.iter().take(6).map(|(n, (_, m, c))| (n.clone(), *m, *c)).collect();
    v.sort_by(|a, b| b.1 .0.partial_cmp(&a.1 .0).unwrap_or(std::cmp::Ordering::Equal));
    let top_cpu = v.iter().take(5).filter(|(_, (c, _, _))| *c >= 0.5).map(|(n, (c, _, _))| (n.clone(), *c)).collect();

    Report {
        os: System::long_os_version().unwrap_or_default(),
        cpu_name: s.cpus().first().map(|c| c.brand().trim().to_string()).unwrap_or_default(),
        threads: s.cpus().len(),
        cpu_pct: cpu,
        ram_pct: used_pct,
        ram_total: total,
        ram_used: used,
        disks,
        uptime_days: up_days,
        startup_count: n,
        junk,
        top_mem,
        top_cpu,
        findings: out,
        score: score.clamp(0, 100) as u32,
    }
}

/// Affichage console.
pub fn print(r: &Report) {
    ui::sub(trc("Système", "System"));
    ui::dim(&r.os);
    ui::dim(&format!("{} ({} threads)", r.cpu_name, r.threads));
    println!();
    for x in &r.findings {
        let icon = match x.sev {
            Sev::Bad => style("✗").red().bold(),
            Sev::Warn => style("!").yellow().bold(),
            Sev::Info => style("•").cyan(),
            Sev::Ok => style("✓").green(),
        };
        println!("  {icon} {}", x.title);
        if let Some(fx) = &x.fix {
            println!("    {} {}", style("→").dim(), style(fx).dim());
        }
    }
    println!();
    ui::sub(trc("Programmes les plus gourmands", "Heaviest programs"));
    println!("  {}", style(trc("Mémoire", "Memory")).dim());
    for (name, mem, cnt) in &r.top_mem {
        let c = if *cnt > 1 { format!(" ×{cnt}") } else { String::new() };
        println!("  {:<28} {:>10}", format!("{name}{c}"), ui::fmt_bytes(*mem));
    }
    println!("  {}", style(trc("Processeur", "Processor")).dim());
    for (name, c) in &r.top_cpu {
        let pct = format!("{c:.1}");
        println!("  {:<28} {:>9} %", name, if crate::i18n::is_fr() { pct.replace('.', ",") } else { pct });
    }
    println!();
    let sc = match r.score {
        80..=100 => style(format!("{}/100", r.score)).green().bold(),
        55..=79 => style(format!("{}/100", r.score)).yellow().bold(),
        _ => style(format!("{}/100", r.score)).red().bold(),
    };
    println!("  {} {sc}", trc("Note de santé :", "Health score:"));
}

pub struct Summary {
    pub score: u32,
    pub findings: Vec<Finding>,
}

pub fn run() -> Summary {
    ui::header(trc("Analyse : qu'est-ce qui ralentit le PC ?", "Analysis: what is slowing the PC down?"));
    ui::dim(trc("Lecture seule : rien n'est modifié pendant l'analyse.", "Read-only: nothing is changed during the analysis."));
    let sp = ui::spinner(trc("Mesure du processeur, de la mémoire et des disques…", "Measuring processor, memory and drives…"));
    let r = collect();
    sp.finish_and_clear();
    print(&r);
    Summary { score: r.score, findings: r.findings }
}
