//! Sauvegarde des réglages d'origine AVANT toute modification (macOS), pour pouvoir tout annuler :
//! ~/Library/Application Support/OptiMole/sauvegarde.json
//!
//! Même principe que sous Windows : seule la valeur d'ORIGINE est conservée ; réappliquer un réglage
//! n'écrase jamais la sauvegarde initiale.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{logx, sys};

/// Portée d'un élément : l'utilisateur, ou tous les utilisateurs (droits d'administration).
/// Les noms reprennent ceux du registre de Windows pour garder la même interface.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    Hkcu,
    Hklm,
}

impl Hive {
    pub fn label(&self) -> &'static str {
        match self {
            Hive::Hkcu => crate::i18n::tr("cet utilisateur", "this user"),
            Hive::Hklm => crate::i18n::tr("tous les utilisateurs", "all users"),
        }
    }
}

/// Valeur d'une préférence `defaults` (type + texte).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DefaultsValue {
    /// "bool", "int", "float" ou "string"
    pub kind: String,
    pub value: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Item {
    /// Préférence d'origine (None = elle n'existait pas).
    Defaults { domain: String, key: String, old: Option<DefaultsValue> },
    /// Agent de démarrage : était-il déjà désactivé ?
    LaunchAgent { label: String, was_disabled: bool },
    /// Élément d'ouverture retiré (appli lancée à la connexion).
    LoginItem { name: String, path: String },
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub applied_at: String,
    pub items: Vec<Item>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Store {
    pub version: u32,
    pub entries: BTreeMap<String, Entry>,
}

pub fn path() -> PathBuf {
    logx::data_dir().join("sauvegarde.json")
}

impl Store {
    pub fn load() -> Self {
        fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Store { version: 1, entries: BTreeMap::new() })
    }

    pub fn save(&self) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path().with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path())
    }

    /// Enregistre les valeurs d'origine si ce n'est pas déjà fait.
    pub fn record(&mut self, id: &str, name: &str, items: Vec<Item>) -> std::io::Result<()> {
        if let Some(e) = self.entries.get_mut(id) {
            for it in items {
                if !e.items.iter().any(|x| same_target(x, &it)) {
                    e.items.push(it);
                }
            }
        } else {
            self.entries.insert(
                id.to_string(),
                Entry { name: name.to_string(), applied_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), items },
            );
        }
        self.save()
    }
}

fn same_target(a: &Item, b: &Item) -> bool {
    match (a, b) {
        (Item::Defaults { domain: d1, key: k1, .. }, Item::Defaults { domain: d2, key: k2, .. }) => d1 == d2 && k1 == k2,
        (Item::LaunchAgent { label: l1, .. }, Item::LaunchAgent { label: l2, .. }) => l1 == l2,
        (Item::LoginItem { name: n1, .. }, Item::LoginItem { name: n2, .. }) => n1 == n2,
        _ => false,
    }
}

// ───────────────────────── Préférences (defaults) ─────────────────────────

const DEFAULTS: &str = "/usr/bin/defaults";

/// Lit une préférence avec son type (None si elle n'existe pas).
pub fn read_default(domain: &str, key: &str) -> Option<DefaultsValue> {
    let (ok, value) = sys::run(Path::new(DEFAULTS), &["read", domain, key]);
    if !ok {
        return None;
    }
    let (_, ty) = sys::run(Path::new(DEFAULTS), &["read-type", domain, key]);
    let kind = if ty.contains("boolean") {
        "bool"
    } else if ty.contains("integer") {
        "int"
    } else if ty.contains("float") {
        "float"
    } else {
        "string"
    };
    Some(DefaultsValue { kind: kind.into(), value: value.trim().to_string() })
}

/// Écrit une préférence typée.
pub fn write_default(domain: &str, key: &str, v: &DefaultsValue) -> Result<(), String> {
    let flag = format!("-{}", v.kind);
    let value = if v.kind == "bool" { if v.value == "1" || v.value == "true" { "true" } else { "false" } } else { v.value.as_str() };
    let (ok, out) = sys::run(Path::new(DEFAULTS), &["write", domain, key, &flag, value]);
    if ok {
        Ok(())
    } else {
        Err(format!("defaults {domain} {key} : {}", out.trim()))
    }
}

