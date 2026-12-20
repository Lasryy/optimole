//! Détective des ralentissements : à partir des relevés (une fois par seconde), repère les moments où le
//! PC a peiné — processeur saturé, mémoire pleine, disque très sollicité, programme dont la mémoire ne
//! cesse de grossir — et désigne le coupable, expliqué en mots simples.
//!
//! Tout est local et léger : les relevés restent en mémoire (24 h au plus), seuls les ralentissements
//! détectés sont enregistrés (7 jours) dans le dossier de données d'OptiMole.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

use crate::i18n::tr;

/// Un relevé : la machine et les programmes qui consomment le plus.
#[derive(Clone, Debug, Default)]
pub struct Sample {
    /// Secondes (horloge Unix).
    pub t: i64,
    /// Processeur, en %.
    pub cpu: f32,
    /// Mémoire utilisée, 0..1.
    pub ram: f32,
    /// Octets lus + écrits sur le disque pendant la dernière seconde.
    pub disk: u64,
    /// (programme, % processeur) les plus gourmands, si relevés à ce tour.
    pub cpu_procs: Vec<(String, f32)>,
    /// (programme, octets disque/s) les plus actifs, si relevés à ce tour.
    pub disk_procs: Vec<(String, u64)>,
    /// (programme, mémoire) les plus gros, si relevés à ce tour.
    pub mem_procs: Vec<(String, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Cpu,
    Memory,
    Disk,
    Leak,
}

/// Un ralentissement détecté.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Event {
    pub start: i64,
    pub end: i64,
    pub kind: Kind,
    /// Valeur la plus haute pendant l'épisode (% processeur ou de mémoire, octets/s, octets gagnés).
    pub peak: f64,
    pub culprit: Option<String>,
}

impl Event {
    pub fn secs(&self) -> i64 {
        (self.end - self.start).max(1)
    }
}

/// Seuils : début quand la condition tient `start` relevés de suite, fin après `stop` relevés sans elle.
struct Rule {
    kind: Kind,
    start: usize,
    stop: usize,
}

const RULES: [Rule; 3] = [
    Rule { kind: Kind::Cpu, start: 5, stop: 5 },
    Rule { kind: Kind::Memory, start: 10, stop: 10 },
    Rule { kind: Kind::Disk, start: 15, stop: 5 },
];

/// Disque « très sollicité » : 150 Mo/s soutenus (téléchargements, mises à jour, analyses antivirus).
const DISK_BUSY: u64 = 150 * 1024 * 1024;
/// Fuite de mémoire : +1 Go et +50 % en 30 minutes, sans jamais redescendre nettement.
const LEAK_GAIN: u64 = 1024 * 1024 * 1024;
const LEAK_WINDOW: i64 = 30 * 60;

fn hot(kind: Kind, s: &Sample) -> bool {
    match kind {
        Kind::Cpu => s.cpu >= 90.0,
        Kind::Memory => s.ram >= 0.92,
        Kind::Disk => s.disk >= DISK_BUSY,
        Kind::Leak => false,
    }
}

fn level(kind: Kind, s: &Sample) -> f64 {
    match kind {
        Kind::Cpu => s.cpu as f64,
        Kind::Memory => s.ram as f64 * 100.0,
        Kind::Disk => s.disk as f64,
        Kind::Leak => 0.0,
    }
}

#[derive(Default)]
struct Open {
    hot_run: usize,
    cold_run: usize,
    active: bool,
    start: i64,
    last_hot: i64,
    peak: f64,
    /// Contribution de chaque programme pendant l'épisode.
    blame: HashMap<String, f64>,
}

pub struct Detector {
    open: [Open; 3],
    /// Mémoire de chaque programme dans le temps (un point par minute) pour repérer les fuites.
    mem: HashMap<String, VecDeque<(i64, u64)>>,
    last_mem_point: i64,
    leak_reported: HashMap<String, i64>,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    pub fn new() -> Self {
        Detector { open: Default::default(), mem: HashMap::new(), last_mem_point: 0, leak_reported: HashMap::new() }
    }

