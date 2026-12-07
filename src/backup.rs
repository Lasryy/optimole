//! Sauvegarde des réglages d'origine AVANT toute modification, pour pouvoir
//! tout annuler : %LOCALAPPDATA%\OptiMole\sauvegarde.json
//!
//! Seule la valeur d'ORIGINE est conservée : réappliquer une optimisation
//! n'écrase jamais la sauvegarde initiale.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use winreg::enums::*;
use winreg::{RegKey, RegValue};

use crate::{logx, sys};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    Hkcu,
    Hklm,
}

impl Hive {
    pub fn root(self) -> RegKey {
        match self {
            Hive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
            Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Hive::Hkcu => "HKCU",
            Hive::Hklm => "HKLM",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct RawValue {
    pub vtype: u32,
    pub bytes: Vec<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Item {
    /// Valeur de registre d'origine (None = elle n'existait pas).
    Reg { hive: Hive, path: String, name: String, old: Option<RawValue> },
    /// Mode d'alimentation actif d'origine.
    PowerScheme { guid: String },
    /// État d'origine de la mise en veille prolongée.
    Hibernate { was_enabled: bool },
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
            // Ajoute uniquement les éléments qui n'étaient pas encore sauvegardés.
            for it in items {
                if !e.items.iter().any(|x| same_target(x, &it)) {
                    e.items.push(it);
                }
            }
        } else {
            self.entries.insert(
                id.to_string(),
                Entry {
                    name: name.to_string(),
                    applied_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                    items,
                },
            );
        }
        self.save()
    }
}

fn same_target(a: &Item, b: &Item) -> bool {
    match (a, b) {
        (Item::Reg { hive: h1, path: p1, name: n1, .. }, Item::Reg { hive: h2, path: p2, name: n2, .. }) => {
            h1 == h2 && p1.eq_ignore_ascii_case(p2) && n1.eq_ignore_ascii_case(n2)
        }
        (Item::PowerScheme { .. }, Item::PowerScheme { .. }) => true,
        (Item::Hibernate { .. }, Item::Hibernate { .. }) => true,
        _ => false,
    }
}

// ───────────────────────── Registre ─────────────────────────

fn vtype_to_u32(t: &RegType) -> u32 {
    t.clone() as u32
}

fn u32_to_vtype(v: u32) -> RegType {
    match v {
        1 => REG_SZ,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        7 => REG_MULTI_SZ,
        11 => REG_QWORD,
        _ => REG_NONE,
    }
}

pub fn read_raw(hive: Hive, path: &str, name: &str) -> Option<RawValue> {
    let key = hive.root().open_subkey_with_flags(path, KEY_READ).ok()?;
    let v = key.get_raw_value(name).ok()?;
    Some(RawValue { vtype: vtype_to_u32(&v.vtype), bytes: v.bytes })
}

pub fn read_dword(hive: Hive, path: &str, name: &str) -> Option<u32> {
    let key = hive.root().open_subkey_with_flags(path, KEY_READ).ok()?;
    key.get_value::<u32, _>(name).ok()
}

pub fn read_string(hive: Hive, path: &str, name: &str) -> Option<String> {
    let key = hive.root().open_subkey_with_flags(path, KEY_READ).ok()?;
    key.get_value::<String, _>(name).ok()
}

pub fn write_raw(hive: Hive, path: &str, name: &str, val: &RawValue) -> std::io::Result<()> {
    let (key, _) = hive.root().create_subkey_with_flags(path, KEY_READ | KEY_WRITE)?;
    key.set_raw_value(name, &RegValue { bytes: val.bytes.clone(), vtype: u32_to_vtype(val.vtype) })
}

pub fn write_dword(hive: Hive, path: &str, name: &str, v: u32) -> std::io::Result<()> {
    let (key, _) = hive.root().create_subkey_with_flags(path, KEY_READ | KEY_WRITE)?;
    key.set_value(name, &v)
}

pub fn write_string(hive: Hive, path: &str, name: &str, v: &str) -> std::io::Result<()> {
    let (key, _) = hive.root().create_subkey_with_flags(path, KEY_READ | KEY_WRITE)?;
    key.set_value(name, &v.to_string())
}

pub fn delete_value(hive: Hive, path: &str, name: &str) -> std::io::Result<()> {
    match hive.root().open_subkey_with_flags(path, KEY_READ | KEY_WRITE) {
        Ok(key) => match key.delete_value(name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

// ───────────────────────── Restauration ─────────────────────────

pub fn restore_item(it: &Item) -> Result<(), String> {
    match it {
        Item::Reg { hive, path, name, old } => {
            if *hive == Hive::Hklm && !sys::is_admin() {
                return Err(crate::i18n::tr("droits administrateur requis", "administrator rights required").into());
            }
            let r = match old {
                Some(v) => write_raw(*hive, path, name, v),
                None => delete_value(*hive, path, name),
            };
            r.map_err(|e| format!("{}\\{}\\{} : {e}", hive.label(), path, name))
        }
        Item::PowerScheme { guid } => {
            let (ok, out) = sys::run(&sys::system32("powercfg.exe"), &["/setactive", guid]);
            if ok {
                Ok(())
            } else {
                Err(format!("powercfg : {}", out.trim()))
            }
        }
        Item::Hibernate { was_enabled } => {
            if !sys::is_admin() {
                return Err(crate::i18n::tr("droits administrateur requis", "administrator rights required").into());
            }
            let arg = if *was_enabled { "on" } else { "off" };
            let (ok, out) = sys::run(&sys::system32("powercfg.exe"), &["/hibernate", arg]);
            if ok {
                Ok(())
            } else {
                Err(format!("powercfg : {}", out.trim()))
            }
        }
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

    #[test]
    fn registry_roundtrip_in_hkcu_test_key() {
        let p = r"Software\OptiMole-Test";
        write_dword(Hive::Hkcu, p, "Val", 7).unwrap();
        let old = read_raw(Hive::Hkcu, p, "Val");
        write_dword(Hive::Hkcu, p, "Val", 9).unwrap();
        assert_eq!(read_dword(Hive::Hkcu, p, "Val"), Some(9));
        restore_item(&Item::Reg { hive: Hive::Hkcu, path: p.into(), name: "Val".into(), old }).unwrap();
        assert_eq!(read_dword(Hive::Hkcu, p, "Val"), Some(7));
        restore_item(&Item::Reg { hive: Hive::Hkcu, path: p.into(), name: "Val".into(), old: None }).unwrap();
        assert_eq!(read_dword(Hive::Hkcu, p, "Val"), None);
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(p);
    }
}
