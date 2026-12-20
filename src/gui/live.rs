//! Mesures en direct, prises en arrière-plan une fois par seconde et partagées par toutes les pages :
//! processeur, mémoire, réseau, lecteurs (espace libre et activité) et programmes les plus gourmands.
//! L'interface ne mesure jamais rien elle-même : elle lit le dernier relevé.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use sysinfo::{DiskKind, Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

/// Nombre de relevés gardés pour les courbes (une minute).
pub const HISTORY: usize = 60;

#[derive(Clone, Default, Debug)]
pub struct Drive {
    /// Racine du lecteur, « C:\ ».
    pub mount: PathBuf,
    /// « C: »
    pub letter: String,
    pub free: u64,
    pub total: u64,
    pub system: bool,
    pub ssd: bool,
    /// Octets lus / écrits par seconde.
    pub read: u64,
    pub write: u64,
}

impl Drive {
    pub fn used_frac(&self) -> f32 {
        1.0 - self.free as f32 / self.total.max(1) as f32
    }
}

#[derive(Clone, Default)]
pub struct Snapshot {
    /// 0 tant qu'aucun relevé n'est arrivé.
    pub seq: u64,
    pub cpu: f32,
    pub threads: usize,
    pub ram_used: u64,
    pub ram_total: u64,
    pub down: u64,
    pub up: u64,
    /// Lecteurs fixes, celui de Windows d'abord.
    pub drives: Vec<Drive>,
    /// (nom, mémoire, nombre de processus, % processeur), les plus gros en mémoire d'abord.
    pub top: Vec<(String, u64, u32, f32)>,
    pub cpu_hist: VecDeque<f32>,
    pub ram_hist: VecDeque<f32>,
    pub net_hist: VecDeque<u64>,
}

impl Snapshot {
    pub fn ram_frac(&self) -> f32 {
        self.ram_used as f32 / self.ram_total.max(1) as f32
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDrives() -> u32;
}

pub struct Live {
    shared: Arc<Mutex<Snapshot>>,
    /// Les programmes ne sont relevés que si une page les affiche (ça coûte un peu plus).
    procs: Arc<AtomicBool>,
    /// Redessiner l'interface à chaque relevé seulement si la page affiche des mesures.
    visible: Arc<AtomicBool>,
}

impl Live {
    pub fn start(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Snapshot::default()));
        let procs = Arc::new(AtomicBool::new(true));
        let visible = Arc::new(AtomicBool::new(true));
        let (s, p, v, ctx) = (shared.clone(), procs.clone(), visible.clone(), ctx.clone());
        std::thread::Builder::new()
            .name("optimole-live".into())
            .spawn(move || sampler(s, p, v, ctx))
            .ok();
        Live { shared, procs, visible }
    }

    pub fn get(&self) -> Snapshot {
        self.shared.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// À appeler à chaque image : ce que la page affichée a besoin de voir bouger.
    pub fn want(&self, measures: bool, processes: bool) {
        self.visible.store(measures, Ordering::Relaxed);
        self.procs.store(processes, Ordering::Relaxed);
    }
}

/// Empreinte de l'ensemble des lecteurs : change quand un disque est branché ou retiré.
#[cfg(windows)]
fn drive_signature(_disks: &Disks) -> u32 {
    unsafe { GetLogicalDrives() }
}

#[cfg(target_os = "macos")]
fn drive_signature(disks: &Disks) -> u32 {
    disks.list().iter().filter(|d| optimole::sys::is_user_volume(d.mount_point())).count() as u32
}

fn read_drives(disks: &Disks, elapsed: f64, sysd: &std::path::Path, io: bool) -> Vec<Drive> {
    let mut v: Vec<Drive> = disks
        .list()
        .iter()
        .filter(|d| !d.is_removable() && d.total_space() > 0 && optimole::sys::is_user_volume(d.mount_point()))
        .map(|d| {
            let mount = d.mount_point().to_path_buf();
            let u = d.usage();
            Drive {
                letter: mount.display().to_string().trim_end_matches('\\').to_string(),
                system: mount.as_path() == sysd,
                mount,
                free: d.available_space(),
                total: d.total_space(),
                ssd: d.kind() == DiskKind::SSD,
                read: if io { (u.read_bytes as f64 / elapsed) as u64 } else { 0 },
                write: if io { (u.written_bytes as f64 / elapsed) as u64 } else { 0 },
            }
        })
        .collect();
    v.sort_by_key(|d| (!d.system, d.letter.clone()));
    v
}

