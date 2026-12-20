//! Optimisations de Windows : uniquement des réglages documentés, réversibles,
//! sauvegardés avant modification (voir backup.rs) et annulables via
//! « Annuler des optimisations ».
//!
//! Volontairement EXCLU (mythes ou risques) : désactiver SysMain/Superfetch,
//! désactiver l'indexation, désactiver Windows Defender, vider Prefetch,
//! réinitialiser Winsock, modifier le fichier d'échange, « nettoyeurs de registre ».

use crate::i18n::{tr, trc, trcf};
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
    let plugged = laptop && sys::on_ac_power();
    let laptop_note = if plugged {
        tr(
            "PC portable branché : parfait pour jouer, mais l'autonomie baissera une fois débranché",
            "Laptop plugged in: great for gaming, but battery life drops once unplugged",
        )
    } else {
        tr("portable détecté : autonomie réduite sur batterie", "laptop detected: shorter battery life")
    };
    vec![
        Tweak {
            id: "power_high",
            name: tr("Mode d'alimentation « Performances élevées »", "“High performance” power plan"),
            desc: tr("Le processeur ne descend plus en fréquence basse : moins de latence et de micro-lags.", "The CPU stops dropping to low clock speeds: less latency and fewer micro-stutters."),
            admin: false,
            after: After::Now,
            recommended: !laptop,
            gaming: !laptop,
            warning: if laptop { Some(laptop_note) } else { None },
            action: Action::PowerHigh,
        },
        Tweak {
            id: "game_mode",
            name: tr("Activer le Mode Jeu de Windows", "Turn on Windows Game Mode"),
            desc: tr("Windows donne la priorité au jeu et suspend les mises à jour pendant que vous jouez.", "Windows prioritises your game and pauses updates while you play."),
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
            name: tr("Couper l'enregistrement vidéo en arrière-plan (Game DVR)", "Turn off background video recording (Game DVR)"),
            desc: tr("La Xbox Game Bar enregistre en continu en arrière-plan : cause fréquente de pertes de FPS.", "The Xbox Game Bar keeps recording in the background, a common cause of FPS drops."),
            admin: false,
            after: After::Now,
            recommended: true,
            gaming: true,
            warning: Some(tr("la capture Win+Alt+R de la Game Bar sera désactivée (réactivable)", "Game Bar's Win+Alt+R capture will be off (you can turn it back on)")),
            action: Action::Reg(vec![
                reg(Hkcu, r"System\GameConfigStore", "GameDVR_Enabled", Dword(0)),
                reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\GameDVR", "AppCaptureEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "menu_delay",
            name: tr("Menus plus réactifs", "Snappier menus"),
            desc: tr("Réduit le délai d'ouverture des menus de 400 ms à 100 ms.", "Cuts the menu opening delay from 400 ms to 100 ms."),
            admin: false,
            after: After::Logoff,
            recommended: true,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg_max(Hkcu, r"Control Panel\Desktop", "MenuShowDelay", Sz("100"))]),
        },
        Tweak {
            id: "ads_off",
            name: tr("Couper les suggestions, pubs et installations auto d'applis", "Turn off suggestions, ads and automatic app installs"),
            desc: tr("Windows arrête de télécharger des « suggestions » et des applis sponsorisées en arrière-plan.", "Windows stops downloading “suggestions” and sponsored apps in the background."),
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
            name: tr("Désactiver l'identifiant publicitaire et les « expériences personnalisées »", "Turn off the advertising ID and “tailored experiences”"),
            desc: tr("Moins de collecte et de traitements en arrière-plan.", "Less data collection and background processing."),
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
            name: tr("Priorité CPU/GPU aux jeux (planificateur multimédia)", "CPU/GPU priority for games (multimedia scheduler)"),
            desc: tr("Réserve moins de CPU aux tâches de fond (20 % → 10 %) et donne la priorité « Haute » aux jeux.", "Reserves less CPU for background tasks (20% → 10%) and gives games “High” priority."),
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
            name: tr("Planification GPU à accélération matérielle (HAGS)", "Hardware-accelerated GPU scheduling (HAGS)"),
            desc: tr("Réduit la latence CPU→GPU ; requis pour la génération d'images DLSS 3. Sans effet si le GPU ne le gère pas.", "Lowers CPU→GPU latency; required for DLSS 3 frame generation. No effect if the GPU doesn't support it."),
            admin: true,
            after: After::Reboot,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers", "HwSchMode", Dword(2))]),
        },
        Tweak {
            id: "power_throttling_off",
            name: tr("Désactiver le bridage des applis en arrière-plan (Power Throttling)", "Turn off background app throttling (Power Throttling)"),
            desc: tr("Évite que Discord, OBS, etc. soient ralentis quand ils ne sont pas au premier plan.", "Keeps Discord, OBS and the like from slowing down when they're not in front."),
            admin: true,
            after: After::Reboot,
            recommended: false,
            gaming: !laptop,
            warning: if laptop { Some(laptop_note) } else { None },
            action: Action::Reg(vec![reg(Hklm, r"SYSTEM\CurrentControlSet\Control\Power\PowerThrottling", "PowerThrottlingOff", Dword(1))]),
        },
        Tweak {
            id: "do_lan_only",
            name: tr("Ne plus partager les mises à jour Windows sur Internet", "Stop sharing Windows updates over the internet"),
            desc: tr("Windows arrête d'envoyer des mises à jour à d'autres PC (bande passante montante → ping plus stable).", "Windows stops uploading updates to other PCs (frees upload bandwidth for a steadier ping)."),
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: true,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization", "DODownloadMode", Dword(1))]),
        },
        Tweak {
            id: "mouse_accel_off",
            name: tr("Désactiver l'accélération de la souris", "Turn off mouse acceleration"),
            desc: tr("Visée plus précise et constante (« Améliorer la précision du pointeur » décoché).", "More precise, consistent aim (“Enhance pointer precision” unchecked)."),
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
            name: tr("Réduire les animations de fenêtres", "Reduce window animations"),
            desc: tr("Fenêtres et barre des tâches instantanées ; utile sur les PC modestes.", "Instant windows and taskbar; useful on modest PCs."),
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
            name: tr("Désactiver les effets de transparence", "Turn off transparency effects"),
            desc: tr("Allège le travail du GPU pour l'interface ; utile sur les PC portables / GPU intégrés.", "Lightens the GPU's load for the interface; useful on laptops and integrated GPUs."),
            admin: false,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency", Dword(0))]),
        },
        Tweak {
            id: "startup_delay_off",
            name: tr("Supprimer le délai de lancement des applis au démarrage", "Remove the startup app delay"),
            desc: tr("Windows attend ~10 s avant de lancer les applis de démarrage ; ce délai est retiré.", "Windows waits about 10 s before launching startup apps; this removes the wait."),
            admin: false,
            after: After::Reboot,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg_max(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize", "StartupDelayInMSec", Dword(0))]),
        },
        Tweak {
            id: "background_apps_off",
            name: tr("Bloquer les applis du Store en arrière-plan", "Block Store apps in the background"),
            desc: tr("Les applis du Microsoft Store ne tournent plus en arrière-plan (moins de RAM/CPU utilisés).", "Microsoft Store apps stop running in the background (less RAM and CPU used)."),
            admin: false,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some(tr("les notifications des applis du Store (WhatsApp, Mail…) peuvent ne plus arriver", "notifications from Store apps (WhatsApp, Mail…) may stop arriving")),
            action: Action::Reg(vec![reg(Hkcu, r"Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications", "GlobalUserDisabled", Dword(1))]),
        },
        Tweak {
            id: "edge_background_off",
            name: tr("Empêcher Edge de tourner en arrière-plan", "Stop Edge from running in the background"),
            desc: tr("Désactive le « Démarrage rapide » d'Edge et son exécution après fermeture (libère de la RAM).", "Turns off Edge “Startup boost” and running after it's closed (frees RAM)."),
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some(tr("Edge affichera « géré par votre organisation » (normal : c'est une stratégie locale)", "Edge will show “managed by your organization” (expected: it's a local policy)")),
            action: Action::Reg(vec![
                reg(Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "StartupBoostEnabled", Dword(0)),
                reg(Hklm, r"SOFTWARE\Policies\Microsoft\Edge", "BackgroundModeEnabled", Dword(0)),
            ]),
        },
        Tweak {
            id: "widgets_off",
            name: tr("Désactiver les Widgets (actualités/météo)", "Turn off Widgets (news/weather)"),
            desc: tr("Supprime le panneau Widgets et ses processus en arrière-plan (Windows 11).", "Removes the Widgets panel and its background processes (Windows 11)."),
            admin: true,
            after: After::Logoff,
            recommended: false,
            gaming: false,
            warning: None,
            action: Action::Reg(vec![reg(Hklm, r"SOFTWARE\Policies\Microsoft\Dsh", "AllowNewsAndInterests", Dword(0))]),
        },
        Tweak {
            id: "hibernate_off",
            name: tr("Désactiver la mise en veille prolongée (libère l'espace de hiberfil.sys)", "Turn off hibernation (frees hiberfil.sys space)"),
            desc: tr("Libère plusieurs Go sur C: (taille ≈ RAM). Désactive aussi le « Démarrage rapide ».", "Frees several GB on C: (about the size of your RAM). Also turns off Fast Startup."),
            admin: true,
            after: After::Now,
            recommended: false,
            gaming: false,
            warning: Some(tr("déconseillé sur portable (plus de veille prolongée)", "not advised on laptops (no more hibernation)")),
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

/// Process Lasso gère lui-même les modes d'alimentation : OptiMole n'y touche pas.
/// Groupes affichés dans la rubrique Optimisation.
pub fn groups() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        (tr("Jeux et fluidité", "Gaming and smoothness"), vec!["game_mode", "game_dvr_off", "mm_gaming", "hags", "mouse_accel_off", "do_lan_only"]),
        (tr("Réactivité de Windows", "Windows responsiveness"), vec!["menu_delay", "animations_off", "transparency_off", "startup_delay_off"]),
        (tr("Arrière-plan et vie privée", "Background and privacy"), vec!["ads_off", "privacy_ads", "background_apps_off", "edge_background_off", "widgets_off", "power_throttling_off"]),
        (tr("Énergie et disque", "Power and disk"), vec!["power_high", "hibernate_off"]),
    ]
}

pub fn process_lasso_running() -> bool {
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

/// GUID du mode d'alimentation actif.
pub fn active_scheme_guid() -> Option<String> {
    active_scheme().map(|(g, _)| g)
}

/// GUID du mode « Performances élevées » (créé si Windows le masque).
pub fn high_perf_scheme() -> Result<String, String> {
    ensure_high_perf_scheme()
}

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
    Err(tr("ce PC n'expose pas le mode « Performances élevées »", "this PC doesn't offer the “High performance” plan").into())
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
                        _ => trc("(binaire)", "(binary)").into(),
                    })
                    .unwrap_or_else(|| trc("(absent)", "(missing)").into());
                let new = match s.val {
                    Val::Dword(v) => v.to_string(),
                    Val::Sz(v) => v.to_string(),
                };
                format!("{}\\{} › {} : {} → {}", s.hive.label(), s.path, s.name, cur, new)
            })
            .collect(),
        Action::PowerHigh => vec![trc("powercfg /setactive <Performances élevées>", "powercfg /setactive <High performance>").into()],
        Action::HibernateOff => vec!["powercfg /hibernate off".into()],
    }
}

