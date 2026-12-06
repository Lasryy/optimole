//! Optimisations de Windows : uniquement des réglages documentés, réversibles,
//! sauvegardés avant modification (voir backup.rs) et annulables via
//! « Annuler des optimisations ».
//!
//! Volontairement EXCLU (mythes ou risques) : désactiver SysMain/Superfetch,
//! désactiver l'indexation, désactiver Windows Defender, vider Prefetch,
//! réinitialiser Winsock, modifier le fichier d'échange, « nettoyeurs de registre ».

use console::style;

use crate::backup::{self, Hive, Item, Store};
use crate::procs::Running;
use crate::{logx, maintenance, sys, ui, Opts};

#[derive(Clone, Copy)]
pub enum Val {
    Dword(u32),
    Sz(&'static str),
}

/// Comment juger qu'une valeur est déjà « bonne ».
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    /// Égale à la cible.
    Eq,
    /// Inférieure ou égale à la cible (ex. un délai déjà plus court : on n'y touche pas).
    AtMost,
}

pub struct RegSet {
    pub hive: Hive,
    pub path: &'static str,
    pub name: &'static str,
    pub val: Val,
    pub cmp: Cmp,
}

impl RegSet {
    /// La valeur actuelle convient-elle déjà ?
    pub fn satisfied(&self) -> bool {
        let num = |v: &str| v.trim().parse::<i64>().ok();
        match (self.val, self.cmp) {
            (Val::Dword(v), Cmp::Eq) => backup::read_dword(self.hive, self.path, self.name) == Some(v),
            (Val::Dword(v), Cmp::AtMost) => backup::read_dword(self.hive, self.path, self.name).is_some_and(|c| c <= v),
            (Val::Sz(v), Cmp::Eq) => backup::read_string(self.hive, self.path, self.name).as_deref() == Some(v),
            (Val::Sz(v), Cmp::AtMost) => match (backup::read_string(self.hive, self.path, self.name).as_deref().and_then(num), num(v)) {
                (Some(c), Some(t)) => c <= t,
                _ => false,
            },
        }
    }
}

