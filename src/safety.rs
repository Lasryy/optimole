//! Garde-fous de suppression. Principe : TOUT est interdit par défaut.
//! Un fichier ne peut être supprimé que s'il :
//!   1. se trouve sous une base autorisée (caches/temp connus) ;
//!   2. n'est sous aucun dossier personnel (Documents, Bureau, Images,
//!      Téléchargements, OneDrive… y compris s'ils sont redirigés sur D:) ;
//!   3. ne traverse aucun segment sensible (identifiants, cookies, sessions,
//!      stockage des extensions, menu Démarrer, clés SSH…) ;
//!   4. n'est pas dans la liste blanche de l'utilisateur ;
//!   5. n'est pas un lien symbolique / une jonction (vérifié par le parcours).

use std::fs::{self, Metadata};
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::sys;

pub const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// Segments de chemin jamais touchés, où qu'ils apparaissent.
const PROTECTED_SEGMENTS: &[&str] = &[
    // Secrets Windows
    r"microsoft\credentials",
    r"microsoft\protect",
    r"microsoft\crypto",
    r"microsoft\vault",
    r"microsoft\systemcertificates",
    r"microsoft\windows\start menu",
    // Clés et jetons
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    // Profils de navigateurs / applis Electron : connexions, cookies, onglets
    "login data",
    "cookies",
    "network",
    "web data",
    "local storage",
    "session storage",
    "indexeddb",
    "sessions",
    "local extension settings",
    "sync extension settings",
    "managed extension settings",
    "extension state",
    "extension rules",
    "extension scripts",
    "service worker",
    "sync data",
    // Pièces jointes Outlook / documents Office ouverts depuis le web
    "content.outlook",
    "content.mso",
    // macOS : trousseaux, iCloud Drive, courrier, messages, Safari, comptes
    "keychains",
    "mobile documents",
    "mail",
    "messages",
    "safari",
    "accounts",
    "cloudstorage",
];

/// Extensions de documents personnels jamais supprimées dans les dossiers
/// temporaires (un document ouvert depuis un mail puis modifié peut y vivre).
const USER_DOC_EXTS: &[&str] = &[
    "doc", "docx", "docm", "dot", "dotx", "xls", "xlsx", "xlsm", "xlsb", "csv", "ppt", "pptx",
    "pptm", "odt", "ods", "odp", "rtf", "pdf", "txt", "md", "one", "pst", "ost", "eml", "msg",
    "psd", "ai", "indd", "kdbx", "kdb", "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff",
    "heic", "webp", "raw", "cr2", "nef", "arw", "dng", "mp4", "mov", "mkv", "avi", "wmv", "mp3",
    "wav", "flac", "m4a", "zip", "7z", "rar", "blend", "fbx", "sav", "dwg", "py", "rs", "js",
    "ts", "html", "json", "xml", "sql", "db", "sqlite",
];

