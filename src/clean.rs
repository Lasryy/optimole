//! Nettoyage des fichiers inutiles (caches, temporaires, journaux, rapports).
//!
//! Règles de sécurité appliquées à CHAQUE fichier :
//!  - uniquement dans des dossiers de cache/temp connus (liste ci-dessous) ;
//!  - jamais si l'application propriétaire est ouverte ;
//!  - jamais à travers un lien symbolique ou une jonction ;
//!  - seulement les fichiers plus vieux que l'âge minimal de la cible ;
//!  - les documents (docx, pdf, photos…) ne sont jamais supprimés des dossiers temporaires ;
//!  - un fichier verrouillé (en cours d'utilisation) est simplement ignoré ;
//!  - les dossiers ne sont supprimés que s'ils sont vides.

use crate::i18n::{tr, trc, trcf};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use console::style;

use crate::procs::Running;
use crate::safety::{self, Guard};
use crate::{logx, sys, ui, Opts};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Systeme,
    Navigateurs,
    Applications,
    Jeux,
    Gpu,
    Dev,
    Corbeille,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Systeme => tr("Système", "System"),
            Category::Navigateurs => tr("Navigateurs", "Browsers"),
            Category::Applications => tr("Applications", "Apps"),
            Category::Jeux => tr("Jeux", "Games"),
            Category::Gpu => tr("Shaders GPU", "GPU shaders"),
            Category::Dev => tr("Développement", "Development"),
            Category::Corbeille => tr("Corbeille", "Recycle Bin"),
        }
    }
}

pub enum Kind {
    /// Vider le contenu de ces dossiers (jamais le dossier lui-même).
    Dirs(Vec<PathBuf>),
    /// Seulement les fichiers d'extension donnée (et préfixe de nom optionnel).
    Files {
        dirs: Vec<PathBuf>,
        exts: &'static [&'static str],
        prefix: Option<&'static str>,
        recursive: bool,
    },
    RecycleBin,
    DeliveryOptimization,
}

pub struct Target {
    pub name: String,
    pub category: Category,
    pub kind: Kind,
    pub min_age_days: u64,
    pub processes: &'static [&'static str],
    pub admin: bool,
    pub default_on: bool,
    pub keep_user_docs: bool,
    pub note: Option<&'static str>,
}

impl Target {
    fn dirs(name: &str, cat: Category, dirs: Vec<PathBuf>, procs: &'static [&'static str]) -> Self {
        Target {
            name: name.to_string(),
            category: cat,
            kind: Kind::Dirs(dirs),
            min_age_days: 0,
            processes: procs,
            admin: false,
            default_on: true,
            keep_user_docs: false,
            note: None,
        }
    }
    fn age(mut self, d: u64) -> Self {
        self.min_age_days = d;
        self
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    fn admin(mut self) -> Self {
        self.admin = true;
        self
    }
    fn off(mut self) -> Self {
        self.default_on = false;
        self
    }
    fn docs(mut self) -> Self {
        self.keep_user_docs = true;
        self
    }
    fn note(mut self, n: &'static str) -> Self {
        self.note = Some(n);
        self
    }
}

#[derive(Default)]
pub struct Scan {
    pub files: Vec<(PathBuf, u64)>,
    pub dirs: Vec<PathBuf>,
    pub bytes: u64,
    pub blocked: Option<String>,
}

// ───────────────────────────── Catalogue ─────────────────────────────

const CHROMIUM_PROFILE_LEAVES: &[&str] = &[
    "Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache",
];
const CHROMIUM_ROOT_LEAVES: &[&str] = &["ShaderCache", "GrShaderCache", "GraphiteDawnCache"];
const ELECTRON_LEAVES: &[&str] = &[
    "Cache", "Code Cache", "GPUCache", "DawnCache", "DawnGraphiteCache", "DawnWebGPUCache",
];

/// Sous-dossiers directs (hors liens/jonctions).
fn child_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| {
            let p = e.path();
            let md = fs::symlink_metadata(&p).ok()?;
            (md.is_dir() && !safety::is_reparse(&md)).then_some(p)
        })
        .collect()
}

fn leaves(root: &Path, names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| root.join(n)).filter(|p| p.is_dir()).collect()
}

/// Caches d'un navigateur Chromium : feuilles de cache de chaque profil + racine.
fn chromium(user_data: &Path) -> Vec<PathBuf> {
    let mut v = leaves(user_data, CHROMIUM_ROOT_LEAVES);
    for profile in child_dirs(user_data) {
        v.extend(leaves(&profile, CHROMIUM_PROFILE_LEAVES));
    }
    v
}

/// Profil CEF/Chromium embarqué (launchers de jeux) : feuilles de cache à la
/// racine (ancien format) et dans chaque profil, jamais le reste.
fn cef_cache_leaves(root: &Path) -> Vec<PathBuf> {
    let mut v = leaves(root, CHROMIUM_PROFILE_LEAVES);
    v.extend(chromium(root));
    v
}