/// Applique un réglage ; un échec est noté dans le journal avec sa raison.
pub fn apply(t: &Tweak, store: &mut Store) -> Result<(), String> {
    let r = apply_inner(t, store);
    if let Err(e) = &r {
        logx::log("ECHEC", &format!("{} ({}) : {e}", t.name, t.id));
    }
    r
}

fn apply_inner(t: &Tweak, store: &mut Store) -> Result<(), String> {
    if t.admin && !sys::is_admin() {
        return Err(tr("droits administrateur requis", "administrator rights required").into());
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
                return Err(tr("Process Lasso gère déjà les modes d'alimentation (réglage laissé à Process Lasso)", "Process Lasso already manages power plans (left to Process Lasso)").into());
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
        trc("Recommandé — réglages sûrs pour tous les PC", "Recommended — safe settings for any PC"),
        trc("Gaming     — recommandé + réglages pour les jeux (FPS, latence, ping)", "Gaming      — recommended + game settings (FPS, latency, ping)"),
        trc("Personnalisé — choisir chaque réglage", "Custom      — pick each setting"),
    ];
    match ui::select(trc("Quel profil d'optimisation ?", "Which tuning profile?"), &items, 0)? {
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
    ui::header(trc("Optimisation de Windows", "Tuning Windows"));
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
    let sp = ui::spinner(trc("Lecture de la configuration actuelle…", "Reading the current configuration…"));
    let states: Vec<Option<bool>> = tweaks.iter().map(is_applied).collect();
    sp.finish_and_clear();

    let already: Vec<&Tweak> = tweaks.iter().zip(&states).filter(|(_, s)| **s == Some(true)).map(|(t, _)| t).collect();
    if !already.is_empty() {
        ui::sub(trc("Déjà optimisé", "Already tuned"));
        for t in &already {
            ui::ok(t.name);
        }
        println!();
    }

    let candidates: Vec<usize> = (0..tweaks.len())
        .filter(|&i| states[i] != Some(true))
        .filter(|&i| !tweaks[i].admin || sys::is_admin() || opts.dry_run)
        .collect();
    let admin_skipped: Vec<&Tweak> = (0..tweaks.len())
        .filter(|&i| states[i] != Some(true) && tweaks[i].admin && !sys::is_admin() && !opts.dry_run)
        .map(|i| &tweaks[i])
        .collect();

    if candidates.is_empty() {
        ui::ok(trc("Tous les réglages disponibles sont déjà appliqués.", "Every available setting is already applied."));
        if !admin_skipped.is_empty() {
            ui::info(&trcf("{0} réglages supplémentaires sont disponibles en mode administrateur.", "{0} more settings are available in administrator mode.", &[&admin_skipped.len()]));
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
            After::Reboot => s.push_str(trc(" [redémarrage]", " [restart]")),
            After::Logoff => s.push_str(trc(" [reconnexion]", " [sign out]")),
            After::Now => {}
        }
        s
    };
    ui::sub(trc("Réglages disponibles", "Available settings"));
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
        match ui::multi_select(trc("Réglages à appliquer", "Settings to apply"), &items, &defaults) {
            Some(sel) => sel.into_iter().map(|k| candidates[k]).collect(),
            None => {
                ui::info(trc("Optimisation annulée.", "Tuning cancelled."));
                return rep;
            }
        }
    };
    if chosen.is_empty() {
        ui::info(trc("Aucun réglage sélectionné.", "No setting selected."));
        return rep;
    }

    if opts.dry_run {
        ui::sub(trc("Aperçu (rien n'est modifié)", "Preview (nothing is changed)"));
        for &i in &chosen {
            ui::dry(tweaks[i].name);
            for c in describe_changes(&tweaks[i]) {
                ui::dim(&c);
            }
        }
        return rep;
    }

    if sys::is_admin() && ui::confirm(trc("Créer d'abord un point de restauration système ? (recommandé)", "Create a system restore point first? (recommended)"), true, opts.yes) {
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
            Err(e) => ui::warn(&trcf("{0} — ignoré : {1}", "{0} — skipped: {1}", &[&t.name, &e])),
        }
    }
    println!();
    if rep.applied > 0 {
        ui::ok(&trcf(
            "{0} optimisation(s) appliquée(s). Tout est annulable via « Annuler des optimisations ».",
            "{0} setting(s) applied. Everything can be undone from “Undo settings”.",
            &[&rep.applied],
        ));
        if rep.needs_reboot {
            ui::warn(trc("Redémarrez le PC pour que tous les réglages prennent effet.", "Restart the PC for every setting to take effect."));
        } else if rep.needs_logoff {
            ui::warn(trc("Déconnectez-vous / reconnectez-vous pour que tous les réglages prennent effet.", "Sign out and back in for every setting to take effect."));
        }
    }
    if !admin_skipped.is_empty() {
        ui::info(&trcf(
            "{0} réglage(s) supplémentaire(s) disponible(s) en mode administrateur.",
            "{0} more setting(s) available in administrator mode.",
            &[&admin_skipped.len()],
        ));
    }
    rep
}