/// Lien, jonction ou fichier cloud : jamais suivi ni supprimé à travers.
#[cfg(windows)]
pub fn is_reparse(md: &Metadata) -> bool {
    md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// Lien symbolique : jamais suivi ni supprimé à travers.
#[cfg(target_os = "macos")]
pub fn is_reparse(md: &Metadata) -> bool {
    md.file_type().is_symlink()
}

pub fn is_user_doc(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| USER_DOC_EXTS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Chemin normalisé pour comparaison : minuscules, '\', sans '\' final.
pub fn norm(p: &Path) -> String {
    let mut s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        s = stripped.to_string();
    }
    while s.ends_with('\\') && s.len() > 3 {
        s.pop();
    }
    s
}

/// `p` est-il égal à `base` ou situé dessous ?
pub fn under(p: &str, base: &str) -> bool {
    if base.is_empty() {
        return false;
    }
    p == base || (p.len() > base.len() && p.starts_with(base) && p.as_bytes()[base.len()] == b'\\')
}

/// Fichiers de profil de navigateur jamais supprimés, quel que soit le dossier
/// (comparaison sur le DÉBUT du nom : « Login Data For Account », « Cookies-journal »…).
const PROTECTED_FILE_PREFIXES: &[&str] = &[
    "login data", "cookies", "web data", "account web data", "history", "bookmarks", "favicons",
    "top sites", "shortcuts", "visited links", "preferences", "secure preferences", "local state",
    "network persistent state", "transportsecurity", "trust tokens", "sharedstorage",
    "first party sets", "extension cookies", "safe browsing cookies", "key4.db", "logins.json",
    "cert9.db", "places.sqlite", "cookies.sqlite", "formhistory.sqlite",
];

fn has_protected_segment(p: &str) -> bool {
    let comps: Vec<&str> = p.split('\\').collect();
    if let Some(name) = comps.last() {
        if PROTECTED_FILE_PREFIXES.iter().any(|pre| name.starts_with(pre)) || name.contains("cookies") {
            return true;
        }
    }
    PROTECTED_SEGMENTS.iter().any(|seg| {
        let parts: Vec<&str> = seg.split('\\').collect();
        comps.windows(parts.len()).any(|w| w == parts.as_slice())
    })
}

/// Vérifie qu'aucun dossier parent (ni le chemin lui-même) n'est une jonction
/// ou un lien : sinon on pourrait atterrir ailleurs que prévu.
pub fn no_reparse_in_chain(p: &Path) -> bool {
    match fs::symlink_metadata(p) {
        Ok(md) if !is_reparse(&md) => {}
        _ => return false,
    }
    let mut cur = p.parent();
    while let Some(a) = cur {
        if a.parent().is_none() {
            break; // racine du lecteur
        }
        match fs::symlink_metadata(a) {
            Ok(md) if !is_reparse(&md) => {}
            _ => return false,
        }
        cur = a.parent();
    }
    true
}

fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let var = &after[..end];
            match std::env::var(var) {
                Ok(v) => out.push_str(&v),
                Err(_) => {
                    out.push('%');
                    out.push_str(var);
                    out.push('%');
                }
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Dossiers personnels du Mac, et données qu'on ne touche jamais (iCloud, courrier, photos…).
#[cfg(target_os = "macos")]
pub fn user_folders() -> Vec<PathBuf> {
    let home = sys::home();
    [
        "Documents", "Desktop", "Pictures", "Movies", "Music", "Downloads", "Public", "Applications",
        "Library/Mobile Documents", "Library/CloudStorage", "Library/Mail", "Library/Messages", "Library/Keychains",
        "Library/Safari", "Library/Photos", "Library/Containers", "Library/Group Containers", "Library/Calendars",
        "Library/Application Support/AddressBook", "Library/Application Support/MobileSync",
    ]
    .iter()
    .map(|d| home.join(d))
    .collect()
}

/// Dossiers personnels réels, lus dans le registre (gère la redirection vers D:).
#[cfg(windows)]
pub fn user_folders() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(home) = sys::env_path("USERPROFILE") {
        for d in [
            "Documents", "Desktop", "Pictures", "Music", "Videos", "Downloads", "OneDrive",
            "Saved Games", "Favorites", "Contacts", "Links", "Searches", "3D Objects", "source",
        ] {
            v.push(home.join(d));
        }
    }
    for var in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Some(p) = sys::env_path(var) {
            v.push(p);
        }
    }
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = winreg::RegKey::predef(HKEY_CURRENT_USER);
    for key in [
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders",
    ] {
        if let Ok(k) = hkcu.open_subkey(key) {
            for name in [
                "Personal",
                "Desktop",
                "My Pictures",
                "My Music",
                "My Video",
                "Favorites",
                "{374DE290-123F-4565-9164-39C4925E467B}", // Téléchargements
                "{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}", // Parties enregistrées
                "{56784854-C6CB-462B-8169-88E350ACB882}", // Contacts
            ] {
                if let Ok(val) = k.get_value::<String, _>(name) {
                    let e = expand_env(&val);
                    if !e.trim().is_empty() {
                        v.push(PathBuf::from(e));
                    }
                }
            }
        }
    }
    v
}

pub struct Guard {
    allowed: Vec<String>,
    forbidden: Vec<String>,
    exact_forbidden: Vec<String>,
    whitelist: Vec<String>,
}

impl Default for Guard {
    fn default() -> Self {
        Self::new()
    }
}

