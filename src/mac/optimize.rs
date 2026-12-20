//! Réglages macOS : préférences système (`defaults`) qui rendent le Mac plus vif, sauvegardées avant
//! chaque changement et annulables. Même interface que la version Windows (`src/optimize.rs`).

use console::style;

use crate::backup::{self, DefaultsValue, Item, Store};
use crate::i18n::{tr, trc, trcf};
use crate::{logx, ui, Opts};

/// Valeur visée.
#[derive(Clone, Copy, Debug)]
pub enum Val {
    Bool(bool),
    Float(f32),
    Int(i64),
    Str(&'static str),
}

impl Val {
    fn to_defaults(self) -> DefaultsValue {
        match self {
            Val::Bool(b) => DefaultsValue { kind: "bool".into(), value: if b { "1".into() } else { "0".into() } },
            Val::Float(f) => DefaultsValue { kind: "float".into(), value: format!("{f}") },
            Val::Int(i) => DefaultsValue { kind: "int".into(), value: i.to_string() },
            Val::Str(s) => DefaultsValue { kind: "string".into(), value: s.into() },
        }
    }

    /// La valeur lue correspond-elle déjà à la cible ?
    fn matches(self, v: &DefaultsValue) -> bool {
        match self {
            Val::Bool(b) => (v.value == "1" || v.value == "true") == b,
            Val::Float(f) => v.value.parse::<f32>().map(|x| (x - f).abs() < 1e-3).unwrap_or(false),
            Val::Int(i) => v.value.parse::<i64>().map(|x| x == i).unwrap_or(false),
            Val::Str(s) => v.value == s,
        }
    }
}

/// Une préférence à écrire.
#[derive(Clone, Debug)]
pub struct DefaultsSet {
    pub domain: &'static str,
    pub key: &'static str,
    pub val: Val,
}

impl DefaultsSet {
    pub fn satisfied(&self) -> bool {
        backup::read_default(self.domain, self.key).map(|v| self.val.matches(&v)).unwrap_or(false)
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Defaults(Vec<DefaultsSet>),
}

/// Ce qu'il faut faire pour que le réglage prenne effet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Now,
    Logoff,
    Reboot,
}

#[derive(Clone, Debug)]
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

fn d(domain: &'static str, key: &'static str, val: Val) -> DefaultsSet {
    DefaultsSet { domain, key, val }
}

#[allow(clippy::too_many_arguments)]
fn tweak(id: &'static str, name: &'static str, desc: &'static str, after: After, recommended: bool, gaming: bool, warning: Option<&'static str>, sets: Vec<DefaultsSet>) -> Tweak {
    Tweak { id, name, desc, admin: false, after, recommended, gaming, warning, action: Action::Defaults(sets) }
}

pub fn catalog() -> Vec<Tweak> {
    use Val::*;
    vec![
        tweak(
            "mission_control_fast",
            tr("Mission Control plus rapide", "Faster Mission Control"),
            tr("L'animation de Mission Control et des bureaux passe de 0,5 à 0,1 s.", "The Mission Control and Spaces animation goes from 0.5 to 0.1 s."),
            After::Now,
            true,
            true,
            None,
            vec![d("com.apple.dock", "expose-animation-duration", Float(0.1))],
        ),
        tweak(
            "dock_no_bounce",
            tr("Pas de rebond dans le Dock", "No bouncing in the Dock"),
            tr("Les applis s'ouvrent sans l'animation de rebond de leur icône.", "Apps open without their icon bouncing."),
            After::Now,
            true,
            true,
            None,
            vec![d("com.apple.dock", "launchanim", Bool(false))],
        ),
        tweak(
            "dock_instant",
            tr("Dock masqué qui apparaît tout de suite", "Hidden Dock appears instantly"),
            tr("Si le Dock se masque, il revient sans délai ni lenteur.", "If the Dock hides, it comes back with no delay."),
            After::Now,
            true,
            false,
            None,
            vec![d("com.apple.dock", "autohide-delay", Float(0.0)), d("com.apple.dock", "autohide-time-modifier", Float(0.25))],
        ),
        tweak(
            "minimize_scale",
            tr("Réduction des fenêtres en « Échelle »", "Minimise windows with “Scale”"),
            tr("Plus rapide et plus léger que l'effet Génie.", "Faster and lighter than the Genie effect."),
            After::Now,
            true,
            true,
            None,
            vec![d("com.apple.dock", "mineffect", Str("scale"))],
        ),
        tweak(
            "window_resize_fast",
            tr("Fenêtres et feuilles instantanées", "Instant windows and sheets"),
            tr("Les boîtes de dialogue et redimensionnements s'affichent sans animation.", "Dialogs and resizes appear without animation."),
            After::Logoff,
            true,
            true,
            None,
            vec![d("NSGlobalDomain", "NSWindowResizeTime", Float(0.001)), d("NSGlobalDomain", "NSAutomaticWindowAnimationsEnabled", Bool(false))],
        ),
        tweak(
            "finder_no_anim",
            tr("Finder sans animations", "Finder without animations"),
            tr("Fenêtres et fiches d'information du Finder s'ouvrent tout de suite.", "Finder windows and info panels open immediately."),
            After::Now,
            true,
            false,
            Some(tr("Le Finder redémarre : ses fenêtres se rouvrent seules.", "Finder restarts: its windows reopen by themselves.")),
            vec![d("com.apple.finder", "DisableAllAnimations", Bool(true))],
        ),
        tweak(
            "ds_store_network",
            tr("Pas de .DS_Store sur le réseau et les clés USB", "No .DS_Store on network drives and USB keys"),
            tr("Les dossiers partagés et les clés USB s'ouvrent plus vite, sans fichiers cachés laissés partout.", "Shared folders and USB keys open faster, with no hidden files left everywhere."),
            After::Logoff,
            true,
            false,
            None,
            vec![d("com.apple.desktopservices", "DSDontWriteNetworkStores", Bool(true)), d("com.apple.desktopservices", "DSDontWriteUSBStores", Bool(true))],
        ),
        tweak(
            "save_local",
            tr("Enregistrer sur le Mac par défaut", "Save to the Mac by default"),
            tr("Les nouveaux documents proposent le disque plutôt qu'iCloud : la fenêtre d'enregistrement s'ouvre plus vite.", "New documents default to the disk rather than iCloud: the save window opens faster."),
            After::Now,
            false,
            false,
            None,
            vec![d("NSGlobalDomain", "NSDocumentSaveNewDocumentsToCloud", Bool(false))],
        ),
        tweak(
            "key_repeat_fast",
            tr("Répétition des touches plus rapide", "Faster key repeat"),
            tr("Utile en jeu et pour corriger un texte : la touche maintenue se répète plus vite.", "Handy in games and when editing text: a held key repeats faster."),
            After::Logoff,
            false,
            true,
            None,
            vec![d("NSGlobalDomain", "KeyRepeat", Int(2)), d("NSGlobalDomain", "InitialKeyRepeat", Int(15))],
        ),
    ]
}

/// Groupes affichés dans la rubrique Optimisation.
pub fn groups() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        (tr("Jeux et fluidité", "Gaming and smoothness"), vec!["mission_control_fast", "dock_no_bounce", "minimize_scale", "window_resize_fast", "key_repeat_fast"]),
        (tr("Réactivité de macOS", "macOS responsiveness"), vec!["dock_instant", "finder_no_anim", "save_local"]),
        (tr("Fichiers et réseau", "Files and network"), vec!["ds_store_network"]),
    ]
}

