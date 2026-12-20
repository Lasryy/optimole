//! Langue de l'interface.
//!
//! Le français et l'anglais sont écrits directement dans le code : `tr("texte FR", "text EN")`.
//! Les autres langues sont des fichiers `locales/<code>.tsv` intégrés à l'exe, une ligne par
//! texte : `texte anglais<TAB>traduction`. Un texte absent retombe sur l'anglais.
//!
//! Par défaut : la langue de Windows. Le choix de l'utilisateur est mémorisé dans
//! %LOCALAPPDATA%\OptiMole\lang.txt.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Fr,
    En,
    Es,
    De,
    Pt,
    It,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::En, Lang::Fr, Lang::Es, Lang::De, Lang::Pt, Lang::It];

    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "fr",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::De => "de",
            Lang::Pt => "pt",
            Lang::It => "it",
        }
    }

    /// Nom de la langue dans cette langue.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Pt => "Português",
            Lang::It => "Italiano",
        }
    }

    fn from_code(s: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == s.trim())
    }

    fn id(self) -> u8 {
        self as u8 + 1
    }

    fn from_id(id: u8) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.id() == id)
    }
}

static LANG: AtomicU8 = AtomicU8::new(0); // 0 = pas encore déterminée

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetUserDefaultUILanguage() -> u16;
}

fn file() -> std::path::PathBuf {
    crate::logx::data_dir().join("lang.txt")
}

/// Langue préférée de macOS (première de « Langue et région »).
#[cfg(target_os = "macos")]
fn system_lang() -> Lang {
    let (_, out) = crate::sys::run(std::path::Path::new("/usr/bin/defaults"), &["read", "-g", "AppleLanguages"]);
    let first = out.split('"').nth(1).unwrap_or("en").to_lowercase();
    Lang::from_code(&first[..first.len().min(2)]).unwrap_or(Lang::En)
}

/// Langue principale de Windows (LANGID, 10 bits de poids faible).
#[cfg(windows)]
fn system_lang() -> Lang {
    match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
        0x0C => Lang::Fr,
        0x0A => Lang::Es,
        0x07 => Lang::De,
        0x16 => Lang::Pt,
        0x10 => Lang::It,
        _ => Lang::En,
    }
}

/// true si l'utilisateur a déjà choisi sa langue (sinon : premier lancement).
pub fn has_saved_choice() -> bool {
    std::fs::read_to_string(file()).ok().and_then(|s| Lang::from_code(&s)).is_some()
}

pub fn current() -> Lang {
    if let Some(l) = Lang::from_id(LANG.load(Ordering::Relaxed)) {
        return l;
    }
    let l = std::fs::read_to_string(file()).ok().and_then(|s| Lang::from_code(&s)).unwrap_or_else(system_lang);
    LANG.store(l.id(), Ordering::Relaxed);
    l
}

pub fn set(l: Lang) {
    LANG.store(l.id(), Ordering::Relaxed);
    let _ = std::fs::write(file(), l.code());
}

/// Verrou des tests qui changent la langue (la langue est globale, les tests tournent en parallèle).
#[cfg(test)]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Fixe la langue sans l'enregistrer (tests).
pub fn set_for_tests(l: Lang) {
    LANG.store(l.id(), Ordering::Relaxed);
}

pub fn is_fr() -> bool {
    current() == Lang::Fr
}

type Table = HashMap<&'static str, &'static str>;

fn parse(src: &'static str) -> Table {
    src.lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .collect()
}

fn table(l: Lang) -> Option<&'static Table> {
    static ES: OnceLock<Table> = OnceLock::new();
    static DE: OnceLock<Table> = OnceLock::new();
    static PT: OnceLock<Table> = OnceLock::new();
    static IT: OnceLock<Table> = OnceLock::new();
    match l {
        Lang::Es => Some(ES.get_or_init(|| parse(include_str!("../locales/es.tsv")))),
        Lang::De => Some(DE.get_or_init(|| parse(include_str!("../locales/de.tsv")))),
        Lang::Pt => Some(PT.get_or_init(|| parse(include_str!("../locales/pt.tsv")))),
        Lang::It => Some(IT.get_or_init(|| parse(include_str!("../locales/it.tsv")))),
        _ => None,
    }
}

/// Texte dans la langue courante.
pub fn tr(fr: &'static str, en: &'static str) -> &'static str {
    let s = match current() {
        Lang::Fr => fr,
        Lang::En => en,
        l => table(l).and_then(|t| t.get(en).copied()).unwrap_or(en),
    };
    for_os(s)
}