impl Guard {
    /// macOS : seuls les caches, journaux et dossiers temporaires de l'utilisateur sont autorisés.
    #[cfg(target_os = "macos")]
    pub fn new() -> Self {
        let home = sys::home();
        let lib = home.join("Library");
        let mut allowed = vec![
            norm(&lib.join("Caches")),
            norm(&lib.join("Logs")),
            norm(&lib.join("Application Support")),
            norm(&lib.join("Developer/Xcode/DerivedData")),
            norm(&lib.join("Developer/Xcode/iOS DeviceSupport")),
            norm(&lib.join("Developer/CoreSimulator/Caches")),
            norm(&home.join(".npm/_cacache")),
            norm(&home.join(".cache")),
            norm(&home.join(".cargo/registry/cache")),
        ];
        let mut exact = vec![norm(&home), norm(&lib), norm(&lib.join("Caches")), norm(&lib.join("Application Support")), norm(Path::new("/"))];
        if let Some(t) = sys::env_path("TMPDIR") {
            allowed.push(norm(&t));
            exact.push(norm(&t));
        }
        let mut forbidden: Vec<String> = user_folders().iter().map(|p| norm(p)).collect();
        for p in ["/System", "/Applications", "/Library", "/usr", "/bin", "/sbin", "/private/var/db", "/Volumes"] {
            forbidden.push(norm(Path::new(p)));
        }
        Guard { allowed, forbidden, exact_forbidden: exact, whitelist: load_whitelist() }
    }

    #[cfg(windows)]
    pub fn new() -> Self {
        let mut allowed = Vec::new();
        let mut forbidden = Vec::new();
        let mut exact = Vec::new();
        let win = sys::windir();
        let pdata = sys::env_path("ProgramData").unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        let sysdrive = sys::system_drive();

        for var in ["LOCALAPPDATA", "APPDATA", "TEMP", "TMP"] {
            if let Some(p) = sys::env_path(var) {
                exact.push(norm(&p));
                allowed.push(norm(&p));
            }
        }
        if let Some(home) = sys::env_path("USERPROFILE") {
            exact.push(norm(&home));
            allowed.push(norm(&home.join(r".cargo\registry\cache")));
        }
        for p in [
            win.join("Temp"),
            win.join("Minidump"),
            win.join("LiveKernelReports"),
            win.join(r"Logs\CBS"),
            pdata.join(r"Microsoft\Windows\WER"),
            sysdrive.join(r"NVIDIA\DisplayDriver"),
        ] {
            allowed.push(norm(&p));
        }

        for p in user_folders() {
            forbidden.push(norm(&p));
        }
        for p in [
            win.join("System32"),
            win.join("SysWOW64"),
            win.join("WinSxS"),
            pdata.join(r"Microsoft\Windows Defender"),
        ] {
            forbidden.push(norm(&p));
        }
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(p) = sys::env_path(var) {
                forbidden.push(norm(&p));
            }
        }
        exact.push(norm(&win));
        exact.push(norm(&sysdrive));

        Guard { allowed, forbidden, exact_forbidden: exact, whitelist: load_whitelist() }
    }

    /// Ok(()) si le chemin peut être supprimé, sinon la raison du refus.
    pub fn check(&self, p: &Path) -> Result<(), &'static str> {
        if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
            return Err("chemin non absolu");
        }
        let n = norm(p);
        if self.exact_forbidden.contains(&n) {
            return Err("dossier racine protégé");
        }
        if !self.allowed.iter().any(|b| under(&n, b) && n != *b) {
            return Err("hors des zones de nettoyage autorisées");
        }
        if self.forbidden.iter().any(|f| under(&n, f)) {
            return Err("dossier personnel ou système protégé");
        }
        if has_protected_segment(&n) {
            return Err("données sensibles (identifiants, cookies, sessions…)");
        }
        if self.whitelist.iter().any(|w| under(&n, w)) {
            return Err("dans votre liste blanche");
        }
        Ok(())
    }

    pub fn is_whitelisted(&self, p: &Path) -> bool {
        let n = norm(p);
        self.whitelist.iter().any(|w| under(&n, w) || under(w, &n))
    }
}

pub fn whitelist_path() -> PathBuf {
    crate::logx::data_dir().join("whitelist.txt")
}