    /// Ajoute un relevé ; renvoie les ralentissements qui viennent de se terminer (ou de se confirmer).
    pub fn push(&mut self, s: &Sample) -> Vec<Event> {
        let mut out = Vec::new();
        for (i, rule) in RULES.iter().enumerate() {
            let o = &mut self.open[i];
            if hot(rule.kind, s) {
                o.hot_run += 1;
                o.cold_run = 0;
                if o.hot_run == 1 {
                    o.start = s.t;
                    o.peak = 0.0;
                    o.blame.clear();
                }
                o.last_hot = s.t;
                o.peak = o.peak.max(level(rule.kind, s));
                let procs: Vec<(String, f64)> = match rule.kind {
                    Kind::Cpu => s.cpu_procs.iter().map(|(n, v)| (n.clone(), *v as f64)).collect(),
                    Kind::Disk => s.disk_procs.iter().map(|(n, v)| (n.clone(), *v as f64)).collect(),
                    Kind::Memory => s.mem_procs.iter().map(|(n, v)| (n.clone(), *v as f64)).collect(),
                    Kind::Leak => Vec::new(),
                };
                for (n, v) in procs {
                    *o.blame.entry(n).or_insert(0.0) += v;
                }
                if o.hot_run >= rule.start {
                    o.active = true;
                }
            } else {
                o.cold_run += 1;
                if !o.active {
                    o.hot_run = 0;
                }
                if o.active && o.cold_run >= rule.stop {
                    let culprit = o.blame.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(n, _)| n.clone());
                    out.push(Event { start: o.start, end: o.last_hot, kind: rule.kind, peak: o.peak, culprit });
                    *o = Open::default();
                }
            }
        }
        out.extend(self.leaks(s));
        out
    }

    /// Ralentissements en cours en ce moment (confirmés, pas encore terminés), avec le suspect actuel.
    pub fn active(&self) -> Vec<(Kind, Option<String>)> {
        RULES
            .iter()
            .zip(&self.open)
            .filter(|(_, o)| o.active)
            .map(|(r, o)| (r.kind, o.blame.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|(n, _)| n.clone())))
            .collect()
    }

    /// Programmes dont la mémoire grossit sans arrêt (un point par minute, fenêtre de 30 minutes).
    fn leaks(&mut self, s: &Sample) -> Vec<Event> {
        if s.mem_procs.is_empty() || s.t - self.last_mem_point < 60 {
            return Vec::new();
        }
        self.last_mem_point = s.t;
        let mut out = Vec::new();
        for (name, bytes) in &s.mem_procs {
            let h = self.mem.entry(name.clone()).or_default();
            h.push_back((s.t, *bytes));
            while h.front().is_some_and(|(t, _)| s.t - *t > LEAK_WINDOW) {
                h.pop_front();
            }
            let (Some(&(t0, first)), Some(&(_, last))) = (h.front(), h.back()) else { continue };
            // assez d'historique, forte hausse, et pas de vraie redescente en route
            let steady = h.iter().zip(h.iter().skip(1)).all(|(a, b)| b.1 as f64 >= a.1 as f64 * 0.95);
            let grew = last > first + LEAK_GAIN && last as f64 >= first as f64 * 1.5;
            let recent = self.leak_reported.get(name).is_some_and(|&t| s.t - t < 3600);
            if s.t - t0 >= LEAK_WINDOW - 60 && steady && grew && !recent {
                self.leak_reported.insert(name.clone(), s.t);
                out.push(Event { start: t0, end: s.t, kind: Kind::Leak, peak: (last - first) as f64, culprit: Some(name.clone()) });
            }
        }
        // les programmes fermés ne gardent pas d'historique
        let alive: Vec<&String> = s.mem_procs.iter().map(|(n, _)| n).collect();
        self.mem.retain(|n, _| alive.contains(&n));
        out
    }
}

/// Coupable connu, en mots simples.
pub struct Why {
    pub who: &'static str,
    pub advice: &'static str,
    /// Une session de jeu peut-elle le mettre en pause ? (jamais le système, l'antivirus ou un launcher)
    pub pausable: bool,
}

