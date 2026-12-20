//! Ce qui se lance à l'ouverture de session sur macOS : agents de démarrage (LaunchAgents) et
//! applis « ouvertes à la connexion ».
//!
//! Rien n'est supprimé : un agent est désactivé avec `launchctl disable` (le mécanisme de macOS,
//! réversible) ; une appli d'ouverture est retirée de la liste et son chemin est sauvegardé pour
//! pouvoir la remettre. Même interface que la version Windows.

use console::style;
use std::path::{Path, PathBuf};

use crate::backup::{self, Hive, Item, Store};
use crate::{logx, sys, ui, Opts};

/// Jamais proposé à la désactivation : sécurité, pare-feu, VPN, pilotes de clavier/souris/audio.
const ESSENTIAL: &[&str] = &[
    "com.apple.", "sentinel", "crowdstrike", "malwarebytes", "bitdefender", "sophos", "eset", "avast", "norton",
    "littlesnitch", "lulu", "objective-see", "karabiner", "logitech", "logi", "razer", "steelseries", "corsair",
    "rogueamoeba", "soundsource", "blackhole", "tailscale", "wireguard", "nordvpn", "expressvpn", "1password",
    "bitwarden", "keepassxc", "elgato", "displaylink",
];

/// Lanceurs et utilitaires qui n'ont pas besoin de démarrer avec la session.
const SUGGESTED_OFF: &[&str] = &[
    "steam", "epic", "discord", "spotify", "battle.net", "blizzard", "zoom", "teams", "skype", "adobe", "creative cloud",
    "ccxprocess", "docker", "whatsapp", "telegram", "messenger", "cleanmymac", "overwolf", "medal", "slack", "notion",
    "figma agent", "ollama", "riot",
];

#[derive(Clone, Debug)]
pub struct StartupEntry {
    pub name: String,
    pub command: String,
    /// Hkcu : désactivable par l'utilisateur ; Hklm : réservé (n'est pas utilisé ici, tout est par utilisateur).
    pub hive: Hive,
    /// « agent:<label> » ou « login:<nom> »
    pub approved_path: String,
    pub label: &'static str,
    pub enabled: bool,
    pub essential: bool,
    pub suggested_off: bool,
}

fn classify(e: &mut StartupEntry) {
    let hay = format!("{} {}", e.name, e.approved_path).to_lowercase();
    e.essential = ESSENTIAL.iter().any(|k| hay.contains(k));
    e.suggested_off = !e.essential && SUGGESTED_OFF.iter().any(|k| hay.contains(k));
}

/// Lit un plist (XML ou binaire) en JSON.
fn plist_json(path: &Path) -> Option<serde_json::Value> {
    let (ok, out) = sys::run(Path::new("/usr/bin/plutil"), &["-convert", "json", "-o", "-", &path.to_string_lossy()]);
    if !ok {
        return None;
    }
    serde_json::from_str(&out).ok()
}

/// Labels désactivés dans la session (`launchctl print-disabled`).
fn disabled_labels() -> Vec<String> {
    let (_, out) = sys::run(Path::new("/bin/launchctl"), &["print-disabled", &backup::gui_domain()]);
    out.lines()
        .filter(|l| l.contains("=>") && (l.contains("disabled") || l.contains("true")))
        .filter_map(|l| l.split('"').nth(1).map(String::from))
        .collect()
}

/// Nom lisible d'un agent : l'appli qu'il lance, sinon la fin de son label.
fn friendly(label: &str, program: &str) -> String {
    if let Some(app) = program.split('/').find(|s| s.ends_with(".app")) {
        return app.trim_end_matches(".app").to_string();
    }
    let parts: Vec<&str> = label.split('.').filter(|p| !matches!(*p, "com" | "net" | "org" | "io" | "app" | "agent" | "helper" | "plist")).collect();
    parts.last().copied().unwrap_or(label).to_string()
}

fn agents(dir: &Path, label: &'static str, disabled: &[String]) -> Vec<StartupEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v = Vec::new();
    for f in rd.flatten() {
        let p = f.path();
        if p.extension().and_then(|x| x.to_str()) != Some("plist") {
            continue;
        }
        let Some(j) = plist_json(&p) else { continue };
        let Some(lab) = j.get("Label").and_then(|x| x.as_str()) else { continue };
        let program = j
            .get("Program")
            .and_then(|x| x.as_str())
            .map(String::from)
            .or_else(|| j.get("ProgramArguments").and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|x| x.as_str()).map(String::from))
            .unwrap_or_default();
        let plist_off = j.get("Disabled").and_then(|x| x.as_bool()).unwrap_or(false);
        let mut e = StartupEntry {
            name: friendly(lab, &program),
            command: program,
            hive: Hive::Hkcu,
            approved_path: format!("agent:{lab}"),
            label,
            enabled: !plist_off && !disabled.iter().any(|d| d == lab),
            essential: false,
            suggested_off: false,
        };
        classify(&mut e);
        v.push(e);
    }
    v
}

/// Applis ouvertes à la connexion (System Events ; macOS demande l'autorisation la première fois).
fn login_items() -> Vec<(String, String)> {
    let (ok, out) = sys::run(
        Path::new("/usr/bin/osascript"),
        &["-s", "s", "-e", "with timeout of 5 seconds\ntell application \"System Events\" to get {name, path} of every login item\nend timeout"],
    );
    if !ok {
        return Vec::new();
    }
    let quoted: Vec<String> = out.split('"').skip(1).step_by(2).map(String::from).collect();
    let n = quoted.len() / 2;
    (0..n).map(|i| (quoted[i].clone(), quoted[n + i].clone())).collect()
}