fn push<T>(h: &mut VecDeque<T>, x: T) {
    if h.len() >= HISTORY {
        h.pop_front();
    }
    h.push_back(x);
}

fn sampler(shared: Arc<Mutex<Snapshot>>, procs: Arc<AtomicBool>, visible: Arc<AtomicBool>, ctx: egui::Context) {
    let sysd = optimole::sys::system_drive();
    let mut sys = System::new();
    let mut nets = Networks::new_with_refreshed_list();
    let mut disks = Disks::new_with_refreshed_list();
    let mut letters = drive_signature(&disks);
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    let mut last = Instant::now();
    let mut tick: u64 = 0;
    let mut top: Vec<(String, u64, u32, f32)> = Vec::new();
    // premier relevé presque tout de suite, les suivants toutes les secondes
    std::thread::sleep(Duration::from_millis(250));
    loop {
        let elapsed = last.elapsed().as_secs_f64().max(0.2);
        last = Instant::now();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        nets.refresh(true);

        // un lecteur branché ou retiré : la liste est relue (l'activité repart de zéro ce tour-ci)
        // Windows : masque des lettres de lecteur ; macOS : liste relue toutes les 10 s
        let relist = cfg!(target_os = "macos") && tick > 0 && tick.is_multiple_of(10);
        let now_letters = if relist { drive_signature(&Disks::new_with_refreshed_list()) } else { drive_signature(&disks) };
        let io = if now_letters != letters {
            letters = now_letters;
            disks = Disks::new_with_refreshed_list();
            false
        } else {
            disks.refresh(true);
            tick > 0
        };

        let want_procs = procs.load(Ordering::Relaxed);
        if want_procs && (tick.is_multiple_of(2) || top.is_empty()) {
            sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_cpu().with_memory());
            let ncpu = sys.cpus().len().max(1) as f32;
            let mut by: HashMap<String, (u64, u32, f32)> = HashMap::new();
            for p in sys.processes().values() {
                let n = p.name().to_string_lossy().trim_end_matches(".exe").to_string();
                if n.to_lowercase().contains("idle") {
                    continue;
                }
                let e = by.entry(n).or_insert((0, 0, 0.0));
                e.0 += p.memory();
                e.1 += 1;
                e.2 += p.cpu_usage() / ncpu;
            }
            let mut v: Vec<(String, u64, u32, f32)> = by.into_iter().map(|(n, (m, c, cpu))| (n, m, c, cpu)).collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            v.truncate(8);
            top = v;
        }

        let (rx, tx) = nets.iter().fold((0u64, 0u64), |(a, b), (_, n)| (a + n.received(), b + n.transmitted()));
        let drives = read_drives(&disks, elapsed, &sysd, io);
        if let Ok(mut s) = shared.lock() {
            s.seq += 1;
            s.cpu = sys.global_cpu_usage();
            s.threads = sys.cpus().len();
            s.ram_total = sys.total_memory();
            s.ram_used = sys.total_memory().saturating_sub(sys.available_memory());
            s.down = (rx as f64 / elapsed) as u64;
            s.up = (tx as f64 / elapsed) as u64;
            s.drives = drives;
            s.top = top.clone();
            let (cpu, ram, down) = (s.cpu, s.ram_frac(), s.down);
            push(&mut s.cpu_hist, cpu);
            push(&mut s.ram_hist, ram);
            push(&mut s.net_hist, down);
        }
        if visible.load(Ordering::Relaxed) {
            ctx.request_repaint();
        }
        tick += 1;
        std::thread::sleep(Duration::from_millis(1000).saturating_sub(last.elapsed()));
    }
}