// ───────────────────────── Restauration ─────────────────────────

pub fn restore(opts: &Opts) {
    ui::header(trc("Annuler des optimisations", "Undo settings"));
    let mut store = Store::load();
    if store.entries.is_empty() {
        ui::ok(trc(
            "Aucune optimisation à annuler : Windows est dans son état d'origine (pour OptiMole).",
            "Nothing to undo: Windows is in its original state (as far as OptiMole is concerned).",
        ));
        return;
    }
    let ids: Vec<String> = store.entries.keys().cloned().collect();
    let items: Vec<String> = ids
        .iter()
        .map(|id| {
            let e = &store.entries[id];
            format!("{}  {}", e.name, style(trcf("(appliqué le {0})", "(applied {0})", &[&e.applied_at])).dim())
        })
        .collect();
    let defaults = vec![true; ids.len()];
    let chosen = if opts.yes {
        (0..ids.len()).collect()
    } else {
        match ui::multi_select(trc("Que voulez-vous remettre comme avant ?", "What do you want to put back?"), &items, &defaults) {
            Some(s) => s,
            None => return,
        }
    };
    if chosen.is_empty() {
        return;
    }
    if opts.dry_run {
        for &k in &chosen {
            ui::dry(&trcf("Restaurer : {0}", "Restore: {0}", &[&store.entries[&ids[k]].name]));
        }
        return;
    }
    let mut reboot = false;
    for &k in &chosen {
        let id = &ids[k];
        let entry = store.entries[id].clone();
        let errs = backup::restore_entry(&entry);
        if errs.is_empty() {
            ui::ok(&trcf("Restauré : {0}", "Restored: {0}", &[&entry.name]));
            logx::log("RESTAURATION", &entry.name);
            store.entries.remove(id);
            reboot = true;
        } else {
            ui::warn(&trcf("{0} — partiellement restauré :", "{0} — partly restored:", &[&entry.name]));
            for e in errs {
                ui::dim(&e);
            }
        }
    }
    if let Err(e) = store.save() {
        ui::err(&trcf("Impossible d'enregistrer la sauvegarde : {0}", "Could not save the backup: {0}", &[&e]));
    }
    if reboot {
        ui::info(trc("Un redémarrage garantit que tous les réglages d'origine sont repris.", "A restart makes sure every original setting is back."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = r"Software\OptiMole-Test-Optimize";

    #[test]
    fn a_value_that_is_already_better_is_kept() {
        backup::write_string(Hive::Hkcu, KEY, "Delay", "0").unwrap();
        let set = RegSet { hive: Hive::Hkcu, path: KEY, name: "Delay", val: Val::Sz("100"), cmp: Cmp::AtMost };
        assert!(set.satisfied(), "0 ms est déjà mieux que 100 ms");
        backup::write_string(Hive::Hkcu, KEY, "Delay", "400").unwrap();
        assert!(!set.satisfied());
        let exact = RegSet { hive: Hive::Hkcu, path: KEY, name: "Flag", val: Val::Dword(1), cmp: Cmp::Eq };
        assert!(!exact.satisfied(), "valeur absente");
        backup::write_dword(Hive::Hkcu, KEY, "Flag", 1).unwrap();
        assert!(exact.satisfied());
        let _ = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey_all(KEY);
    }

    #[test]
    fn catalog_is_consistent() {
        let all = catalog();
        let mut ids: Vec<_> = all.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "identifiants en double");
        for t in &all {
            if let Action::Reg(sets) = &t.action {
                for s in sets {
                    // tout réglage machine (HKLM) doit demander les droits administrateur
                    assert!(s.hive == Hive::Hkcu || t.admin, "{}", t.id);
                }
            }
        }
    }
}