pub enum Action {
    Reg(Vec<RegSet>),
    PowerHigh,
    HibernateOff,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum After {
    Now,
    Logoff,
    Reboot,
}

pub struct Tweak {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub admin: bool,
    pub after: After,
    pub recommended: bool,
    pub gaming: bool,
    pub warning: Option<&'static str>,
    pub action: Action,
}

fn reg(hive: Hive, path: &'static str, name: &'static str, val: Val) -> RegSet {
    RegSet { hive, path, name, val, cmp: Cmp::Eq }
}

fn reg_max(hive: Hive, path: &'static str, name: &'static str, val: Val) -> RegSet {
    RegSet { hive, path, name, val, cmp: Cmp::AtMost }
}

const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const MM: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const MM_GAMES: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\Tasks\Games";

const GUID_HIGH_PERF: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

pub fn catalog() -> Vec<Tweak> {
    use Hive::*;
    use Val::*;
    let laptop = sys::has_battery();
    vec![
        Tweak {
            id: "power_high",
            name: "Mode d'alimentation « Performances élevées »",
            desc: "Le processeur ne descend plus en fréquence basse : moins de latence et de micro-lags.",
            admin: false,
            after: After::Now,
            recommended: !laptop,
            gaming: !laptop,
            warning: if laptop { Some("portable détecté : autonomie réduite sur batterie") } else { None },
            action: Action::PowerHigh,
        },
        Tweak {
            id: "game_mode",
            name: "Activer le Mode Jeu de Windows",
            desc: "Windows donne la priorité au jeu et suspend les mises à jour pendant que vous jouez.",
            admin: false,
            after: After::Now,
            recommended: true,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![
                reg(Hkcu, r"Software\Microsoft\GameBar", "AutoGameModeEnabled", Dword(1)),
                reg(Hkcu, r"Software\Microsoft\GameBar", "AllowAutoGameMode", Dword(1)),
            ]),
        },
        Tweak {
            id: "game_dvr_off",
            name: "Couper l'enregistrement vidéo en arrière-plan (Game DVR)",
            desc: "La Xbox Game Bar enregistre en continu en arrière-plan : cause fréquente de pertes de FPS.",
            admin: false,
            after: After::Now,
            recommended: true,
            gaming: true,
            warning: Some("la capture Win+Alt+R de la Game Bar sera désactivée (réactivable)"),
            action: Action::Reg(vec![
                reg(Hkcu, r"System\GameConfigStore", "GameDVR_Enabled", Dword(0)),
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "menu_delay",
            name: "Menus plus réactifs",
            desc: "Réduit le délai d'ouverture des menus de 400 ms à 100 ms.",
            admin: false,
            after: After::Logoff,
            recommended: true,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg_max(Hkcu, r"Control Panel\Desktop", "MenuShowDelay", Sz("100"))]),
        },
        Tweak {
            id: "ads_off",
            name: "Couper les suggestions, pubs et installations auto d'applis",
            desc: "Windows arrête de télécharger des « suggestions » et des applis sponsorisées en arrière-plan.",
            admin: false,
            after: After::Now,
            recommended: true,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![
                reg(Hkcu, CDM, "SilentInstalledAppsEnabled", Dword(0)),
                reg(Hkcu, CDM, "SystemPaneSuggestionsEnabled", Dword(0)),
                reg(Hkcu, CDM, "SoftLandingEnabled", Dword(0)),
                reg(Hkcu, CDM, "SubscribedContent-310093Enabled", Dword(0)),
                reg(Hkcu, CDM, "SubscribedContent-338388Enabled", Dword(0)),
                reg(Hkcu, CDM, "SubscribedContent-338389Enabled", Dword(0)),
                reg(Hkcu, CDM, "SubscribedContent-353694Enabled", Dword(0)),
                reg(Hkcu, CDM, "SubscribedContent-353696Enabled", Dword(0)),
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement", "ScoobeSystemSettingEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "privacy_ads",
            name: "Désactiver l'identifiant publicitaire et les « expériences personnalisées »",
            desc: "Moins de collecte et de traitements en arrière-plan.",
            admin: false,
            after: After::Now,
            recommended: true,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo", "Enabled", Dword(0)),
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Privacy", "TailoredExperiencesWithDiagnosticDataEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "mm_gaming",
            name: "Priorité CPU/GPU aux jeux (planificateur multimédia)",
            desc: "Réserve moins de CPU aux tâches de fond (20 % → 10 %) et donne la priorité « Haute » aux jeux.",
            admin: true,
            after: After::Reboot,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![
                reg_max(Hklm, MM, "SystemResponsiveness", Dword(10)),
                reg(Hklm, MM_GAMES, "GPU Priority", Dword(8)),
                reg(Hklm, MM_GAMES, "Priority", Dword(6)),
                reg(Hklm, MM_GAMES, "Scheduling Category", Sz("High")),
                reg(Hklm, MM_GAMES, "SFIO Priority", Sz("High")),
            ]),
        },
        Tweak {
            id: "hags",
            name: "Planification GPU à accélération matérielle (HAGS)",
            desc: "Réduit la latence CPU→GPU ; requis pour la génération d'images DLSS 3. Sans effet si le GPU ne le gère pas.",
            admin: true,
            after: After::Reboot,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", Dword(2))]),
        },
        Tweak {
            id: "power_throttling_off",
            name: "Désactiver le bridage des applis en arrière-plan (Power Throttling)",
            desc: "Évite que Discord, OBS, etc. soient ralentis quand ils ne sont pas au premier plan.",
            admin: true,
            after: After::Reboot,
            recommended: false,
            gaming: !laptop,
            warning: if laptop { Some("portable : réduit l'autonomie") } else { None },
            action: Action::Reg(vec![reg(Hklm, r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling", "PowerThrottlingOff", Dword(1))]),
        },
        Tweak {
            id: "do_lan_only",
            name: "Ne plus partager les mises à jour Windows sur Internet",
            desc: "Windows arrête d'envoyer des mises à jour à d'autres PC (bande passante montante → ping plus stable).",
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", Dword(1))]),
        },
        Tweak {
            id: "mouse_accel_off",
            name: "Désactiver l'accélération de la souris",
            desc: "Visée plus précise et constante (« Améliorer la précision du pointeur » décoché).",
            admin: false,
            after: After::Logoff,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![
                reg(Hkcu, r"Control Panel\Mouse", "MouseSpeed", Sz("0")),
                reg(Hkcu, r"Control Panel\Mouse", "MouseThreshold1", Sz("0")),
                reg(Hkcu, r"Control Panel\Mouse", "MouseThreshold2", Sz("0")),
            ]),
        },
        Tweak {
            id: "animations_off",
            name: "Réduire les animations de fenêtres",
            desc: "Fenêtres et barre des tâches instantanées ; utile sur les PC modestes.",
            admin: false,
            after: After::Logoff,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![
                reg(Hkcu, r"Control Panel\Desktop\WindowMetrics", "MinAnimate", Sz("0")),
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "TaskbarAnimations", Dword(0)),
                reg(Hkcu, r"Software\Microsoft\Windows\DWM", "EnableAeroPeek", Dword(0)),
            ]),
        },
        Tweak {
            id: "transparency_off",
            name: "Désactiver les effets de transparence",
            desc: "Allège le travail du GPU pour l'interface ; utile sur les PC portables / GPU intégrés.",
            admin: false,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", Dword(0))]),
        },
        Tweak {
            id: "startup_delay_off",
            name: "Supprimer le délai de lancement des applis au démarrage",
            desc: "Windows attend ~10 s avant de lancer les applis de démarrage ; ce délai est retiré.",
            admin: false,
            after: After::Reboot,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg_max(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", Dword(0))]),
        },
        Tweak {
            id: "background_apps_off",
            name: "Bloquer les applis du Store en arrière-plan",
            desc: "Les applis du Microsoft Store ne tournent plus en arrière-plan (moins de RAM/CPU utilisés).",
            admin: false,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some("les notifications des applis du Store (WhatsApp, Mail…) peuvent ne plus arriver"),
            action: Action::Reg(vec![reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications", "GlobalUserDisabled", Dword(1))]),
        },
        Tweak {
            id: "edge_background_off",
            name: "Empêcher Edge de tourner en arrière-plan",
            desc: "Désactive le « Démarrage rapide » d'Edge et son exécution après fermeture (libère de la RAM).",
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some("Edge affichera « géré par votre organisation » (normal : c'est une stratégie locale)"),
            action: Action::Reg(vec![
                reg(Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", Dword(0)),
                reg(Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "widgets_off",
            name: "Désactiver les Widgets (actualités/météo)",
            desc: "Supprime le panneau Widgets et ses processus en arrière-plan (Windows 11).",
            admin: true,
            after: After::Logoff,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", Dword(0))]),
        },
        Tweak {
            id: "hibernate_off",
            name: "Désactiver la mise en veille prolongée (libère l'espace de hiberfil.sys)",
            desc: "Libère plusieurs Go sur C: (taille ≈ RAM). Désactive aussi le « Démarrage rapide ».",
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some("déconseillé sur portable (plus de veille prolongée)"),
            action: Action::HibernateOff,
        },
    ]
}

// ───────────────────────── État ─────────────────────────

fn active_scheme() -> Option<(String, String)> {
    let (_, out) = sys::run(&sys::system32("powercfg.exe"), &["/getactivescheme"]);
    let guid = sys::find_guid(&out)?;
    Some((guid, out))
}

fn process_lasso_running() -> bool {
    let r = Running::snapshot();
    r.is_running("processgovernor") || r.is_running("processlasso")
}

fn hibernate_enabled() -> bool {
    backup::read_dword(Hive::Hklm, r"SYSTEM\CurrentControlSet\Control\Power", "HibernateEnabled").unwrap_or(1) != 0
}

/// Some(true) = déjà appliqué, Some(false) = à appliquer, None = inconnu.
pub fn is_applied(t: &Tweak) -> Option<bool> {
    match &t.action {
        Action::Reg(sets) => Some(sets.iter().all(RegSet::satisfied)),
        Action::PowerHigh => {
            let (guid, text) = active_scheme()?;
            let t = text.to_lowercase();
            Some(guid == GUID_HIGH_PERF || t.contains("perform") || t.contains("ultimate"))
        }
        Action::HibernateOff => Some(!hibernate_enabled()),
    }
}

// ───────────────────────── Application ─────────────────────────

fn ensure_high_perf_scheme() -> Result<String, String> {
    let pc = sys::system32("powercfg.exe");
    let (_, list) = sys::run(&pc, &["/list"]);
    let lower = list.to_lowercase();
    if lower.contains(GUID_HIGH_PERF) {
        return Ok(GUID_HIGH_PERF.to_string());
    }
    // Plan existant nommé « performances élevées » (copie créée précédemment).
    for line in list.lines() {
        let l = line.to_lowercase();
        if (l.contains("performances élevées") || l.contains("high performance")) && !l.contains(GUID_HIGH_PERF) {
            if let Some(g) = sys::find_guid(line) {
                return Ok(g);
            }
        }
    }
    // Windows 11 « Modern Standby » cache ce plan : on en crée une copie.
    let (ok, out) = sys::run(&pc, &["/duplicatescheme", GUID_HIGH_PERF]);
    if ok {
        if let Some(g) = sys::find_guid(&out) {
            return Ok(g);
        }
    }
    Err("ce PC n'expose pas le mode « Performances élevées »".into())
}

/// Liste lisible des changements (pour l'aperçu).
pub fn describe_changes(t: &Tweak) -> Vec<String> {
    match &t.action {
        Action::Reg(sets) => sets
            .iter()
            .filter(|s| !s.satisfied())
            .map(|s| {
                let cur = backup::read_raw(s.hive, s.path, s.name)
                    .map(|r| match r.vtype {
                        4 if r.bytes.len() >= 4 => u32::from_le_bytes([r.bytes[0], r.bytes[1], r.bytes[2], r.bytes[3]]).to_string(),
                        1 | 2 => String::from_utf16_lossy(
                            &r.bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>(),
                        )
                        .trim_end_matches('\0')
                        .to_string(),
                        _ => "(binaire)".into(),
                    })
                    .unwrap_or_else(|| "(absent)".into());
                let new = match s.val {
                    Val::Dword(v) => v.to_string(),
                    Val::Sz(v) => v.to_string(),
                };
                format!("{}\\{} › {} : {} → {}", s.hive.label(), s.path, s.name, cur, new)
            })
            .collect(),
        Action::PowerHigh => vec!["powercfg /setactive <Performances élevées>".into()],
        Action::HibernateOff => vec!["powercfg /hibernate off".into()],
    }
}

pub fn apply(t: &Tweak, store: &mut Store) -> Result<(), String> {
    if t.admin && !sys::is_admin() {
        return Err("droits administrateur requis".into());
    }
    match &t.action {
        Action::Reg(all_sets) => {
            // Seules les valeurs qui changent réellement sont sauvegardées puis écrites.
            let sets: Vec<&RegSet> = all_sets.iter().filter(|s| !s.satisfied()).collect();
            let items: Vec<Item> = sets
                .iter()
                .map(|s| Item::Reg {
                    hive: s.hive,
                    path: s.path.to_string(),
                    name: s.name.to_string(),
                    old: backup::read_raw(s.hive, s.path, s.name),
                })
                .collect();
            store.record(t.id, t.name, items).map_err(|e| format!("sauvegarde impossible : {e}"))?;
            for s in sets {
                let r = match s.val {
                    Val::Dword(v) => backup::write_dword(s.hive, s.path, s.name, v),
                    Val::Sz(v) => backup::write_string(s.hive, s.path, s.name, v),
                };
                if let Err(e) = r {
                    // Annule ce réglage partiellement appliqué.
                    if let Some(entry) = store.entries.get(t.id) {
                        backup::restore_entry(entry);
                    }
                    return Err(format!("{} : {e}", s.name));
                }
            }
        }
        Action::PowerHigh => {
            if process_lasso_running() {
                return Err("Process Lasso gère déjà les modes d'alimentation (réglage laissé à Process Lasso)".into());
            }
            let (cur, _) = active_scheme().ok_or("mode actuel illisible")?;
            let target = ensure_high_perf_scheme()?;
            store
                .record(t.id, t.name, vec![Item::PowerScheme { guid: cur }])
                .map_err(|e| format!("sauvegarde impossible : {e}"))?;
            let (ok, out) = sys::run(&sys::system32("powercfg.exe"), &["/setactive", &target]);
            if !ok {
                return Err(format!("powercfg : {}", out.trim()));
            }
        }
        Action::HibernateOff => {
            store
                .record(t.id, t.name, vec![Item::Hibernate { was_enabled: hibernate_enabled() }])
                .map_err(|e| format!("sauvegarde impossible : {e}"))?;
            let (ok, out) = sys::run(&sys::system32("powercfg.exe"), &["/hibernate", "off"]);
            if !ok {
                return Err(format!("powercfg : {}", out.trim()));
            }
        }
    }
    logx::log("OPTIMISATION", &format!("{} ({})", t.name, t.id));
    Ok(())
}

// ───────────────────────── Commande ─────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Recommended,
    Gaming,
    Custom,
}

pub fn choose_profile() -> Option<Profile> {
    let items = [
        "Recommandé — réglages sûrs pour tous les PC",
        "Gaming     — recommandé + réglages pour les jeux (FPS, latence, ping)",
        "Personnalisé — choisir chaque réglage",
    ];
    match ui::select("Quel profil d'optimisation ?", &items, 0)? {
        0 => Some(Profile::Recommended),
        1 => Some(Profile::Gaming),
        _ => Some(Profile::Custom),
    }
}

pub struct OptimizeReport {
    pub applied: usize,
    pub needs_reboot: bool,
    pub needs_logoff: bool,
}

pub fn run(opts: &Opts, profile: Option<Profile>) -> OptimizeReport {
    let mut rep = OptimizeReport { applied: 0, needs_reboot: false, needs_logoff: false };
    ui::header("Optimisation de Windows");
    if !sys::is_admin() {
        ui::require_admin_note();
    }

    let profile = match profile {
        Some(p) => p,
        None if opts.yes || !ui::interactive() => Profile::Recommended,
        None => match choose_profile() {
            Some(p) => p,
            None => return rep,
        },
    };

    let tweaks = catalog();
    let sp = ui::spinner("Lecture de la configuration actuelle…");
    let states: Vec<Option<bool>> = tweaks.iter().map(is_applied).collect();
    sp.finish_and_clear();

    let already: Vec<&Tweak> = tweaks.iter().zip(&states).filter(|(_, s)| **s == Some(true)).map(|(t, _)| t).collect();
    if !already.is_empty() {
        ui::sub("Déjà optimisé");
        for t in &already {
            ui::ok(t.name);
        }
        println!();
    }

    let candidates: Vec<usize> = (0..tweaks.len())
        .filter(|&i| states[i] != Some(true))
        .filter(|&i| !(tweaks[i].admin && !sys::is_admin()) || opts.dry_run)
        .collect();
    let admin_skipped: Vec<&Tweak> = (0..tweaks.len())
        .filter(|&i| states[i] != Some(true) && tweaks[i].admin && !sys::is_admin() && !opts.dry_run)
        .map(|i| &tweaks[i])
        .collect();

    if candidates.is_empty() {
        ui::ok("Tous les réglages disponibles sont déjà appliqués.");
        if !admin_skipped.is_empty() {
            ui::info(&format!("{} réglages supplémentaires sont disponibles en mode administrateur.", admin_skipped.len()));
        }
        return rep;
    }

    let in_profile = |t: &Tweak| match profile {
        Profile::Recommended => t.recommended,
        Profile::Gaming => t.recommended || t.gaming,
        Profile::Custom => t.recommended,
    };

    let tags = |t: &Tweak| {
        let mut s = String::new();
        if t.admin {
            s.push_str(" [admin]");
        }
        match t.after {
            After::Reboot => s.push_str(" [redémarrage]"),
            After::Logoff => s.push_str(" [reconnexion]"),
            After::Now => {}
        }
        s
    };
    ui::sub("Réglages disponibles");
    for &i in &candidates {
        let t = &tweaks[i];
        println!("  {} {}{}", style("•").cyan(), style(t.name).bold(), style(tags(t)).dim());
        ui::dim(t.desc);
        if let Some(w) = t.warning {
            println!("    {}", style(format!("⚠ {w}")).yellow());
        }
    }
    println!();
    let items: Vec<String> = candidates
        .iter()
        .map(|&i| format!("{}{}", tweaks[i].name, style(tags(&tweaks[i])).dim()))
        .collect();
    let defaults: Vec<bool> = candidates.iter().map(|&i| in_profile(&tweaks[i])).collect();

    let chosen: Vec<usize> = if opts.yes {
        candidates.iter().zip(&defaults).filter(|(_, d)| **d).map(|(i, _)| *i).collect()
    } else {
        match ui::multi_select("Réglages à appliquer", &items, &defaults) {
            Some(sel) => sel.into_iter().map(|k| candidates[k]).collect(),
            None => {
                ui::info("Optimisation annulée.");
                return rep;
            }
        }
    };
    if chosen.is_empty() {
        ui::info("Aucun réglage sélectionné.");
        return rep;
    }

    if opts.dry_run {
        ui::sub("Aperçu (rien n'est modifié)");
        for &i in &chosen {
            ui::dry(tweaks[i].name);
            for c in describe_changes(&tweaks[i]) {
                ui::dim(&c);
            }
        }
        return rep;
    }

    if sys::is_admin() && ui::confirm("Créer d'abord un point de restauration système ? (recommandé)", true, opts.yes) {
        maintenance::create_restore_point();
    }

    let mut store = Store::load();
    println!();
    for &i in &chosen {
        let t = &tweaks[i];
        match apply(t, &mut store) {
            Ok(()) => {
                ui::ok(t.name);
                rep.applied += 1;
                rep.needs_reboot |= t.after == After::Reboot;
                rep.needs_logoff |= t.after == After::Logoff;
            }
            Err(e) => ui::warn(&format!("{} — ignoré : {e}", t.name)),
        }
    }
    println!();
    if rep.applied > 0 {
        ui::ok(&format!("{} optimisation(s) appliquée(s). Tout est annulable via « Annuler des optimisations ».", rep.applied));
        if rep.needs_reboot {
            ui::warn("Redémarrez le PC pour que tous les réglages prennent effet.");
        } else if rep.needs_logoff {
            ui::warn("Déconnectez-vous / reconnectez-vous pour que tous les réglages prennent effet.");
        }
    }
    if !admin_skipped.is_empty() {
        ui::info(&format!(
            "{} réglage(s) supplémentaire(s) disponible(s) en mode administrateur.",
            admin_skipped.len()
        ));
    }
    rep
}

// ───────────────────────── Restauration ─────────────────────────

pub fn restore(opts: &Opts) {
    ui::header("Annuler des optimisations");
    let mut store = Store::load();
    if store.entries.is_empty() {
        ui::ok("Aucune optimisation à annuler : Windows est dans son état d'origine (pour OptiMole).");
        return;
    }
    let ids: Vec<String> = store.entries.keys().cloned().collect();
    let items: Vec<String> = ids
        .iter()
        .map(|id| {
            let e = &store.entries[id];
            format!("{}  {}", e.name, style(format!("(appliqué le {})", e.applied_at)).dim())
        })
        .collect();
    let defaults = vec![true; ids.len()];
    let chosen = if opts.yes {
        (0..ids.len()).collect()
    } else {
        match ui::multi_select("Que voulez-vous remettre comme avant ?", &items, &defaults) {
            Some(s) => s,
            None => return,
        }
    };
    if chosen.is_empty() {
        return;
    }
    if opts.dry_run {
        for &k in &chosen {
            ui::dry(&format!("Restaurer : {}", store.entries[&ids[k]].name));
        }
        return;
    }
    let mut reboot = false;
    for &k in &chosen {
        let id = &ids[k];
        let entry = store.entries[id].clone();
        let errs = backup::restore_entry(&entry);
        if errs.is_empty() {
            ui::ok(&format!("Restauré : {}", entry.name));
            logx::log("RESTAURATION", &entry.name);
            store.entries.remove(id);
            reboot = true;
        } else {
            ui::warn(&format!("{} — partiellement restauré :", entry.name));
            for e in errs {
                ui::dim(&e);
            }
        }
    }
    if let Err(e) = store.save() {
        ui::err(&format!("Impossible d'enregistrer la sauvegarde : {e}"));
    }
    if reboot {
        ui::info("Un redémarrage garantit que tous les réglages d'origine sont repris.");
    }
}