pub fn explain(culprit: &str) -> Option<Why> {
    let c = culprit.to_lowercase();
    let c = c.trim_end_matches(".exe");
    let e = match c {
        "tiworker" | "trustedinstaller" | "wuauclt" | "mousocoreworker" | "usoclient" | "musnotification" | "softwareupdated" => Why {
            who: tr("Mises à jour du système", "System updates"),
            advice: tr("Une mise à jour s'installe. Laissez-la finir, ou réglez les heures d'activité pour qu'elle passe quand vous ne jouez pas.", "An update is installing. Let it finish, or set active hours so it runs when you're not playing."),
            pausable: false,
        },
        "msmpeng" | "mpdefendercoreservice" | "nissrv" | "xprotect" | "xprotectservice" => Why {
            who: tr("Analyse antivirus", "Antivirus scan"),
            advice: tr("L'antivirus analyse le disque. C'est normal de temps en temps ; une analyse planifiée la nuit évite la gêne.", "The antivirus is scanning the disk. That's normal now and then; a scheduled night scan avoids the hassle."),
            pausable: false,
        },
        "searchindexer" | "searchprotocolhost" | "mds" | "mds_stores" | "mdworker" | "mdworker_shared" => Why {
            who: tr("Indexation de la recherche", "Search indexing"),
            advice: tr("Le système indexe vos fichiers pour la recherche, souvent après beaucoup de nouveaux fichiers. Ça se calme tout seul.", "The system is indexing your files for search, often after many new files. It settles down by itself."),
            pausable: false,
        },
        "bird" | "cloudd" | "fileproviderd" | "cloudphotod" => Why {
            who: tr("Synchronisation iCloud", "iCloud sync"),
            advice: tr("iCloud synchronise vos fichiers ou vos photos. Ça se calme une fois la synchro terminée.", "iCloud is syncing your files or photos. It settles down once syncing is done."),
            pausable: false,
        },
        "onedrive" | "dropbox" | "googledrivefs" => Why {
            who: tr("Synchronisation dans le cloud", "Cloud sync"),
            advice: tr("Vos fichiers se synchronisent. Une session de jeu met la synchro en pause le temps de jouer.", "Your files are syncing. A game session pauses syncing while you play."),
            pausable: true,
        },
        "chrome" | "msedge" | "firefox" | "brave" | "opera" | "safari" | "google chrome" | "microsoft edge" | "brave browser" => Why {
            who: tr("Navigateur web", "Web browser"),
            advice: tr("Trop d'onglets ou un site gourmand. Fermez les onglets inutiles ou activez la mise en veille des onglets.", "Too many tabs or a heavy website. Close unused tabs or turn on sleeping tabs."),
            pausable: true,
        },
        "steam" | "steamwebhelper" | "steamservice" | "epicgameslauncher" | "battle.net" | "eadesktop" => Why {
            who: tr("Lanceur de jeux", "Game launcher"),
            advice: tr("Un téléchargement ou une mise à jour de jeu est en cours. Mettez les téléchargements en pause pendant que vous jouez.", "A game download or update is running. Pause downloads while you play."),
            pausable: false,
        },
        "kernel_task" => Why {
            who: tr("Le Mac a trop chaud", "The Mac is too hot"),
            advice: tr("macOS ralentit le processeur pour le refroidir. Dégagez les aérations et évitez de poser le Mac sur un tissu.", "macOS slows the processor to cool it down. Keep the vents clear and avoid soft surfaces."),
            pausable: false,
        },
        "backupd" => Why {
            who: tr("Sauvegarde Time Machine", "Time Machine backup"),
            advice: tr("Une sauvegarde est en cours. Elle se termine seule.", "A backup is running. It finishes by itself."),
            pausable: false,
        },
        "photoanalysisd" | "mediaanalysisd" => Why {
            who: tr("Analyse des photos", "Photo analysis"),
            advice: tr("Photos analyse votre photothèque (visages, objets), surtout la nuit ou sur secteur.", "Photos is analysing your library (faces, objects), mostly at night or on power."),
            pausable: false,
        },
        _ => return None,
    };
    Some(e)
}