pub fn list() -> Vec<StartupEntry> {
    let disabled = disabled_labels();
    let home = sys::home();
    let mut v = agents(&home.join("Library/LaunchAgents"), crate::i18n::tr("agent de l'utilisateur", "user agent"), &disabled);
    v.extend(agents(Path::new("/Library/LaunchAgents"), crate::i18n::tr("agent de tous les utilisateurs", "all-users agent"), &disabled));
    let login_label = crate::i18n::tr("ouverture à la connexion", "opens at login");
    for (name, path) in login_items() {
        let mut e = StartupEntry {
            name: name.clone(),
            command: path,
            hive: Hive::Hkcu,
            approved_path: format!("login:{name}"),
            label: login_label,
            enabled: true,
            essential: false,
            suggested_off: false,
        };
        classify(&mut e);
        v.push(e);
    }
    // applis retirées par OptiMole : affichées désactivées pour pouvoir les remettre
    let store = Store::load();
    for entry in store.entries.values() {
        for it in &entry.items {
            if let Item::LoginItem { name, path } = it {
                if !v.iter().any(|e| e.approved_path == format!("login:{name}")) {
                    let mut e = StartupEntry {
                        name: name.clone(),
                        command: path.clone(),
                        hive: Hive::Hkcu,
                        approved_path: format!("login:{name}"),
                        label: login_label,
                        enabled: false,
                        essential: false,
                        suggested_off: false,
                    };
                    classify(&mut e);
                    v.push(e);
                }
            }
        }
    }
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    v
}

fn store_id(e: &StartupEntry) -> String {
    format!("startup:{}", e.approved_path)
}

pub fn set_enabled(e: &StartupEntry, enable: bool, store: &mut Store) -> Result<(), String> {
    if e.essential {
        return Err(crate::i18n::tr("élément protégé", "protected item").into());
    }
    let id = store_id(e);
    if let Some(label) = e.approved_path.strip_prefix("agent:") {
        if !enable {
            store.record(&id, &e.name, vec![Item::LaunchAgent { label: label.into(), was_disabled: !e.enabled }]).map_err(|x| x.to_string())?;
        }
        backup::launch_agent_enable(label, enable)?;
    } else if let Some(name) = e.approved_path.strip_prefix("login:") {
        if enable {
            backup::login_item_add(&e.command)?;
        } else {
            store.record(&id, &e.name, vec![Item::LoginItem { name: name.into(), path: e.command.clone() }]).map_err(|x| x.to_string())?;
            backup::login_item_remove(name)?;
        }
    }
    if enable {
        store.entries.remove(&id);
        store.save().map_err(|x| x.to_string())?;
    }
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

/// Nom lisible de ce qui est lancé (sans le chemin).
pub fn exe_name(cmd: &str) -> String {
    let c = cmd.trim().trim_matches('"');
    if let Some(app) = c.split('/').find(|s| s.ends_with(".app")) {
        return app.to_string();
    }
    PathBuf::from(c.split_whitespace().next().unwrap_or(c)).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| c.to_string())
}

pub fn count_enabled() -> usize {
    list().iter().filter(|e| e.enabled).count()
}

/// Version console.
pub fn run(opts: &Opts, list_only: bool) {
    use crate::i18n::{trc, trcf};
    ui::header(trc("Ouverture de session", "Login items"));
    let entries = list();
    if entries.is_empty() {
        ui::ok(trc("Rien ne se lance à l'ouverture de session.", "Nothing starts at login."));
        return;
    }
    for e in &entries {
        let state = if e.essential {
            style(trc("protégé   ", "protected ")).blue().to_string()
        } else if e.enabled {
            style(trc("actif     ", "enabled   ")).green().to_string()
        } else {
            style(trc("désactivé ", "disabled  ")).dim().to_string()
        };
        println!("  {state} {:<32} {}", short(&e.name, 32), style(format!("({})", e.label)).dim());
    }
    if list_only {
        return;
    }
    let editable: Vec<usize> = (0..entries.len()).filter(|&i| !entries[i].essential).collect();
    let items: Vec<String> = editable.iter().map(|&i| format!("{:<32} {}", short(&entries[i].name, 32), style(exe_name(&entries[i].command)).dim())).collect();
    let defaults: Vec<bool> = editable.iter().map(|&i| entries[i].enabled && !entries[i].suggested_off).collect();
    let chosen = if opts.yes {
        editable.iter().zip(&defaults).filter(|(_, d)| **d).map(|(k, _)| *k).collect::<Vec<_>>()
    } else {
        match ui::multi_select(trc("Cochez ce qui doit se LANCER à l'ouverture (décoché = désactivé)", "Tick what should START at login (unticked = disabled)"), &items, &defaults) {
            Some(s) => s.into_iter().map(|k| editable[k]).collect(),
            None => return,
        }
    };
    let mut store = Store::load();
    for &i in &editable {
        let e = &entries[i];
        let want = chosen.contains(&i);
        if want == e.enabled {
            continue;
        }
        if opts.dry_run {
            ui::dry(&e.name);
            continue;
        }
        match set_enabled(e, want, &mut store) {
            Ok(()) => ui::ok(&e.name),
            Err(x) => ui::warn(&trcf("{0} — ignoré : {1}", "{0} — skipped: {1}", &[&e.name, &x])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_names() {
        assert_eq!(exe_name("/Applications/Spotify.app/Contents/MacOS/Spotify"), "Spotify.app");
        assert_eq!(exe_name("/usr/local/bin/ollama serve"), "ollama");
        assert_eq!(friendly("com.valvesoftware.steamclean", ""), "steamclean");
    }

    #[test]
    fn essential_and_suggested_lists_do_not_overlap() {
        for e in ESSENTIAL {
            assert!(!SUGGESTED_OFF.contains(e), "{e}");
        }
    }

    #[test]
    fn listing_does_not_panic() {
        let _ = list();
    }
}