#[cfg(windows)]
#[allow(clippy::vec_init_then_push)] // un catalogue lisible, une entrée par bloc
pub fn catalog() -> Vec<Target> {
    use Category::*;
    let local = sys::env_path("LOCALAPPDATA").unwrap_or_default();
    let roaming = sys::env_path("APPDATA").unwrap_or_default();
    let temp = sys::env_path("TEMP").unwrap_or_else(|| local.join("Temp"));
    let win = sys::windir();
    let pdata = sys::env_path("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let home = sys::env_path("USERPROFILE").unwrap_or_default();
    let mut t = Vec::new();

    // ── Système (utilisateur)
    t.push(
        Target::dirs(tr("Fichiers temporaires de l'utilisateur", "User temporary files"), Systeme, vec![temp], &[])
            .age(2)
            .docs()
            .note(tr("fichiers de plus de 2 jours ; documents et fichiers ouverts ignorés", "files older than 2 days; documents and open files are skipped")),
    );
    t.push(
        Target::dirs(
            tr("Cache Internet de Windows (INetCache)", "Windows Internet cache (INetCache)"),
            Systeme,
            vec![local.join(r"Microsoft\Windows\INetCache")],
            &[],
        )
        .age(7)
        .docs()
        .note(tr("pièces jointes Outlook et documents Office protégés", "Outlook attachments and Office documents are protected")),
    );
    t.push(
        Target::dirs(
            tr("Rapports d'erreurs Windows", "Windows error reports"),
            Systeme,
            vec![
                local.join(r"Microsoft\Windows\WER\ReportArchive"),
                local.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            &[],
        )
        .age(7),
    );
    t.push(Target {
        kind: Kind::Files {
            dirs: vec![local.join("CrashDumps")],
            exts: &["dmp"],
            prefix: None,
            recursive: false,
        },
        ..Target::dirs(tr("Vidages mémoire d'applications plantées", "Crashed app memory dumps"), Systeme, vec![], &[]).age(7)
    });
    t.push(Target {
        kind: Kind::Files {
            dirs: vec![local.join(r"Microsoft\Windows\Explorer")],
            exts: &["db"],
            prefix: Some("thumbcache_"),
            recursive: false,
        },
        ..Target::dirs(tr("Cache des miniatures de l'Explorateur", "File Explorer thumbnail cache"), Systeme, vec![], &[])
            .off()
            .note(tr("régénéré automatiquement ; dossiers d'images un peu plus lents la 1re fois", "rebuilt automatically; picture folders open a bit slower the first time"))
    });

    // ── Système (administrateur)
    t.push(
        Target::dirs(tr("Fichiers temporaires de Windows", "Windows temporary files"), Systeme, vec![win.join("Temp")], &[])
            .age(7)
            .docs()
            .admin(),
    );
    t.push(
        Target::dirs(
            tr("Rapports d'erreurs Windows (système)", "Windows error reports (system)"),
            Systeme,
            vec![
                pdata.join(r"Microsoft\Windows\WER\ReportArchive"),
                pdata.join(r"Microsoft\Windows\WER\ReportQueue"),
            ],
            &[],
        )
        .age(7)
        .admin(),
    );
    t.push(Target {
        kind: Kind::Files {
            dirs: vec![win.join("Minidump"), win.join("LiveKernelReports")],
            exts: &["dmp"],
            prefix: None,
            recursive: true,
        },
        ..Target::dirs(tr("Vidages mémoire système (écrans bleus)", "System memory dumps (blue screens)"), Systeme, vec![], &[])
            .age(30)
            .admin()
            .note(tr("plus de 30 jours", "older than 30 days"))
    });
    t.push(Target {
        kind: Kind::Files {
            dirs: vec![win.join(r"Logs\CBS")],
            exts: &["cab", "log"],
            prefix: Some("cbspersist_"),
            recursive: false,
        },
        ..Target::dirs(tr("Anciens journaux de maintenance Windows (CBS)", "Old Windows servicing logs (CBS)"), Systeme, vec![], &[])
            .age(30)
            .admin()
    });
    t.push(
        Target::dirs(
            tr("Installeurs de pilotes NVIDIA décompressés", "Extracted NVIDIA driver installers"),
            Systeme,
            vec![sys::system_drive().join(r"NVIDIA\DisplayDriver")],
            &[],
        )
        .age(7)
        .admin()
        .note(tr("copies d'installation ; le pilote installé n'en a pas besoin", "setup copies; the installed driver doesn't need them")),
    );
    t.push(Target {
        kind: Kind::DeliveryOptimization,
        ..Target::dirs(tr("Cache d'optimisation de distribution (Windows Update)", "Delivery Optimization cache (Windows Update)"), Systeme, vec![], &[])
            .admin()
            .note(tr("supprimé par Windows lui-même (Delete-DeliveryOptimizationCache)", "removed by Windows itself (Delete-DeliveryOptimizationCache)"))
    });

    // ── Navigateurs
    let browsers: [(&str, PathBuf, &'static [&'static str]); 5] = [
        ("Google Chrome", local.join(r"Google\Chrome\User Data"), &["chrome"]),
        ("Microsoft Edge", local.join(r"Microsoft\Edge\User Data"), &["msedge"]),
        ("Brave", local.join(r"BraveSoftware\Brave-Browser\User Data"), &["brave"]),
        ("Vivaldi", local.join(r"Vivaldi\User Data"), &["vivaldi"]),
        ("Chromium", local.join(r"Chromium\User Data"), &["chrome", "chromium"]),
    ];
    for (name, root, procs) in browsers {
        t.push(Target::dirs(&format!("{name} (cache)"), Navigateurs, chromium(&root), procs));
    }
    for (name, dir) in [("Opera", "Opera Stable"), ("Opera GX", "Opera GX Stable")] {
        let mut dirs = Vec::new();
        for base in [roaming.join("Opera Software").join(dir), local.join("Opera Software").join(dir)] {
            dirs.extend(leaves(&base, CHROMIUM_PROFILE_LEAVES));
            dirs.extend(leaves(&base, CHROMIUM_ROOT_LEAVES));
            for p in child_dirs(&base) {
                dirs.extend(leaves(&p, CHROMIUM_PROFILE_LEAVES));
            }
        }
        t.push(Target::dirs(&format!("{name} (cache)"), Navigateurs, dirs, &["opera"]));
    }
    let mut ff = Vec::new();
    for p in child_dirs(&local.join(r"Mozilla\Firefox\Profiles")) {
        ff.extend(leaves(&p, &["cache2", "startupCache"]));
    }
    for p in child_dirs(&roaming.join(r"Mozilla\Firefox\Profiles")) {
        ff.extend(leaves(&p, &["shader-cache"]));
    }
    t.push(Target::dirs("Mozilla Firefox (cache)", Navigateurs, ff, &["firefox"]));

    // ── Applications
    let electron: [(&str, PathBuf, &'static [&'static str]); 9] = [
        ("Discord", roaming.join("discord"), &["discord"]),
        ("Discord PTB", roaming.join("discordptb"), &["discordptb"]),
        ("Discord Canary", roaming.join("discordcanary"), &["discordcanary"]),
        ("Slack", roaming.join("Slack"), &["slack"]),
        (tr("Microsoft Teams (classique)", "Microsoft Teams (classic)"), roaming.join(r"Microsoft\Teams"), &["teams"]),
        ("Notion", roaming.join("Notion"), &["notion"]),
        ("Obsidian", roaming.join("obsidian"), &["obsidian"]),
        (tr("WhatsApp (bureau, ancienne version)", "WhatsApp (desktop, legacy)"), roaming.join("WhatsApp"), &["whatsapp"]),
        ("Figma", roaming.join("Figma\\DesktopProfile"), &["figma"]),
    ];
    for (name, root, procs) in electron {
        t.push(Target::dirs(&format!("{name} (cache)"), Applications, leaves(&root, ELECTRON_LEAVES), procs));
    }
    let mut teams = Vec::new();
    for p in child_dirs(&local.join(r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView")) {
        teams.extend(leaves(&p, &["Cache", "Code Cache", "GPUCache"]));
    }
    t.push(Target::dirs("Microsoft Teams (cache)", Applications, teams, &["ms-teams", "msteams"]));
    let editor_leaves = &["Cache", "CachedData", "Code Cache", "GPUCache", "CachedExtensionVSIXs", "DawnGraphiteCache", "DawnWebGPUCache"];
    for (name, dir, procs) in [
        ("Visual Studio Code", "Code", &["code"] as &'static [&'static str]),
        ("Cursor", "Cursor", &["cursor"]),
        ("Windsurf", "Windsurf", &["windsurf"]),
    ] {
        t.push(Target::dirs(&format!("{name} (cache)"), Applications, leaves(&roaming.join(dir), editor_leaves), procs));
    }

    // ── Jeux (launchers ; jamais les jeux ni les sauvegardes)
    t.push(Target::dirs(
        tr("Steam (cache web)", "Steam (web cache)"),
        Jeux,
        // htmlcache est un profil Chromium complet (connexions, stockage web) :
        // seules ses feuilles de cache sont visées.
        cef_cache_leaves(&local.join(r"Steam\htmlcache")),
        &["steam", "steamwebhelper"],
    ));
    let epic: Vec<PathBuf> = child_dirs(&local.join(r"EpicGamesLauncher\Saved"))
        .into_iter()
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase().starts_with("webcache"))
                .unwrap_or(false)
        })
        .flat_map(|p| cef_cache_leaves(&p))
        .collect();
    t.push(Target::dirs(tr("Epic Games Launcher (cache web)", "Epic Games Launcher (web cache)"), Jeux, epic, &["epicgameslauncher"]));
    let mut bnet = leaves(&local.join("Battle.net"), &["Cache"]);
    for p in child_dirs(&local.join(r"Battle.net\BrowserCaches")) {
        bnet.extend(leaves(&p, &["Cache", "Code Cache", "GPUCache", "DawnCache"]));
    }
    t.push(Target::dirs("Battle.net (cache)", Jeux, bnet, &["battle.net"]));
    let mut ea = Vec::new();
    for p in child_dirs(&local.join(r"Electronic Arts\EA Desktop\CEF")) {
        ea.extend(leaves(&p.join(r"EADesktop\BrowserCache"), &["Cache", "Code Cache", "GPUCache", "DawnCache"]));
    }
    t.push(Target::dirs("EA app (cache)", Jeux, ea, &["eadesktop", "eabackgroundservice", "origin"]));
    t.push(Target::dirs(
        "Ubisoft Connect (cache)",
        Jeux,
        leaves(
            &local.join(r"Ubisoft Game Launcher\cache\http2\Default"),
            &["Cache", "Code Cache", "GPUCache"],
        ),
        &["upc", "ubisoftconnect"],
    ));

    // ── Shaders GPU (désactivé par défaut : provoque des saccades au 1er lancement des jeux)
    let shader_note: &str = tr("déconseillé si vous jouez : les jeux recompileront leurs shaders (saccades temporaires)", "not advised if you play: games will rebuild their shaders (temporary stutter)");
    t.push(
        Target::dirs(
            tr("Cache de shaders NVIDIA", "NVIDIA shader cache"),
            Gpu,
            [local.join(r"NVIDIA\DXCache"), local.join(r"NVIDIA\GLCache"), local.join(r"NVIDIA Corporation\NV_Cache")]
                .into_iter()
                .filter(|p| p.is_dir())
                .collect(),
            &[],
        )
        .off()
        .note(shader_note),
    );
    t.push(
        Target::dirs(
            tr("Cache de shaders AMD", "AMD shader cache"),
            Gpu,
            leaves(&local.join("AMD"), &["DXCache", "GLCache", "VkCache", "DxcCache"]),
            &[],
        )
        .off()
        .note(shader_note),
    );
    t.push(
        Target::dirs(tr("Cache de shaders Intel", "Intel shader cache"), Gpu, leaves(&local.join("Intel"), &["ShaderCache"]), &[])
            .off()
            .note(shader_note),
    );
    t.push(
        Target::dirs(tr("Cache de shaders DirectX", "DirectX shader cache"), Gpu, leaves(&local, &["D3DSCache"]), &[])
            .off()
            .note(shader_note),
    );

    // ── Développement (désactivé par défaut : re-téléchargement nécessaire)
    let dev_note: &str = tr("re-téléchargé à la prochaine compilation", "downloaded again on the next build");
    t.push(Target::dirs(tr("Cache npm", "npm cache"), Dev, leaves(&local.join("npm-cache"), &["_cacache"]), &["node", "npm"]).off().note(dev_note));
    t.push(Target::dirs(tr("Cache Yarn (classique)", "Yarn cache (classic)"), Dev, leaves(&local.join("Yarn"), &["Cache"]), &["node", "yarn"]).off().note(dev_note));
    t.push(Target::dirs(tr("Cache pip", "pip cache"), Dev, leaves(&local.join("pip"), &["Cache"]), &["python", "pip", "py", "pythonw"]).off().note(dev_note));
    t.push(Target::dirs(tr("Cache HTTP NuGet", "NuGet HTTP cache"), Dev, leaves(&local.join("NuGet"), &["v3-cache"]), &["dotnet", "devenv", "msbuild"]).off().note(dev_note));
    t.push(Target::dirs(tr("Cache de compilation Go", "Go build cache"), Dev, leaves(&local, &["go-build"]), &["go", "gopls"]).off().note(dev_note));
    t.push(
        Target::dirs(
            tr("Archives de crates Cargo", "Cargo crate archives"),
            Dev,
            leaves(&home.join(r".cargo\registry"), &["cache"]),
            &["cargo", "rustc", "rust-analyzer"],
        )
        .off()
        .note(dev_note),
    );

    // ── Corbeille (jamais par défaut)
    t.push(Target {
        kind: Kind::RecycleBin,
        ..Target::dirs(tr("Vider la corbeille", "Empty the Recycle Bin"), Corbeille, vec![], &[])
            .off()
            .note(tr("supprime DÉFINITIVEMENT ce que vous avez mis à la corbeille", "PERMANENTLY deletes what you put in the Recycle Bin"))
    });

    t
}