/// Process Lasso n'existe que sous Windows.
pub fn process_lasso_running() -> bool {
    false
}

pub fn is_applied(t: &Tweak) -> Option<bool> {
    match &t.action {
        Action::Defaults(sets) => Some(sets.iter().all(|s| s.satisfied())),
    }
}

pub fn describe_changes(t: &Tweak) -> Vec<String> {
    match &t.action {
        Action::Defaults(sets) => sets
            .iter()
            .filter(|s| !s.satisfied())
            .map(|s| {
                let cur = backup::read_default(s.domain, s.key).map(|v| v.value).unwrap_or_else(|| trc("(absent)", "(missing)").into());
                format!("{} › {} : {} → {}", s.domain, s.key, cur, s.val.to_defaults().value)
            })
            .collect(),
    }
}

/// Applique un réglage ; un échec est noté dans le journal avec sa raison.
pub fn apply(t: &Tweak, store: &mut Store) -> Result<(), String> {
    let r = apply_inner(t, store);
    match &r {
        Ok(()) => logx::log("OPTIMISATION", t.name),
        Err(e) => logx::log("ECHEC", &format!("{} : {e}", t.name)),
    }
    r
}

fn apply_inner(t: &Tweak, store: &mut Store) -> Result<(), String> {
    let Action::Defaults(sets) = &t.action;
    let todo: Vec<&DefaultsSet> = sets.iter().filter(|s| !s.satisfied()).collect();
    // valeurs d'origine d'abord, puis écriture
    let items: Vec<Item> = todo.iter().map(|s| Item::Defaults { domain: s.domain.into(), key: s.key.into(), old: backup::read_default(s.domain, s.key) }).collect();
    store.record(t.id, t.name, items).map_err(|e| e.to_string())?;
    let mut domains: Vec<&str> = Vec::new();
    for s in todo {
        backup::write_default(s.domain, s.key, &s.val.to_defaults())?;
        if !domains.contains(&s.domain) {
            domains.push(s.domain);
        }
    }
    for dom in domains {
        backup::refresh_for(dom);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Recommended,
    Gaming,
    Custom,
}

pub fn choose_profile() -> Option<Profile> {
    let items = [
        trc("Recommandé — réglages sûrs pour tous les Mac", "Recommended — safe settings for any Mac"),
        trc("Gaming     — recommandé + réactivité en jeu", "Gaming      — recommended + in-game responsiveness"),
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

/// Version console.
pub fn run(opts: &Opts, profile: Option<Profile>) -> OptimizeReport {
    let mut rep = OptimizeReport { applied: 0, needs_reboot: false, needs_logoff: false };
    ui::header(trc("Optimisation de macOS", "Tuning macOS"));
    let profile = match profile {
        Some(p) => p,
        None if opts.yes || !ui::interactive() => Profile::Recommended,
        None => match choose_profile() {
            Some(p) => p,
            None => return rep,
        },
    };
    let tweaks = catalog();
    let states: Vec<Option<bool>> = tweaks.iter().map(is_applied).collect();
    let candidates: Vec<usize> = (0..tweaks.len()).filter(|&i| states[i] != Some(true)).collect();
    if candidates.is_empty() {
        ui::ok(trc("Tous les réglages disponibles sont déjà appliqués.", "Every available setting is already applied."));
        return rep;
    }
    let in_profile = |t: &Tweak| match profile {
        Profile::Gaming => t.recommended || t.gaming,
        _ => t.recommended,
    };
    let items: Vec<String> = candidates.iter().map(|&i| tweaks[i].name.to_string()).collect();
    let defaults: Vec<bool> = candidates.iter().map(|&i| in_profile(&tweaks[i])).collect();
    let chosen: Vec<usize> = if opts.yes {
        candidates.iter().zip(&defaults).filter(|(_, d)| **d).map(|(i, _)| *i).collect()
    } else {
        match ui::multi_select(trc("Réglages à appliquer", "Settings to apply"), &items, &defaults) {
            Some(sel) => sel.into_iter().map(|k| candidates[k]).collect(),
            None => return rep,
        }
    };
    if opts.dry_run {
        for &i in &chosen {
            ui::dry(tweaks[i].name);
            for c in describe_changes(&tweaks[i]) {
                ui::dim(&c);
            }
        }
        return rep;
    }
    let mut store = Store::load();
    for &i in &chosen {
        let t = &tweaks[i];
        match apply(t, &mut store) {
            Ok(()) => {
                ui::ok(t.name);
                rep.applied += 1;
                rep.needs_logoff |= t.after == After::Logoff;
                rep.needs_reboot |= t.after == After::Reboot;
            }
            Err(e) => ui::warn(&trcf("{0} — ignoré : {1}", "{0} — skipped: {1}", &[&t.name, &e])),
        }
    }
    if rep.needs_logoff {
        ui::warn(trc("Fermez la session puis rouvrez-la pour que tous les réglages prennent effet.", "Log out and back in for every setting to take effect."));
    }
    rep
}

/// Version console de l'annulation.
pub fn restore(opts: &Opts) {
    ui::header(trc("Annuler des optimisations", "Undo settings"));
    let mut store = Store::load();
    if store.entries.is_empty() {
        ui::ok(trc("Aucune optimisation à annuler.", "Nothing to undo."));
        return;
    }
    let ids: Vec<String> = store.entries.keys().cloned().collect();
    let items: Vec<String> = ids
        .iter()
        .map(|id| format!("{}  {}", store.entries[id].name, style(trcf("(appliqué le {0})", "(applied {0})", &[&store.entries[id].applied_at])).dim()))
        .collect();
    let chosen = if opts.yes {
        (0..ids.len()).collect()
    } else {
        match ui::multi_select(trc("Que voulez-vous remettre comme avant ?", "What do you want to put back?"), &items, &vec![true; ids.len()]) {
            Some(s) => s,
            None => return,
        }
    };
    for k in chosen {
        let id = &ids[k];
        let entry = store.entries[id].clone();
        if opts.dry_run {
            ui::dry(&trcf("Restaurer : {0}", "Restore: {0}", &[&entry.name]));
            continue;
        }
        let errs = backup::restore_entry(&entry);
        if errs.is_empty() {
            ui::ok(&trcf("Restauré : {0}", "Restored: {0}", &[&entry.name]));
            store.entries.remove(id);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_consistent() {
        let all = catalog();
        let mut ids: Vec<_> = all.iter().map(|t| t.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len(), "identifiants en double");
        let grouped: Vec<&str> = groups().into_iter().flat_map(|(_, v)| v).collect();
        for t in &all {
            assert!(grouped.contains(&t.id), "{} n'est dans aucun groupe", t.id);
        }
    }
}
