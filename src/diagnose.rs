//! « Pourquoi mon PC rame ? » : analyse en lecture seule (rien n'est modifié)
//! et recommandations concrètes.

use console::style;
use std::collections::HashMap;
use std::time::Duration;
use sysinfo::{DiskKind, Disks, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::{optimize, startup, sys, ui};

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
    let (_, json) = sys::powershell(
        "$d=@(Get-PhysicalDisk | Select-Object FriendlyName,MediaType,HealthStatus); \
         $g=@(Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,@{n='DriverDate';e={if($_.DriverDate){$_.DriverDate.ToString('yyyy-MM-dd')}}}); \
         @{disks=$d;gpus=$g} | ConvertTo-Json -Depth 3 -Compress",
    );
    let hw: serde_json::Value = serde_json::from_str(json.trim()).unwrap_or(serde_json::Value::Null);

    // ── Fichiers inutiles (estimation rapide, plafonnée)
    let mut budget = 200_000u32;
    let mut junk = 0u64;
    if let Some(t) = sys::env_path("TEMP") {
        junk += dir_size(&t, &mut budget);
    }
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
    if up_days >= 7 {
        out.push(f(Sev::Warn, format!("PC allumé depuis {up_days} jours sans vrai redémarrage"),
            Some("Faites « Redémarrer » (et non « Arrêter » : avec le Démarrage rapide, l'arrêt ne vide pas la mémoire)."), None));
    } else if up_days >= 3 {
        out.push(f(Sev::Info, format!("PC allumé depuis {up_days} jours"), Some("Un redémarrage par semaine garde Windows fluide."), None));
    } else {
        out.push(f(Sev::Ok, "Redémarré récemment", None, None));
    }
    if hklm_key_exists(r"SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired")
        || hklm_key_exists(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending")
    {
        out.push(f(Sev::Warn, "Une mise à jour Windows attend un redémarrage",
            Some("Redémarrez pour terminer l'installation (elle consomme des ressources en attendant)."), None));
    }

    let ram = format!("Mémoire utilisée : {used_pct} % de {}", ui::fmt_bytes(total));
    if used_pct >= 85 {
        out.push(f(Sev::Bad, ram, Some("Fermez les programmes gourmands ; libérez la mémoire en veille."), Some(Repair)));
    } else if used_pct >= 70 {
        out.push(f(Sev::Warn, ram, Some("Désactivez les programmes inutiles au démarrage."), Some(Startup)));
    } else {
        out.push(f(Sev::Ok, ram, None, None));
    }
    if total < 8 * 1024 * 1024 * 1024 {
        out.push(f(Sev::Info, "Moins de 8 Go de mémoire vive", Some("Pour Windows 11 + navigateur + jeux, 16 Go sont recommandés."), None));
    }

    let cpu_t = format!("Processeur utilisé : {:.0} %", cpu);
    if cpu >= 80.0 {
        out.push(f(Sev::Bad, cpu_t, Some("Un programme monopolise le processeur (voir les plus gourmands)."), None));
    } else if cpu >= 50.0 {
        out.push(f(Sev::Warn, cpu_t, None, None));
    } else {
        out.push(f(Sev::Ok, cpu_t, None, None));
    }

    let sysdrive = sys::system_drive();
    let mut disks = Vec::new();
    for d in disks_raw.list() {
        if d.is_removable() || d.total_space() == 0 {
            continue;
        }
        let mp = d.mount_point().display().to_string();
        let free_pct = d.available_space() as f64 / d.total_space() as f64 * 100.0;
        let kind = match d.kind() {
            DiskKind::SSD => "SSD",
            DiskKind::HDD => "Disque dur",
            _ => "Disque",
        };
        disks.push(DiskInfo { mount: mp.clone(), kind, free: d.available_space(), total: d.total_space() });
        let t = format!("Disque {} — {} libres sur {} ({:.0} %)", mp.trim_end_matches('\\'), ui::fmt_bytes(d.available_space()), ui::fmt_bytes(d.total_space()), free_pct);
        if free_pct < 10.0 {
            out.push(f(Sev::Bad, t, Some("Disque presque plein : Windows ralentit fortement. Lancez le nettoyage."), Some(Clean)));
        } else if free_pct < 20.0 {
            out.push(f(Sev::Warn, t, Some("Gardez au moins 15-20 % d'espace libre."), Some(Clean)));
        } else {
            out.push(f(Sev::Ok, t, None, None));
        }
        if d.kind() == DiskKind::HDD && crate::safety::norm(d.mount_point()) == crate::safety::norm(&sysdrive) {
            out.push(f(Sev::Warn, "Windows est installé sur un disque dur mécanique",
                Some("Passer à un SSD est de loin l'amélioration la plus efficace (démarrage x3 à x5)."), None));
        }
    }
    if let Some(list) = hw.get("disks").and_then(|d| d.as_array()) {
        for d in list {
            let health = json_str(d, "HealthStatus");
            let healthy = health == "0" || health.eq_ignore_ascii_case("healthy") || health.is_empty();
            if !healthy {
                out.push(f(Sev::Bad, format!("Disque « {} » en mauvaise santé ({health})", json_str(d, "FriendlyName")),
                    Some("Sauvegardez vos données MAINTENANT : un disque défaillant ralentit tout et risque la perte de fichiers."), None));
            }
        }
    }

    if let Some(list) = hw.get("gpus").and_then(|d| d.as_array()) {
        let today = chrono::Local::now().date_naive();
        for g in list {
            let name = json_str(g, "Name");
            let lname = name.to_lowercase();
            if lname.contains("basic display") || lname.contains("microsoft basic") {
                out.push(f(Sev::Bad, format!("Aucun vrai pilote graphique ({name})"), Some("Installez le pilote de votre carte graphique (NVIDIA/AMD/Intel)."), None));
                continue;
            }
            if let Ok(date) = chrono::NaiveDate::parse_from_str(&json_str(g, "DriverDate"), "%Y-%m-%d") {
                if (today - date).num_days() > 365 && !lname.contains("virtual") && !lname.contains("parsec") {
                    out.push(f(Sev::Info, format!("Pilote graphique de plus d'un an : {name}"),
                        Some("Mettez-le à jour (NVIDIA App / AMD Adrenalin / Intel) : gains de FPS et moins de saccades."), None));
                }
            }
        }
    }

    let paging = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management")
        .and_then(|k| k.get_value::<Vec<String>, _>("PagingFiles"))
        .unwrap_or_else(|_| vec!["?".into()]);
    if paging.iter().all(|p| p.trim().is_empty()) {
        out.push(f(Sev::Bad, "Mémoire virtuelle (fichier d'échange) désactivée",
            Some("Réactivez-la : Paramètres système avancés › Performances › Mémoire virtuelle › « Gestion automatique »."), None));
    }

    let n = startup::count_enabled();
    if n > 10 {
        out.push(f(Sev::Warn, format!("{n} programmes se lancent au démarrage"), Some("Désactivez ceux dont vous n'avez pas besoin."), Some(Startup)));
    } else if n > 5 {
        out.push(f(Sev::Info, format!("{n} programmes se lancent au démarrage"), Some("Quelques-uns peuvent sûrement être désactivés."), Some(Startup)));
    } else {
        out.push(f(Sev::Ok, format!("{n} programmes au démarrage"), None, None));
    }

    let (_, pw) = sys::run(&sys::system32("powercfg.exe"), &["/getactivescheme"]);
    match sys::find_guid(&pw).as_deref() {
        Some("a1841308-3541-4fab-bc81-f71556f20b4a") => out.push(f(Sev::Bad, "Mode « Économie d'énergie » actif",
            Some("Le processeur est bridé en permanence."), Some(Optimize))),
        Some("381b4222-f694-41f0-9685-ff5bb260df2e") if !sys::has_battery() => out.push(f(Sev::Info, "Mode d'alimentation « Utilisation normale »",
            Some("Sur un PC fixe, « Performances élevées » réduit la latence."), Some(Optimize))),
        _ => out.push(f(Sev::Ok, "Mode d'alimentation adapté", None, None)),
    }

    if let Some(t) = optimize::catalog().iter().find(|t| t.id == "game_dvr_off") {
        if optimize::is_applied(t) == Some(false) {
            out.push(f(Sev::Warn, "Enregistrement en arrière-plan de la Xbox Game Bar actif", Some("Peut coûter des FPS en jeu."), Some(Optimize)));
        }
    }

    if junk > 1024 * 1024 * 1024 {
        out.push(f(Sev::Warn, format!("Environ {} de fichiers temporaires et caches", ui::fmt_bytes(junk)), Some("Libérez cet espace avec le nettoyage."), Some(Clean)));
    } else if junk > 0 {
        out.push(f(Sev::Ok, format!("Fichiers temporaires : {} (raisonnable)", ui::fmt_bytes(junk)), None, None));
    }
    if let Some((rb, _)) = sys::recycle_bin_info() {
        if rb > 5 * 1024 * 1024 * 1024 {
            out.push(f(Sev::Info, format!("La corbeille contient {}", ui::fmt_bytes(rb)), Some("Videz-la si vous n'en avez plus besoin."), Some(Clean)));
        }
    }
    if sysdrive.join("Windows.old").is_dir() {
        out.push(f(Sev::Info, "Ancienne installation de Windows présente (Windows.old)",
            Some("Si tout fonctionne : Paramètres › Système › Stockage › Fichiers temporaires › « Installation précédente de Windows »."), None));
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
    ui::sub("Système");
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
    ui::sub("Programmes les plus gourmands");
    println!("  {}", style("Mémoire").dim());
    for (name, mem, cnt) in &r.top_mem {
        let c = if *cnt > 1 { format!(" ×{cnt}") } else { String::new() };
        println!("  {:<28} {:>10}", format!("{name}{c}"), ui::fmt_bytes(*mem));
    }
    println!("  {}", style("Processeur").dim());
    for (name, c) in &r.top_cpu {
        println!("  {:<28} {:>9} %", name, format!("{c:.1}").replace('.', ","));
    }
    println!();
    let sc = match r.score {
        80..=100 => style(format!("{}/100", r.score)).green().bold(),
        55..=79 => style(format!("{}/100", r.score)).yellow().bold(),
        _ => style(format!("{}/100", r.score)).red().bold(),
    };
    println!("  Note de santé : {sc}");
}

pub struct Summary {
    pub score: u32,
    pub findings: Vec<Finding>,
}

pub fn run() -> Summary {
    ui::header("Analyse : qu'est-ce qui ralentit le PC ?");
    ui::dim("Lecture seule : rien n'est modifié pendant l'analyse.");
    let sp = ui::spinner("Mesure du processeur, de la mémoire et des disques…");
    let r = collect();
    sp.finish_and_clear();
    print(&r);
    Summary { score: r.score, findings: r.findings }
}
