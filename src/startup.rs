//! Programmes lancés au démarrage de Windows.
//!
//! On utilise EXACTEMENT le même mécanisme que le Gestionnaire des tâches
//! (clé « StartupApproved ») : rien n'est supprimé, le programme est juste
//! marqué « désactivé ». Il reste réactivable ici, dans le Gestionnaire des
//! tâches ou dans Paramètres › Applications › Démarrage.

use console::style;
use std::path::PathBuf;
use winreg::enums::KEY_READ;

use crate::backup::{self, Hive, Item, RawValue, Store};
use crate::{logx, sys, ui, Opts};

const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

/// Jamais proposé à la désactivation : sécurité, audio, pavé tactile, saisie, anti-triche.
const ESSENTIAL: &[&str] = &[
    "securityhealth", "windows defender", "msmpeng", "rtkaud", "rthdvcpl", "realtek", "waves",
    "maxxaudio", "synaptics", "etdctrl", "elan", "ctfmon", "iastor", "intel(r) rapid", "bthudtask",
    "igfx", "amd crash", "amdsoftware", "radeonsoftware", "nahimic", "dolby",
    // Anti-triche : les désactiver empêche de lancer les jeux en ligne.
    "vanguard", "vgtray", "easyanticheat", "battleye", "faceit", "eaanticheat", "ricochet",
];

/// Lanceurs et utilitaires qui n'ont pas besoin de démarrer avec Windows.
const SUGGESTED_OFF: &[&str] = &[
    "steam", "epicgameslauncher", "epic games", "discord", "spotify", "eadesktop", "ea app", "origin",
    "battle.net", "ubisoft", "upc.exe", "galaxyclient", "gog galaxy", "skype", "com.squirrel.teams",
    "microsoftedgeautolaunch", "opera browser assistant", "ccleaner", "adobe", "acrobat", "itunes",
    "zoom", "docker desktop", "overwolf", "medal", "cortana", "riotclient", "teamspeak", "whatsapp",
    "telegram", "messenger", "googledrivesync", "dropbox update", "logioptions", "ms-teams",
];

