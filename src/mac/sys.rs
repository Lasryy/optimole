//! Couche système macOS : mêmes fonctions que la version Windows (`src/sys.rs`), adaptées à macOS.
//!
//! Droits : une appli macOS ne se « relance » pas en administrateur. Les actions qui en ont besoin
//! passent une à une par la fenêtre de mot de passe du système (`run_admin`), et seulement si
//! l'utilisateur fait partie du groupe admin.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn init_console() {}

/// Dossier personnel (~).
pub fn home() -> PathBuf {
    env_path("HOME").unwrap_or_else(|| PathBuf::from("/Users/Shared"))
}

/// L'utilisateur peut-il autoriser une action d'administration (membre du groupe admin) ?
pub fn is_admin() -> bool {
    use std::sync::OnceLock;
    static ADMIN: OnceLock<bool> = OnceLock::new();
    *ADMIN.get_or_init(|| {
        if unsafe { libc::geteuid() } == 0 {
            return true;
        }
        let (ok, out) = run(Path::new("/usr/bin/id"), &["-Gn"]);
        ok && out.split_whitespace().any(|g| g == "admin")
    })
}

/// Sur macOS, pas de relance : chaque action d'administration demande le mot de passe.
pub fn relaunch_as_admin(_args: &str) -> bool {
    false
}

/// Exécute une commande shell avec les droits d'administrateur, via la fenêtre de mot de passe
/// de macOS. Renvoie la sortie, ou une erreur (annulation comprise).
pub fn run_admin(shell: &str) -> Result<String, String> {
    let escaped = shell.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("do shell script \"{escaped}\" with administrator privileges");
    let (ok, out) = run(Path::new("/usr/bin/osascript"), &["-e", &script]);
    if ok {
        Ok(out)
    } else if out.contains("-128") {
        Err(crate::i18n::tr("annulé", "cancelled").into())
    } else {
        Err(out.trim().to_string())
    }
}

/// « Réduire les animations » (Accessibilité) désactivé ?
pub fn animations_enabled() -> bool {
    let (ok, out) = run(Path::new("/usr/bin/defaults"), &["read", "com.apple.universalaccess", "reduceMotion"]);
    !(ok && out.trim() == "1")
}

pub fn open_url(url: &str) -> bool {
    Command::new("/usr/bin/open").arg(url).spawn().is_ok()
}

/// Montre un fichier dans le Finder (sélectionné) ou ouvre un dossier.
pub fn reveal(path: &Path, select: bool) {
    let mut c = Command::new("/usr/bin/open");
    if select {
        c.arg("-R");
    }
    let _ = c.arg(path).spawn();
}

/// La barre de titre suit déjà le thème du système sur macOS.
pub fn style_titlebar(_title: &str, _dark: bool, _caption: [u8; 3], _text: [u8; 3]) -> bool {
    true
}

/// Mica n'existe que sous Windows 11.
pub fn enable_mica(_title: &str, _dark: bool) -> Option<bool> {
    Some(false)
}

pub fn uptime_secs() -> u64 {
    sysinfo::System::uptime()
}

fn pmset_batt() -> String {
    run(Path::new("/usr/bin/pmset"), &["-g", "batt"]).1
}

/// true si le Mac a une batterie (portable).
pub fn has_battery() -> bool {
    pmset_batt().contains("InternalBattery")
}

/// Branché sur secteur (ou pas de batterie).
pub fn on_ac_power() -> bool {
    let s = pmset_batt();
    s.contains("AC Power") || !s.contains("InternalBattery")
}

/// Corbeille de l'utilisateur : (taille en octets, nombre d'éléments).
pub fn recycle_bin_info() -> Option<(u64, u64)> {
    let trash = home().join(".Trash");
    let rd = std::fs::read_dir(&trash).ok()?;
    let mut bytes = 0u64;
    let mut items = 0u64;
    for e in rd.flatten() {
        if e.file_name() == ".DS_Store" {
            continue;
        }
        items += 1;
        bytes += size_of(&e.path());
    }
    Some((bytes, items))
}