/// Sur macOS, les textes communs parlent du Mac : « PC » → « Mac », « Windows » → « macOS »,
/// l'Explorateur → le Finder, dans toutes les langues. Résultat mis en cache (une fois par texte).
#[cfg(target_os = "macos")]
pub fn for_os(s: &'static str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    const PHRASES: &[(&str, &str)] = &[
        ("l'Explorateur de fichiers", "le Finder"),
        ("l'Explorateur", "le Finder"),
        ("File Explorer", "Finder"),
        ("Explorador de archivos", "Finder"),
        ("Explorador de Arquivos", "Finder"),
        ("Esplora file", "Finder"),
        ("Datei-Explorer", "Finder"),
        ("le Gestionnaire des tâches", "les Réglages Système"),
        ("Gestionnaire des tâches", "Réglages Système"),
        ("Task Manager", "System Settings"),
        ("Administrador de tareas", "Ajustes del Sistema"),
        ("Gerenciador de Tarefas", "Ajustes do Sistema"),
        ("Gestione attività", "Impostazioni di Sistema"),
        ("Task-Manager", "Systemeinstellungen"),
    ];
    if !(s.contains("PC") || s.contains("Windows") || s.contains("xplor") || s.contains("splora") || s.contains("ask") || s.contains("estion") || s.contains("dministrador") || s.contains("erenciador")) {
        return s;
    }
    static CACHE: OnceLock<Mutex<HashMap<usize, &'static str>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = s.as_ptr() as usize ^ (s.len() << 48);
    if let Some(v) = cache.lock().ok().and_then(|c| c.get(&key).copied()) {
        return v;
    }
    let mut out = s.to_string();
    for (a, b) in PHRASES {
        out = out.replace(a, b);
    }
    out = replace_word(&out, "Windows", "macOS");
    out = replace_word(&out, "PC", "Mac");
    let leaked: &'static str = Box::leak(out.into_boxed_str());
    if let Ok(mut c) = cache.lock() {
        c.insert(key, leaked);
    }
    leaked
}

#[cfg(windows)]
#[inline]
pub fn for_os(s: &'static str) -> &'static str {
    s
}

/// Remplace un mot entier (pas à l'intérieur d'un autre mot).
#[cfg_attr(windows, allow(dead_code))]
fn replace_word(s: &str, word: &str, by: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find(word) {
        let before = rest[..i].chars().next_back();
        let after = rest[i + word.len()..].chars().next();
        let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        out.push_str(&rest[..i]);
        out.push_str(if boundary(before) && boundary(after) { by } else { word });
        rest = &rest[i + word.len()..];
    }
    out.push_str(rest);
    out
}

/// Texte avec paramètres `{0}`, `{1}`… : `trf("{0} libérés", "{0} freed", &[&taille])`.
pub fn trf(fr: &'static str, en: &'static str, args: &[&dyn Display]) -> String {
    let mut s = tr(fr, en).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

/// Ligne de commande : français ou anglais seulement (la console n'est pas traduite ailleurs).
pub fn trc(fr: &'static str, en: &'static str) -> &'static str {
    for_os(if is_fr() { fr } else { en })
}

/// `trc` avec paramètres `{0}`, `{1}`…
pub fn trcf(fr: &'static str, en: &'static str, args: &[&dyn Display]) -> String {
    let mut s = trc(fr, en).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), &a.to_string());
    }
    s
}

/// Liste de tous les textes anglais d'une langue absents de son fichier (pour les traducteurs).
pub fn missing(l: Lang, english: &[&str]) -> Vec<String> {
    let t = table(l);
    english.iter().filter(|e| t.map(|t| !t.contains_key(*e)).unwrap_or(false)).map(|e| e.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_and_fallbacks() {
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_for_tests(Lang::En);
        assert_eq!(tr("Bonjour", "Hello"), "Hello");
        assert_eq!(trf("{0} sur {1}", "{0} of {1}", &[&3, &7]), "3 of 7");
        set_for_tests(Lang::Fr);
        assert_eq!(trf("{0} sur {1}", "{0} of {1}", &[&3, &7]), "3 sur 7");
        // texte inconnu d'un fichier de langue : retombe sur l'anglais
        set_for_tests(Lang::De);
        assert_eq!(tr("x", "Unknown text for tests"), "Unknown text for tests");
        assert_eq!(tr("Nettoyage", "Cleaning"), "Bereinigung");
        for l in Lang::ALL {
            assert_eq!(Lang::from_code(l.code()), Some(l));
            assert!(!l.native_name().is_empty());
        }
    }

    #[test]
    fn every_locale_file_parses() {
        for l in [Lang::Es, Lang::De, Lang::Pt, Lang::It] {
            assert!(table(l).unwrap().len() > 300, "{:?}", l);
        }
    }
}