// ───────────────────────────── Analyse ─────────────────────────────

/// Catalogue macOS : caches, journaux et fichiers temporaires de l'utilisateur, rien d'autre.
#[cfg(target_os = "macos")]
pub fn catalog() -> Vec<Target> {
    use Category::*;
    let home = sys::home();
    let lib = home.join("Library");
    let caches = lib.join("Caches");
    let support = lib.join("Application Support");
    let mut t = vec![
        Target::dirs(tr("Fichiers temporaires de l'utilisateur", "User temporary files"), Systeme, sys::env_path("TMPDIR").into_iter().collect(), &[])
            .age(2)
            .docs()
            .note(tr("fichiers de plus de 2 jours ; documents et fichiers ouverts ignorés", "files older than 2 days; documents and open files are skipped")),
        Target::dirs(tr("Journaux et rapports de plantage", "Logs and crash reports"), Systeme, vec![lib.join("Logs")], &[])
            .age(7)
            .note(tr("plus de 7 jours", "older than 7 days")),
    ];
    // navigateurs : seulement les feuilles de cache, jamais les profils
    let browsers: [(&str, &str, &str, &'static [&'static str]); 3] = [
        ("Google Chrome", "Google/Chrome", "Google/Chrome", &["Google Chrome"]),
        ("Microsoft Edge", "Microsoft Edge", "Microsoft Edge", &["Microsoft Edge"]),
        ("Brave", "BraveSoftware/Brave-Browser", "BraveSoftware/Brave-Browser", &["Brave Browser"]),
    ];
    for (name, sup, cache, procs) in browsers {
        let mut dirs = chromium(&support.join(sup));
        if caches.join(cache).is_dir() {
            dirs.push(caches.join(cache));
        }
        t.push(Target::dirs(&format!("{name} (cache)"), Navigateurs, dirs, procs));
    }
    let firefox: Vec<PathBuf> = child_dirs(&caches.join("Firefox/Profiles")).into_iter().map(|p| p.join("cache2")).filter(|p| p.is_dir()).collect();
    t.push(Target::dirs("Firefox (cache)", Navigateurs, firefox, &["firefox"]));
    t.push(Target::dirs("Safari (cache)", Navigateurs, vec![caches.join("com.apple.Safari")], &["Safari"]));
    // applis
    t.push(Target::dirs("Discord (cache)", Applications, leaves(&support.join("discord"), ELECTRON_LEAVES), &["Discord"]));
    t.push(Target::dirs("Slack (cache)", Applications, leaves(&support.join("Slack"), ELECTRON_LEAVES), &["Slack"]));
    t.push(Target::dirs("Spotify (cache)", Applications, vec![caches.join("com.spotify.client")], &["Spotify"]));
    t.push(Target::dirs("Visual Studio Code (cache)", Applications, leaves(&support.join("Code"), &["Cache", "CachedData", "Code Cache", "GPUCache"]), &["Code", "Electron"]));
    t.push(Target::dirs("Steam (cache)", Jeux, cef_cache_leaves(&support.join("Steam/config/htmlcache")), &["steam_osx", "steamwebhelper"]));
    // les autres caches d'applis : uniquement les fichiers anciens, jamais ceux d'Apple
    const HANDLED: &[&str] = &["google", "firefox", "com.spotify.client", "microsoft edge", "bravesoftware", "homebrew", "pip", "com.apple.safari"];
    let others: Vec<PathBuf> = child_dirs(&caches)
        .into_iter()
        .filter(|p| {
            let n = p.file_name().map(|f| f.to_string_lossy().to_lowercase()).unwrap_or_default();
            !n.starts_with("com.apple.") && !HANDLED.contains(&n.as_str())
        })
        .collect();
    t.push(
        Target::dirs(tr("Autres caches d'applis", "Other app caches"), Applications, others, &[])
            .age(3)
            .note(tr("fichiers de plus de 3 jours ; ceux d'Apple ne sont jamais touchés", "files older than 3 days; Apple's are never touched")),
    );
    // développement : désactivé par défaut (se reconstruit, mais prend du temps)
    let dev = lib.join("Developer");
    t.push(Target::dirs(tr("Xcode : fichiers de compilation", "Xcode: build files"), Dev, vec![dev.join("Xcode/DerivedData")], &["Xcode"]).off().note(tr("recréés à la prochaine compilation", "recreated on the next build")));
    t.push(Target::dirs(tr("Xcode : symboles des appareils", "Xcode: device symbols"), Dev, vec![dev.join("Xcode/iOS DeviceSupport")], &["Xcode"]).off().note(tr("recréés quand l'appareil est rebranché", "recreated when the device is plugged in again")));
    t.push(Target::dirs(tr("Simulateurs : caches", "Simulators: caches"), Dev, vec![dev.join("CoreSimulator/Caches")], &["Simulator"]).off());
    t.push(Target::dirs(tr("Homebrew : téléchargements", "Homebrew: downloads"), Dev, vec![caches.join("Homebrew")], &["brew"]).off());
    t.push(Target::dirs(tr("Caches npm et pip", "npm and pip caches"), Dev, vec![home.join(".npm/_cacache"), caches.join("pip")], &["node", "npm", "pip"]).off());
    t.push(Target::dirs(tr("Cargo : archives téléchargées", "Cargo: downloaded archives"), Dev, vec![home.join(".cargo/registry/cache")], &["cargo"]).off());
    t.push(Target {
        name: tr("Corbeille", "Recycle Bin").to_string(),
        category: Corbeille,
        kind: Kind::RecycleBin,
        min_age_days: 0,
        processes: &[],
        admin: false,
        default_on: false,
        keep_user_docs: false,
        note: Some(tr("vidage définitif, à cocher vous-même", "permanent, tick it yourself")),
    });
    t
}