fn load_whitelist() -> Vec<String> {
    let path = whitelist_path();
    if !path.exists() {
        let _ = fs::write(
            &path,
            "# OptiMole - liste blanche\r\n\
             # Un chemin par ligne. Rien sous ces dossiers ne sera jamais supprimé.\r\n\
             # Les variables d'environnement sont acceptées. Exemples :\r\n\
             # %LOCALAPPDATA%\\NVIDIA\\DXCache\r\n\
             # %APPDATA%\\discord\\Cache\r\n",
        );
        return Vec::new();
    }
    fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| norm(Path::new(&expand_env(l))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_matches_whole_segments_only() {
        assert!(under(r"c:\a\b", r"c:\a"));
        assert!(under(r"c:\a", r"c:\a"));
        assert!(!under(r"c:\ab", r"c:\a"));
    }

    #[test]
    fn protected_segments_detected() {
        assert!(has_protected_segment(r"c:\users\x\appdata\local\google\chrome\user data\default\cookies"));
        assert!(has_protected_segment(r"c:\users\x\appdata\roaming\microsoft\protect\s-1-5\key"));
        assert!(!has_protected_segment(r"c:\users\x\appdata\local\google\chrome\user data\default\cache\f_0001"));
        assert!(!has_protected_segment(r"c:\users\x\appdata\local\cryptography\x"));
        // Noms de fichiers sensibles, même hors segment exact (cas réel : Steam htmlcache).
        assert!(has_protected_segment(r"c:\u\appdata\local\steam\htmlcache\default\login data for account"));
        assert!(has_protected_segment(r"c:\u\appdata\local\epicgameslauncher\saved\webcache_4430\cookies-journal"));
        assert!(has_protected_segment(r"c:\u\appdata\local\steam\htmlcache\default\safe browsing network\safe browsing cookies"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn guard_refuses_personal_and_system_paths() {
        let g = Guard::new();
        let home = sys::home();
        for f in user_folders() {
            assert!(g.check(&f.join("photo.jpg")).is_err(), "{f:?}");
        }
        assert!(g.check(&home.join("fichier.txt")).is_err());
        assert!(g.check(&home.join("Library/Caches")).is_err(), "la racine des caches elle-même est protégée");
        assert!(g.check(&home.join("Library/Mobile Documents/com~apple~CloudDocs/a.pages")).is_err(), "iCloud Drive");
        assert!(g.check(&home.join("Library/Keychains/login.keychain-db")).is_err());
        assert!(g.check(&home.join("Library/Safari/History.db")).is_err());
        assert!(g.check(Path::new("/System/Library/CoreServices/Finder.app")).is_err());
        assert!(g.check(Path::new("/Applications/Safari.app")).is_err());
        assert!(g.check(&home.join("Library/Application Support/Google/Chrome/Default/Cookies")).is_err());
        assert!(g.check(&home.join("Library/Caches/com.spotify.client/Data/f_0001")).is_ok());
        assert!(g.check(&home.join("Library/Caches/../../Documents/x.docx")).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn guard_refuses_personal_and_system_paths() {
        let g = Guard::new();
        let home = sys::env_path("USERPROFILE").unwrap();
        let local = sys::env_path("LOCALAPPDATA").unwrap();
        for f in user_folders() {
            assert!(g.check(&f.join("photo.jpg")).is_err(), "{f:?}");
        }
        assert!(g.check(&home.join("fichier.txt")).is_err());
        assert!(g.check(&local).is_err(), "la racine LOCALAPPDATA elle-même est protégée");
        assert!(g.check(&sys::windir().join(r"System32\kernel32.dll")).is_err());
        assert!(g.check(Path::new(r"C:\Program Files\App\app.exe")).is_err());
        assert!(g.check(&local.join(r"Google\Chrome\User Data\Default\Login Data")).is_err());
        assert!(g.check(&local.join(r"Google\Chrome\User Data\Default\Cache\Cache_Data\f_000001")).is_ok());
        assert!(g.check(&local.join(r"..\..\Documents\x.docx")).is_err());
    }

    #[test]
    fn user_docs_detected() {
        assert!(is_user_doc(Path::new(r"C:\t\Rapport.DOCX")));
        assert!(!is_user_doc(Path::new(r"C:\t\chunk.tmp")));
    }
}