/// Titre d'un ralentissement selon son type.
pub fn kind_title(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => tr("Processeur saturé", "Processor maxed out"),
        Kind::Memory => tr("Mémoire presque pleine", "Memory almost full"),
        Kind::Disk => tr("Disque très sollicité", "Heavy disk activity"),
        Kind::Leak => tr("Mémoire qui grossit sans arrêt", "Memory that keeps growing"),
    }
}

/// Conseil général quand le coupable n'est pas connu.
pub fn kind_advice(k: Kind) -> &'static str {
    match k {
        Kind::Cpu => tr("Un programme a monopolisé le processeur. S'il revient souvent, fermez-le pendant que vous jouez.", "One program hogged the processor. If it keeps happening, close it while you play."),
        Kind::Memory => tr("La mémoire était presque pleine : le système a dû ralentir. Fermez des programmes ou lancez une session de jeu.", "Memory was almost full, so the system had to slow down. Close some programs or start a game session."),
        Kind::Disk => tr("Le disque était très occupé : tout ce qui le lit attendait (chargements, ouverture d'applis).", "The disk was very busy: everything reading from it had to wait (loading screens, opening apps)."),
        Kind::Leak => tr("Ce programme garde de plus en plus de mémoire. Redémarrez-le de temps en temps.", "This program keeps holding more and more memory. Restart it now and then."),
    }
}

// ───────────── Courbe des dernières 24 h (une valeur par minute) ─────────────

/// Une minute résumée : processeur moyen, mémoire et disque au plus haut.
#[derive(Clone, Copy, Debug, Default)]
pub struct Minute {
    pub t: i64,
    pub cpu: f32,
    pub ram: f32,
    pub disk: u64,
}

#[derive(Default)]
pub struct Timeline {
    pub minutes: VecDeque<Minute>,
    acc: Option<(Minute, u32)>,
}

impl Timeline {
    /// Ajoute un relevé ; renvoie vrai quand une minute vient de se clore.
    pub fn push(&mut self, s: &Sample) -> bool {
        let m = s.t - s.t.rem_euclid(60);
        let mut closed = false;
        if let Some((cur, n)) = self.acc.as_mut() {
            if cur.t == m {
                cur.cpu += s.cpu;
                cur.ram = cur.ram.max(s.ram);
                cur.disk = cur.disk.max(s.disk);
                *n += 1;
                return false;
            }
            let mut done = *cur;
            done.cpu /= *n as f32;
            self.minutes.push_back(done);
            while self.minutes.front().is_some_and(|f| s.t - f.t > 86_400) {
                self.minutes.pop_front();
            }
            closed = true;
        }
        self.acc = Some((Minute { t: m, cpu: s.cpu, ram: s.ram, disk: s.disk }, 1));
        closed
    }
}