fn file_is_old(md: &fs::Metadata, cutoff: SystemTime) -> bool {
    let m = md.modified().unwrap_or(SystemTime::now());
    let c = md.created().unwrap_or(m);
    m.max(c) <= cutoff
}

struct WalkCfg<'a> {
    guard: &'a Guard,
    cutoff: SystemTime,
    keep_docs: bool,
    exts: Option<&'static [&'static str]>,
    prefix: Option<&'static str>,
    recursive: bool,
}

fn matches_filter(p: &Path, cfg: &WalkCfg) -> bool {
    if cfg.keep_docs && safety::is_user_doc(p) {
        return false;
    }
    if let Some(exts) = cfg.exts {
        let ok = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| exts.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false);
        if !ok {
            return false;
        }
    }
    if let Some(pre) = cfg.prefix {
        let ok = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase().starts_with(pre))
            .unwrap_or(false);
        if !ok {
            return false;
        }
    }
    true
}

fn walk(dir: &Path, cfg: &WalkCfg, depth: u32, out: &mut Scan) {
    if depth > 48 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(md) = fs::symlink_metadata(&p) else {
            continue;
        };
        if safety::is_reparse(&md) || cfg.guard.check(&p).is_err() {
            continue; // lien/jonction ou chemin protégé : on n'y entre pas
        }
        if md.is_dir() {
            if !cfg.recursive {
                continue;
            }
            walk(&p, cfg, depth + 1, out);
            // Seulement les dossiers de contenu complet (pas de filtre d'extension).
            if cfg.exts.is_none() && file_is_old(&md, cfg.cutoff) {
                out.dirs.push(p); // post-ordre : les plus profonds d'abord
            }
        } else if file_is_old(&md, cfg.cutoff) && matches_filter(&p, cfg) {
            out.bytes += md.len();
            out.files.push((p, md.len()));
        }
    }
}