#[derive(Clone, Copy)]
enum SrcKind {
    Registry(&'static str),
    Folder,
}

struct Source {
    hive: Hive,
    kind: SrcKind,
    folder: Option<PathBuf>,
    approved: &'static str,
    label: &'static str,
}

fn sources() -> Vec<Source> {
    let mut v = vec![
        Source {
            hive: Hive::Hkcu,
            kind: SrcKind::Registry(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            folder: None,
            approved: "Run",
            label: crate::i18n::trc("utilisateur", "this user"),
        },
        Source {
            hive: Hive::Hklm,
            kind: SrcKind::Registry(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run"),
            folder: None,
            approved: "Run",
            label: crate::i18n::trc("tous les utilisateurs", "all users"),
        },
        Source {
            hive: Hive::Hklm,
            kind: SrcKind::Registry(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"),
            folder: None,
            approved: "Run32",
            label: crate::i18n::trc("tous les utilisateurs", "all users"),
        },
    ];
    if let Some(a) = sys::env_path("APPDATA") {
        v.push(Source {
            hive: Hive::Hkcu,
            kind: SrcKind::Folder,
            folder: Some(a.join(r"Microsoft\Windows\Start Menu\Programs\Startup")),
            approved: "StartupFolder",
            label: crate::i18n::trc("dossier Démarrage", "Startup folder"),
        });
    }
    if let Some(p) = sys::env_path("ProgramData") {
        v.push(Source {
            hive: Hive::Hklm,
            kind: SrcKind::Folder,
            folder: Some(p.join(r"Microsoft\Windows\Start Menu\Programs\StartUp")),
            approved: "StartupFolder",
            label: crate::i18n::trc("dossier Démarrage commun", "common Startup folder"),
        });
    }
    v
}

pub struct StartupEntry {
    pub name: String,
    pub command: String,
    pub hive: Hive,
    pub approved_path: String,
    pub label: &'static str,
    pub enabled: bool,
    pub essential: bool,
    pub suggested_off: bool,
}

fn approved_enabled(hive: Hive, path: &str, name: &str) -> bool {
    match backup::read_raw(hive, path, name) {
        Some(v) if !v.bytes.is_empty() => v.bytes[0] & 1 == 0, // 02/06 = actif, 03/07 = désactivé
        _ => true,
    }
}

pub fn list() -> Vec<StartupEntry> {
    let mut out = Vec::new();
    for src in sources() {
        let approved_path = format!("{APPROVED}\\{}", src.approved);
        let mut push = |name: String, command: String| {
            let hay = format!("{} {}", name, command).to_lowercase();
            out.push(StartupEntry {
                enabled: approved_enabled(src.hive, &approved_path, &name),
                essential: ESSENTIAL.iter().any(|k| hay.contains(k)),
                suggested_off: SUGGESTED_OFF.iter().any(|k| hay.contains(k)),
                name,
                command,
                hive: src.hive,
                approved_path: approved_path.clone(),
                label: src.label,
            });
        };
        match src.kind {
            SrcKind::Registry(path) => {
                if let Ok(k) = src.hive.root().open_subkey_with_flags(path, KEY_READ) {
                    for (name, _) in k.enum_values().flatten() {
                        if name.is_empty() {
                            continue;
                        }
                        let cmd: String = k.get_value(&name).unwrap_or_default();
                        push(name, cmd);
                    }
                }
            }
            SrcKind::Folder => {
                if let Some(dir) = &src.folder {
                    if let Ok(rd) = std::fs::read_dir(dir) {
                        for e in rd.flatten() {
                            let fname = e.file_name().to_string_lossy().to_string();
                            if fname.eq_ignore_ascii_case("desktop.ini") {
                                continue;
                            }
                            push(fname, e.path().display().to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

fn filetime_now() -> [u8; 8] {
    // FILETIME : intervalles de 100 ns depuis 1601-01-01.
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let ft = (unix.as_nanos() / 100) as u64 + 116_444_736_000_000_000;
    ft.to_le_bytes()
}

pub fn set_enabled(e: &StartupEntry, enable: bool, store: &mut Store) -> Result<(), String> {
    if e.hive == Hive::Hklm && !sys::is_admin() {
        return Err("droits administrateur requis".into());
    }
    let id = format!("startup:{}:{}:{}", e.hive.label(), e.approved_path, e.name);
    let old = backup::read_raw(e.hive, &e.approved_path, &e.name);
    store
        .record(
            &id,
            &format!("Démarrage : {}", e.name),
            vec![Item::Reg { hive: e.hive, path: e.approved_path.clone(), name: e.name.clone(), old }],
        )
        .map_err(|x| format!("sauvegarde impossible : {x}"))?;
    let mut bytes = vec![if enable { 0x02 } else { 0x03 }, 0, 0, 0];
    if enable {
        bytes.extend_from_slice(&[0u8; 8]);
    } else {
        bytes.extend_from_slice(&filetime_now());
    }
    backup::write_raw(e.hive, &e.approved_path, &e.name, &RawValue { vtype: 3, bytes })
        .map_err(|x| x.to_string())?;
    logx::log(if enable { "DEMARRAGE+" } else { "DEMARRAGE-" }, &e.name);
    Ok(())
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

/// Nom lisible de l'exécutable d'une commande de démarrage (sans le chemin ni les arguments).
pub fn exe_name(cmd: &str) -> String {
    let c = cmd.trim();
    let path = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next().unwrap_or(rest)
    } else {
        let lower = c.to_lowercase();
        // raccourci ou fichier existant : le chemin entier (il peut contenir des espaces)
        if lower.ends_with(".lnk") || lower.ends_with(".url") || std::path::Path::new(c).exists() {
            return std::path::Path::new(c).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| c.to_string());
        }
        match lower.find(".exe") {
            Some(i) => &c[..i + 4],
            None => c.split_whitespace().next().unwrap_or(c),
        }
    };
    std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

pub fn count_enabled() -> usize {
    list().iter().filter(|e| e.enabled).count()
}

pub fn run(opts: &Opts, list_only: bool) {
    use crate::i18n::{trc, trcf};
    ui::header(trc("Programmes au démarrage", "Startup programs"));
    let entries = list();
    if entries.is_empty() {
        ui::ok(trc("Aucun programme ne se lance au démarrage.", "No program starts with Windows."));
        return;
    }
    let enabled = entries.iter().filter(|e| e.enabled).count();
    ui::info(&trcf("{0} programme(s) actif(s) au démarrage sur {1}.", "{0} of {1} startup program(s) enabled.", &[&enabled, &entries.len()]));
    ui::dim(trc(
        "Chaque programme en moins = Windows démarre plus vite et consomme moins de RAM.",
        "Each program fewer = Windows starts faster and uses less RAM.",
    ));
    println!();
    for e in &entries {
        let state = if e.essential {
            style(trc("système  ", "system   ")).blue().to_string()
        } else if e.enabled {
            style(trc("actif    ", "enabled  ")).green().to_string()
        } else {
            style(trc("désactivé", "disabled ")).dim().to_string()
        };
        let hint = if e.enabled && e.suggested_off && !e.essential {
            style(trc(" ← peut être désactivé", " ← can be disabled")).yellow().to_string()
        } else {
            String::new()
        };
        println!("  {state}  {:<32} {}{hint}", short(&e.name, 32), style(format!("({})", e.label)).dim());
    }
    if list_only {
        return;
    }

    let editable: Vec<usize> = (0..entries.len()).filter(|&i| !entries[i].essential).collect();
    if editable.is_empty() {
        return;
    }
    println!();
    let items: Vec<String> = editable
        .iter()
        .map(|&i| {
            let e = &entries[i];
            let admin = if e.hive == Hive::Hklm && !sys::is_admin() { " [admin]" } else { "" };
            format!("{:<32} {}", short(&e.name, 32), style(format!("{}{admin}", short(&e.command, 60))).dim())
        })
        .collect();
    // Coché = se lance au démarrage. Les lanceurs suggérés sont décochés d'office.
    let defaults: Vec<bool> = editable
        .iter()
        .map(|&i| entries[i].enabled && !entries[i].suggested_off)
        .collect();
    let chosen = if opts.yes {
        editable.iter().zip(&defaults).filter(|(_, d)| **d).map(|(k, _)| *k).collect::<Vec<_>>()
    } else {
        match ui::multi_select(
            trc("Cochez les programmes à LANCER au démarrage (décochés = désactivés)", "Tick the programs that should START with Windows (unticked = disabled)"),
            &items,
            &defaults,
        ) {
            Some(s) => s.into_iter().map(|k| editable[k]).collect(),
            None => return,
        }
    };

    let mut store = Store::load();
    let mut changed = 0;
    for &i in &editable {
        let e = &entries[i];
        let want = chosen.contains(&i);
        if want == e.enabled {
            continue;
        }
        if opts.dry_run {
            let verb = if want { trc("Réactiver : {0}", "Enable: {0}") } else { trc("Désactiver : {0}", "Disable: {0}") };
            ui::dry(&verb.replace("{0}", &e.name));
            continue;
        }
        match set_enabled(e, want, &mut store) {
            Ok(()) => {
                ui::ok(&if want { trcf("Réactivé : {0}", "Enabled: {0}", &[&e.name]) } else { trcf("Désactivé : {0}", "Disabled: {0}", &[&e.name]) });
                changed += 1;
            }
            Err(x) => ui::warn(&trcf("{0} — ignoré : {1}", "{0} — skipped: {1}", &[&e.name, &x])),
        }
    }
    if changed == 0 && !opts.dry_run {
        ui::info(trc("Aucun changement.", "No change."));
    } else if changed > 0 {
        ui::ok(trc("Pris en compte au prochain démarrage. Réversible à tout moment.", "Takes effect at the next start. Reversible at any time."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_program_names() {
        assert_eq!(exe_name(r#""C:\Program Files\App\app.exe" --hidden"#), "app.exe");
        assert_eq!(exe_name(r"C:\Tools\My Tool\tool.exe /background"), "tool.exe");
        assert_eq!(exe_name(r"C:\Users\x\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\Ollama.lnk"), "Ollama.lnk");
    }

    #[test]
    fn essential_and_suggested_lists_do_not_overlap() {
        for e in ESSENTIAL {
            assert!(!SUGGESTED_OFF.contains(e), "{e}");
        }
    }
}