fn size_of(p: &Path) -> u64 {
    let Ok(md) = std::fs::symlink_metadata(p) else { return 0 };
    if md.is_dir() {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum()).unwrap_or(0)
    } else {
        md.len()
    }
}

/// Vide la corbeille par le Finder (comme le menu « Vider la corbeille »).
pub fn empty_recycle_bin() -> bool {
    run(Path::new("/usr/bin/osascript"), &["-e", "tell application \"Finder\" to empty trash"]).0
}

/// Libère la mémoire inactive (`purge`, demande le mot de passe administrateur).
pub fn purge_standby_list() -> Result<(), String> {
    run_admin("/usr/sbin/purge").map(|_| ())
}

/// Chemin réel : les liens du système (/var → /private/var, /tmp…) sont résolus une fois, ici,
/// pour que le garde-fou « jamais à travers un lien » puisse s'appliquer à tout le reste.
pub fn long_path(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(|v| long_path(Path::new(&v)))
}

/// Dossier du système (les processus qui en viennent ne sont jamais touchés).
pub fn windir() -> PathBuf {
    PathBuf::from("/System")
}

/// Volume de démarrage.
/// Volume à montrer à l'utilisateur : le disque de démarrage et les disques externes, pas les vues
/// internes d'APFS (/System/Volumes/Data, VM, Preboot…) qui partagent le même espace.
pub fn is_user_volume(mount: &Path) -> bool {
    let m = mount.to_string_lossy();
    m == "/" || (m.starts_with("/Volumes/") && !m.contains("com.apple"))
}

pub fn system_drive() -> PathBuf {
    PathBuf::from("/")
}

/// Exécute une commande et renvoie (succès, sortie texte).
pub fn run(exe: &Path, args: &[&str]) -> (bool, String) {
    match Command::new(exe).args(args).stdin(Stdio::null()).output() {
        Ok(o) => {
            let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
            let e = String::from_utf8_lossy(&o.stderr);
            if !e.trim().is_empty() {
                s.push('\n');
                s.push_str(&e);
            }
            (o.status.success(), s)
        }
        Err(e) => (false, e.to_string()),
    }
}

/// Exécute une commande en affichant sa sortie en direct.
pub fn run_live(exe: &Path, args: &[&str]) -> Option<i32> {
    Command::new(exe).args(args).stdin(Stdio::null()).status().ok().and_then(|s| s.code())
}

/// Exécute une commande en lisant sa sortie ligne par ligne.
pub fn run_streaming(exe: &Path, args: &[&str], on_line: &mut dyn FnMut(&str)) -> Option<i32> {
    use std::io::{BufRead, BufReader};
    let mut child = Command::new(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let out = child.stdout.take()?;
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        if !line.trim().is_empty() {
            on_line(&line);
        }
    }
    child.wait().ok()?.code()
}

/// Dernier pourcentage trouvé dans un texte.
pub fn parse_percent(s: &str) -> Option<f32> {
    let b = s.as_bytes();
    let mut best = None;
    for (i, &c) in b.iter().enumerate() {
        if c != b'%' {
            continue;
        }
        let mut j = i;
        while j > 0 && b[j - 1] == b' ' {
            j -= 1;
        }
        let end = j;
        while j > 0 && (b[j - 1].is_ascii_digit() || b[j - 1] == b'.' || b[j - 1] == b',') {
            j -= 1;
        }
        if j < end {
            if let Ok(v) = s[j..end].replace(',', ".").parse::<f32>() {
                if (0.0..=100.0).contains(&v) {
                    best = Some(v / 100.0);
                }
            }
        }
    }
    best
}

/// Valeur d'une préférence (`defaults read domaine clé`), None si absente.
pub fn defaults_read(domain: &str, key: &str) -> Option<String> {
    let (ok, out) = run(Path::new("/usr/bin/defaults"), &["read", domain, key]);
    ok.then(|| out.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_is_parsed() {
        assert_eq!(parse_percent("Progress 45.5 %"), Some(0.455));
        assert_eq!(parse_percent("no number"), None);
    }

    #[test]
    fn home_exists() {
        assert!(home().exists());
    }
}