/// Coupables qui reviennent : (programme, nombre de fois, durée totale en secondes), les plus fréquents d'abord.
pub fn recurring(events: &[Event]) -> Vec<(String, usize, i64)> {
    let mut by: HashMap<&str, (usize, i64)> = HashMap::new();
    for e in events {
        if let Some(c) = &e.culprit {
            let x = by.entry(c.as_str()).or_insert((0, 0));
            x.0 += 1;
            x.1 += e.secs();
        }
    }
    let mut v: Vec<(String, usize, i64)> = by.into_iter().filter(|(_, (n, _))| *n >= 2).map(|(c, (n, s))| (c.to_string(), n, s)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
    v
}

/// « Aujourd'hui 14:32 », « Hier 09:10 », sinon « 12/12 18:05 » (heure locale).
pub fn when(t: i64, now: i64) -> String {
    use chrono::{Local, TimeZone};
    let (Some(at), Some(today)) = (Local.timestamp_opt(t, 0).single(), Local.timestamp_opt(now, 0).single()) else { return String::new() };
    let days = (today.date_naive() - at.date_naive()).num_days();
    let hm = at.format("%H:%M").to_string();
    match days {
        0 => crate::i18n::trf("Aujourd'hui {0}", "Today {0}", &[&hm]),
        1 => crate::i18n::trf("Hier {0}", "Yesterday {0}", &[&hm]),
        _ => at.format("%d/%m %H:%M").to_string(),
    }
}

/// « 45 s », « 3 min », « 1 h 20 ».
pub fn duration(secs: i64) -> String {
    match secs {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{} min", (s + 30) / 60),
        s => format!("{} h {:02}", s / 3600, (s % 3600) / 60),
    }
}

// ───────────── Historique des ralentissements (7 jours) ─────────────

fn file() -> std::path::PathBuf {
    crate::logx::data_dir().join("slowdowns.json")
}

pub fn load() -> Vec<Event> {
    std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Ajoute des ralentissements et garde les 7 derniers jours.
pub fn record(new: &[Event], now: i64) -> Vec<Event> {
    let mut all = load();
    all.extend_from_slice(new);
    all.retain(|e| now - e.end <= 7 * 86_400);
    all.sort_by_key(|e| e.start);
    if let Ok(j) = serde_json::to_string(&all) {
        let _ = std::fs::write(file(), j);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(t: i64, cpu: f32, ram: f32) -> Sample {
        Sample { t, cpu, ram, cpu_procs: vec![("TiWorker".into(), 70.0), ("chrome".into(), 10.0)], ..Default::default() }
    }

    #[test]
    fn a_short_spike_is_not_a_slowdown() {
        let mut d = Detector::new();
        let mut ev = Vec::new();
        for t in 0..3 {
            ev.extend(d.push(&sample(t, 99.0, 0.4)));
        }
        for t in 3..20 {
            ev.extend(d.push(&sample(t, 20.0, 0.4)));
        }
        assert!(ev.is_empty(), "{ev:?}");
    }

    #[test]
    fn sustained_cpu_names_the_culprit() {
        let mut d = Detector::new();
        let mut ev = Vec::new();
        for t in 0..30 {
            ev.extend(d.push(&sample(t, 97.0, 0.4)));
        }
        for t in 30..40 {
            ev.extend(d.push(&sample(t, 15.0, 0.4)));
        }
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].kind, Kind::Cpu);
        assert_eq!(ev[0].culprit.as_deref(), Some("TiWorker"));
        assert_eq!(ev[0].secs(), 29);
        assert_eq!(explain("TiWorker.exe").map(|e| e.who), Some(tr("Mises à jour du système", "System updates")));
        assert!(explain("msedge.exe").is_some_and(|e| e.pausable));
        assert!(explain("MsMpEng").is_some_and(|e| !e.pausable));
    }

    #[test]
    fn recurring_culprits_are_ranked() {
        let ev = |c: &str, len: i64| Event { start: 0, end: len, kind: Kind::Cpu, peak: 99.0, culprit: Some(c.into()) };
        let r = recurring(&[ev("a", 10), ev("b", 60), ev("b", 60), ev("a", 30), ev("a", 5), ev("solo", 900)]);
        assert_eq!(r, vec![("a".to_string(), 3, 45), ("b".to_string(), 2, 120)]);
        assert_eq!(duration(45), "45 s");
        assert_eq!(duration(200), "3 min");
        assert_eq!(duration(4800), "1 h 20");
    }

    #[test]
    fn the_timeline_keeps_one_point_per_minute() {
        let mut tl = Timeline::default();
        for t in 0..185 {
            tl.push(&Sample { t, cpu: if t < 60 { 50.0 } else { 10.0 }, ram: 0.5, ..Default::default() });
        }
        assert_eq!(tl.minutes.len(), 3);
        assert_eq!(tl.minutes[0].cpu, 50.0);
        assert_eq!(tl.minutes[1].t, 60);
    }

    #[test]
    fn a_steady_memory_climb_is_a_leak() {
        let mut d = Detector::new();
        let gb = 1024 * 1024 * 1024u64;
        let mut ev = Vec::new();
        for m in 0..=31 {
            let s = Sample { t: m * 60, cpu: 10.0, ram: 0.5, mem_procs: vec![("leaky".into(), gb + m as u64 * gb / 15), ("calm".into(), gb)], ..Default::default() };
            ev.extend(d.push(&s));
        }
        assert!(ev.iter().any(|e| e.kind == Kind::Leak && e.culprit.as_deref() == Some("leaky")), "{ev:?}");
        assert!(!ev.iter().any(|e| e.culprit.as_deref() == Some("calm")));
    }
}