#[cfg(windows)]
fn dir_size_quick(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                if let Ok(md) = fs::symlink_metadata(e.path()) {
                    if safety::is_reparse(&md) {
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

#[cfg(windows)]
fn do_cache_dir() -> PathBuf {
    sys::windir().join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")
}

pub fn scan_target(t: &Target, running: &Running, guard: &Guard) -> Scan {
    let mut s = Scan::default();
    let cutoff = SystemTime::now() - Duration::from_secs(t.min_age_days * 86_400);

    match &t.kind {
        Kind::RecycleBin => {
            if let Some((bytes, _)) = sys::recycle_bin_info() {
                s.bytes = bytes;
            }
            return s;
        }
        #[cfg(not(windows))]
        Kind::DeliveryOptimization => return s,
        #[cfg(windows)]
        Kind::DeliveryOptimization => {
            if !sys::is_admin() {
                s.blocked = Some(tr("droits administrateur requis", "administrator rights required").into());
                return s;
            }
            s.bytes = dir_size_quick(&do_cache_dir());
            return s;
        }
        Kind::Dirs(dirs) | Kind::Files { dirs, .. } => {
            let (exts, prefix, recursive) = match &t.kind {
                Kind::Files { exts, prefix, recursive, .. } => (Some(*exts), *prefix, *recursive),
                _ => (None, None, true),
            };
            let cfg = WalkCfg { guard, cutoff, keep_docs: t.keep_user_docs, exts, prefix, recursive };
            for root in dirs {
                if !root.is_dir() {
                    continue;
                }
                if guard.is_whitelisted(root) {
                    continue;
                }
                // Le dossier racine ne doit pas passer par une jonction (sinon : ailleurs que prévu).
                if !safety::no_reparse_in_chain(root) {
                    continue;
                }
                if running.runs_from(root) {
                    s.blocked = Some(tr("un programme s'exécute depuis ce dossier", "a program is running from this folder").into());
                    continue;
                }
                walk(root, &cfg, 0, &mut s);
            }
        }
    }

    if s.bytes > 0 {
        if t.admin && !sys::is_admin() {
            s.blocked = Some(tr("droits administrateur requis", "administrator rights required").into());
        } else if let Some(p) = running.any(t.processes) {
            s.blocked = Some(crate::i18n::trf("{0} est ouvert — fermez-le pour nettoyer", "{0} is open — close it to clean", &[&p]));
        }
    }
    s
}

// ───────────────────────────── Suppression ─────────────────────────────

#[derive(Default)]
pub struct Outcome {
    pub freed: u64,
    pub deleted: u64,
    pub skipped: u64,
}

fn delete_scan(t: &Target, s: &Scan, guard: &Guard, tick: &mut dyn FnMut(u64)) -> Outcome {
    let mut o = Outcome::default();

    match &t.kind {
        Kind::RecycleBin => {
            if sys::empty_recycle_bin() {
                o.freed = s.bytes;
                o.deleted = 1;
                logx::log("CORBEILLE", &format!("vidée ({})", ui::fmt_bytes(s.bytes)));
            } else {
                o.skipped = 1;
            }
            return o;
        }
        #[cfg(not(windows))]
        Kind::DeliveryOptimization => return o,
        #[cfg(windows)]
        Kind::DeliveryOptimization => {
            let before = s.bytes;
            let (ok, out) = sys::powershell("Delete-DeliveryOptimizationCache -Force -ErrorAction Stop");
            if ok {
                let after = dir_size_quick(&do_cache_dir());
                o.freed = before.saturating_sub(after);
                o.deleted = 1;
                logx::log("OWNER", "Delete-DeliveryOptimizationCache");
            } else {
                o.skipped = 1;
                logx::log("ECHEC", &format!("Delete-DeliveryOptimizationCache: {}", out.trim()));
            }
            return o;
        }
        _ => {}
    }

    // Revérifie juste avant de supprimer : l'appli a peut-être été rouverte.
    let running = Running::snapshot();
    if running.any(t.processes).is_some() {
        o.skipped = s.files.len() as u64;
        tick(s.files.len() as u64);
        return o;
    }
    let cutoff = SystemTime::now() - Duration::from_secs(t.min_age_days * 86_400);

    for (path, size) in &s.files {
        tick(1);
        let Ok(md) = fs::symlink_metadata(path) else {
            continue;
        };
        if safety::is_reparse(&md) || !md.is_file() || !file_is_old(&md, cutoff) || guard.check(path).is_err() {
            o.skipped += 1;
            continue;
        }
        let mut perms = md.permissions();
        if perms.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
        match fs::remove_file(path) {
            Ok(()) => {
                o.freed += size;
                o.deleted += 1;
            }
            Err(_) => o.skipped += 1, // verrouillé / en cours d'utilisation
        }
    }
    // remove_dir n'efface QUE des dossiers vides : impossible de perdre un contenu ici.
    for d in &s.dirs {
        if let Ok(md) = fs::symlink_metadata(d) {
            if !safety::is_reparse(&md) && guard.check(d).is_ok() {
                let _ = fs::remove_dir(d);
            }
        }
    }
    logx::log(
        "NETTOYAGE",
        &format!("{} : {} fichiers, {} libérés, {} ignorés", t.name, o.deleted, ui::fmt_bytes(o.freed), o.skipped),
    );
    o
}

// ───────────────────────────── API (fenêtre + CLI) ─────────────────────────────

/// Résultat d'une analyse complète : une entrée `scans[i]` par `targets[i]`.
pub struct ScanSet {
    pub targets: Vec<Target>,
    pub scans: Vec<Scan>,
}

impl ScanSet {
    /// Éléments nettoyables (taille > 0, non bloqués).
    pub fn selectable(&self) -> Vec<usize> {
        (0..self.targets.len())
            .filter(|&i| self.scans[i].bytes > 0 && self.scans[i].blocked.is_none())
            .collect()
    }
    /// Éléments ignorés pour la sécurité (appli ouverte, droits admin…).
    pub fn blocked(&self) -> Vec<usize> {
        (0..self.targets.len())
            .filter(|&i| self.scans[i].bytes > 0 && self.scans[i].blocked.is_some())
            .collect()
    }
}

/// Analyse toutes les cibles en parallèle (lecture seule).
pub fn scan_all() -> ScanSet {
    let guard = Guard::new();
    let running = Running::snapshot();
    let targets = catalog();
    let scans: Vec<Scan> = std::thread::scope(|sc| {
        let handles: Vec<_> = targets
            .iter()
            .map(|t| sc.spawn(|| scan_target(t, &running, &guard)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    ScanSet { targets, scans }
}

/// Supprime les éléments choisis. `progress(fait, total, élément en cours)`.
pub fn clean_items(set: &ScanSet, chosen: &[usize], progress: &mut dyn FnMut(u64, u64, &str)) -> Outcome {
    let guard = Guard::new();
    let total: u64 = chosen.iter().map(|&i| (set.scans[i].files.len() as u64).max(1)).sum();
    let mut done = 0u64;
    let mut sum = Outcome::default();
    for &i in chosen {
        let t = &set.targets[i];
        progress(done, total, &t.name);
        let mut n = 0u64;
        let o = {
            let mut tick = |k: u64| {
                n += k;
                if n.is_multiple_of(200) || k > 1 {
                    progress(done + n, total, &t.name);
                }
            };
            delete_scan(t, &set.scans[i], &guard, &mut tick)
        };
        done += (set.scans[i].files.len() as u64).max(1);
        progress(done, total, &t.name);
        sum.freed += o.freed;
        sum.deleted += o.deleted;
        sum.skipped += o.skipped;
    }
    if sum.freed > 0 && !chosen.is_empty() {
        crate::autocare::record(sum.freed, false);
    }
    sum
}

// ───────────────────────────── Commande ─────────────────────────────

pub struct CleanReport {
    pub freed: u64,
}

pub fn run(opts: &Opts, include_all: bool) -> CleanReport {
    ui::header(trc("Nettoyage des fichiers inutiles", "Cleaning junk files"));
    if !sys::is_admin() {
        ui::require_admin_note();
    }

    let sp = ui::spinner(trc("Analyse des caches et fichiers temporaires…", "Scanning caches and temporary files…"));
    let set = scan_all();
    let (targets, scans) = (&set.targets, &set.scans);
    sp.finish_and_clear();

    // Liste des éléments sélectionnables et bloqués.
    let mut selectable: Vec<usize> = Vec::new();
    let mut blocked: Vec<usize> = Vec::new();
    for (i, s) in scans.iter().enumerate() {
        if s.bytes == 0 {
            continue;
        }
        if s.blocked.is_some() {
            blocked.push(i);
        } else {
            selectable.push(i);
        }
    }

    if selectable.is_empty() && blocked.is_empty() {
        ui::ok(trc("Rien à nettoyer : votre système est déjà propre.", "Nothing to clean: your system is already tidy."));
        return CleanReport { freed: 0 };
    }

    if !blocked.is_empty() {
        ui::sub(trc("Ignorés pour votre sécurité", "Skipped for your safety"));
        for &i in &blocked {
            ui::warn(&format!(
                "{} — {} ({})",
                targets[i].name,
                ui::fmt_bytes(scans[i].bytes),
                scans[i].blocked.as_deref().unwrap_or("")
            ));
        }
        println!();
    }

    if selectable.is_empty() {
        ui::info(trc("Fermez les applications indiquées puis relancez le nettoyage.", "Close the apps listed above, then run the cleanup again."));
        return CleanReport { freed: 0 };
    }

    let items: Vec<String> = selectable
        .iter()
        .map(|&i| {
            let t = &targets[i];
            let mut s = format!(
                "{:<13} {:<50} {:>9}",
                t.category.label(),
                t.name,
                ui::fmt_bytes(scans[i].bytes)
            );
            if let Some(n) = t.note {
                s.push_str(&format!("  {}", style(format!("({n})")).dim()));
            }
            s
        })
        .collect();
    let defaults: Vec<bool> = selectable
        .iter()
        .map(|&i| include_all && targets[i].kind_is_safe_for_all() || targets[i].default_on)
        .collect();

    let chosen: Vec<usize> = if opts.yes {
        selectable.iter().zip(&defaults).filter(|(_, d)| **d).map(|(i, _)| *i).collect()
    } else {
        match ui::multi_select(trc("Que voulez-vous nettoyer ?", "What do you want to clean?"), &items, &defaults) {
            Some(sel) => sel.into_iter().map(|k| selectable[k]).collect(),
            None => {
                ui::info(trc("Nettoyage annulé.", "Cleanup cancelled."));
                return CleanReport { freed: 0 };
            }
        }
    };
    if chosen.is_empty() {
        ui::info(trc("Aucun élément sélectionné.", "Nothing selected."));
        return CleanReport { freed: 0 };
    }

    let total: u64 = chosen.iter().map(|&i| scans[i].bytes).sum();
    let nfiles: u64 = chosen.iter().map(|&i| scans[i].files.len() as u64).sum();

    if opts.dry_run {
        ui::sub(trc("Aperçu (aucun fichier supprimé)", "Preview (no file deleted)"));
        let list = logx::data_dir().join("apercu-nettoyage.txt");
        let mut txt = String::new();
        for &i in &chosen {
            ui::dry(&format!("{} — {}", targets[i].name, ui::fmt_bytes(scans[i].bytes)));
            txt.push_str(&format!("## {} ({})\r\n", targets[i].name, ui::fmt_bytes(scans[i].bytes)));
            for (p, sz) in &scans[i].files {
                txt.push_str(&format!("{}\t{}\r\n", p.display(), sz));
            }
        }
        let _ = fs::write(&list, txt);
        println!();
        ui::ok(&trcf("Espace récupérable : {0}", "Space you can get back: {0}", &[&style(ui::fmt_bytes(total)).green().bold()]));
        ui::dim(&trcf("Liste détaillée des fichiers : {0}", "Detailed file list: {0}", &[&list.display()]));
        return CleanReport { freed: 0 };
    }

    if !ui::confirm(
        &trcf("Supprimer {0} ({1} fichiers) ?", "Delete {0} ({1} files)?", &[&ui::fmt_bytes(total), &ui::fmt_count(nfiles)]),
        true,
        opts.yes,
    ) {
        ui::info(trc("Nettoyage annulé.", "Cleanup cancelled."));
        return CleanReport { freed: 0 };
    }

    let pb = ui::progress(nfiles.max(1), trc("Nettoyage", "Cleaning"));
    let sum = clean_items(&set, &chosen, &mut |done, total, _| {
        pb.set_length(total);
        pb.set_position(done);
    });
    pb.finish_and_clear();

    ui::ok(&trcf(
        "{0} libérés ({1} fichiers supprimés)",
        "{0} freed ({1} files deleted)",
        &[&style(ui::fmt_bytes(sum.freed)).green().bold(), &ui::fmt_count(sum.deleted as u64)],
    ));
    if sum.skipped > 0 {
        ui::dim(&trcf(
            "{0} fichiers en cours d'utilisation ont été laissés en place (normal).",
            "{0} files in use were left in place (normal).",
            &[&sum.skipped],
        ));
    }
    CleanReport { freed: sum.freed }
}

impl Target {
    /// Avec --all : on coche aussi les caches GPU et dev, mais JAMAIS la corbeille.
    fn kind_is_safe_for_all(&self) -> bool {
        !matches!(self.kind, Kind::RecycleBin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    fn tmpdir(name: &str) -> PathBuf {
        // Windows : chemin long (le garde-fou compare avec %TEMP% en version longue, pas RUNNER~1)
        #[cfg(windows)]
        let base = sys::env_path("TEMP").unwrap();
        #[cfg(target_os = "macos")]
        let base = sys::env_path("TMPDIR").unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("optimole-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// macOS : un lien symbolique vers un autre dossier n'est jamais suivi.
    #[cfg(target_os = "macos")]
    #[test]
    fn walk_never_follows_symlinks_and_keeps_docs() {
        let root = tmpdir("walk");
        let cache = root.join("cache");
        let outside = root.join("outside");
        fs::create_dir_all(cache.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(cache.join("a.tmp"), b"xx").unwrap();
        fs::write(cache.join("sub").join("b.bin"), b"yyy").unwrap();
        fs::write(cache.join("rapport.docx"), b"doc").unwrap();
        fs::write(outside.join("precieux.txt"), b"zzz").unwrap();
        std::os::unix::fs::symlink(&outside, cache.join("lien")).unwrap();
        std::os::unix::fs::symlink(outside.join("precieux.txt"), cache.join("lien-fichier.tmp")).unwrap();

        let guard = Guard::new();
        let cfg = WalkCfg { guard: &guard, cutoff: SystemTime::now() + Duration::from_secs(60), keep_docs: true, exts: None, prefix: None, recursive: true };
        let mut s = Scan::default();
        walk(&cache, &cfg, 0, &mut s);
        let names: Vec<String> = s.files.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into()).collect();
        assert!(names.contains(&"a.tmp".to_string()), "{names:?}");
        assert!(names.contains(&"b.bin".to_string()));
        assert!(!names.contains(&"rapport.docx".to_string()), "document protégé");
        assert!(!names.contains(&"precieux.txt".to_string()), "lien suivi !");
        assert!(!s.dirs.iter().any(|d| d.ends_with("lien")));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn walk_never_follows_junctions_and_keeps_docs() {
        let root = tmpdir("walk");
        let cache = root.join("cache");
        let outside = root.join("outside");
        fs::create_dir_all(cache.join("sub")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(cache.join("a.tmp"), b"xx").unwrap();
        fs::write(cache.join("sub").join("b.bin"), b"yyy").unwrap();
        fs::write(cache.join("rapport.docx"), b"doc").unwrap();
        fs::write(outside.join("precieux.txt"), b"zzz").unwrap();
        // Jonction cache\lien -> outside
        let st = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(cache.join("lien"))
            .arg(&outside)
            .creation_flags(0x0800_0000)
            .status()
            .unwrap();
        assert!(st.success());

        let guard = Guard::new();
        let cfg = WalkCfg {
            guard: &guard,
            cutoff: SystemTime::now() + Duration::from_secs(60),
            keep_docs: true,
            exts: None,
            prefix: None,
            recursive: true,
        };
        let mut s = Scan::default();
        walk(&cache, &cfg, 0, &mut s);
        let names: Vec<String> = s.files.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into()).collect();
        assert!(names.contains(&"a.tmp".to_string()));
        assert!(names.contains(&"b.bin".to_string()));
        assert!(!names.contains(&"rapport.docx".to_string()), "document protégé");
        assert!(!names.contains(&"precieux.txt".to_string()), "jonction suivie !");
        assert!(!s.dirs.iter().any(|d| d.ends_with("lien")));
        let _ = fs::remove_dir(cache.join("lien"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn young_files_are_kept() {
        let root = tmpdir("age");
        fs::write(root.join("neuf.tmp"), b"x").unwrap();
        let guard = Guard::new();
        let cfg = WalkCfg {
            guard: &guard,
            cutoff: SystemTime::now() - Duration::from_secs(2 * 86_400),
            keep_docs: true,
            exts: None,
            prefix: None,
            recursive: true,
        };
        let mut s = Scan::default();
        walk(&root, &cfg, 0, &mut s);
        assert!(s.files.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn catalog_never_targets_personal_folders() {
        let guard = Guard::new();
        for t in catalog() {
            if let Kind::Dirs(d) | Kind::Files { dirs: d, .. } = &t.kind {
                for dir in d {
                    for f in safety::user_folders() {
                        assert!(!safety::under(&safety::norm(dir), &safety::norm(&f)), "{} -> {:?}", t.name, dir);
                    }
                    assert!(guard.check(&dir.join("x")).is_ok() || !dir.exists(), "{} hors zone: {:?}", t.name, dir);
                }
            }
        }
    }
}