pub fn delete_default(domain: &str, key: &str) -> Result<(), String> {
    let (ok, out) = sys::run(Path::new(DEFAULTS), &["delete", domain, key]);
    // une clé déjà absente n'est pas une erreur
    if ok || out.contains("does not exist") {
        Ok(())
    } else {
        Err(format!("defaults delete {domain} {key} : {}", out.trim()))
    }
}

/// Après une modification, l'appli concernée relit ses préférences (Dock, Finder, SystemUIServer).
pub fn refresh_for(domain: &str) {
    let app = match domain {
        "com.apple.dock" => "Dock",
        "com.apple.finder" => "Finder",
        "com.apple.screencapture" | "com.apple.systemuiserver" => "SystemUIServer",
        _ => return,
    };
    let _ = sys::run(Path::new("/usr/bin/killall"), &[app]);
}

// ───────────────────────── Démarrage ─────────────────────────

/// Domaine launchd de la session de l'utilisateur (gui/501).
pub fn gui_domain() -> String {
    format!("gui/{}", unsafe { libc::getuid() })
}

pub fn launch_agent_enable(label: &str, enable: bool) -> Result<(), String> {
    let target = format!("{}/{label}", gui_domain());
    let (ok, out) = sys::run(Path::new("/bin/launchctl"), &[if enable { "enable" } else { "disable" }, &target]);
    if !ok {
        return Err(format!("launchctl : {}", out.trim()));
    }
    if !enable {
        // arrête aussi l'agent en cours (s'il ne tourne pas, ce n'est pas une erreur)
        let _ = sys::run(Path::new("/bin/launchctl"), &["bootout", &target]);
    }
    Ok(())
}

/// Ajoute une appli aux éléments d'ouverture (via System Events).
pub fn login_item_add(path: &str) -> Result<(), String> {
    let script = format!("tell application \"System Events\" to make login item at end with properties {{path:\"{}\", hidden:false}}", path.replace('"', "\\\""));
    let (ok, out) = sys::run(Path::new("/usr/bin/osascript"), &["-e", &script]);
    if ok {
        Ok(())
    } else {
        Err(out.trim().to_string())
    }
}

pub fn login_item_remove(name: &str) -> Result<(), String> {
    let script = format!("tell application \"System Events\" to delete login item \"{}\"", name.replace('"', "\\\""));
    let (ok, out) = sys::run(Path::new("/usr/bin/osascript"), &["-e", &script]);
    if ok {
        Ok(())
    } else {
        Err(out.trim().to_string())
    }
}

// ───────────────────────── Restauration ─────────────────────────

pub fn restore_item(it: &Item) -> Result<(), String> {
    match it {
        Item::Defaults { domain, key, old } => {
            let r = match old {
                Some(v) => write_default(domain, key, v),
                None => delete_default(domain, key),
            };
            refresh_for(domain);
            r
        }
        Item::LaunchAgent { label, was_disabled } => launch_agent_enable(label, !was_disabled),
        Item::LoginItem { path, .. } => login_item_add(path),
    }
}

/// Restaure une entrée (dans l'ordre inverse). Renvoie la liste des erreurs.
pub fn restore_entry(e: &Entry) -> Vec<String> {
    let mut errs = Vec::new();
    for it in e.items.iter().rev() {
        if let Err(msg) = restore_item(it) {
            errs.push(msg);
        }
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOMAIN: &str = "com.optimole.test";

    #[test]
    fn a_default_is_backed_up_and_restored() {
        let _ = delete_default(DOMAIN, "Delay");
        assert!(read_default(DOMAIN, "Delay").is_none());
        write_default(DOMAIN, "Delay", &DefaultsValue { kind: "float".into(), value: "0.5".into() }).unwrap();
        let v = read_default(DOMAIN, "Delay").unwrap();
        assert_eq!(v.kind, "float");
        restore_item(&Item::Defaults { domain: DOMAIN.into(), key: "Delay".into(), old: None }).unwrap();
        assert!(read_default(DOMAIN, "Delay").is_none());
    }
}
