//! Analyseur d'espace disque (lecture seule) : taille de chaque dossier, plus gros fichiers,
//! et explications pour les gros éléments connus. Ne supprime jamais rien.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use crate::i18n::tr;
use crate::safety::is_reparse;

/// Dossiers jamais parcourus : sur macOS, les vues du volume système et les autres disques
/// (sinon tout serait compté deux fois).
fn skipped(path: &Path) -> bool {
    if cfg!(target_os = "macos") {
        matches!(path.to_str(), Some("/System/Volumes" | "/Volumes" | "/dev" | "/private/var/vm" | "/cores"))
    } else {
        false
    }
}

/// Un dossier de l'arbre.
#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub size: u64,
    pub files: u64,
    /// Taille des fichiers posés directement dans ce dossier.
    pub own: u64,
    pub children: Vec<usize>,
    pub parent: Option<usize>,
}

#[derive(Clone)]
pub struct Map {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    /// Plus gros fichiers (chemin, taille), du plus gros au plus petit.
    pub big_files: Vec<(PathBuf, u64)>,
    pub files: u64,
    pub unreadable: u64,
    pub cancelled: bool,
}

impl Map {
    /// Chemin complet d'un nœud.
    pub fn path_of(&self, mut i: usize) -> PathBuf {
        let mut parts = Vec::new();
        while let Some(p) = self.nodes[i].parent {
            parts.push(self.nodes[i].name.clone());
            i = p;
        }
        let mut path = self.root.clone();
        for part in parts.iter().rev() {
            path.push(part);
        }
        path
    }

    /// Nœud d'un dossier à partir de son chemin.
    fn find(&self, path: &Path) -> Option<usize> {
        let rel = path.strip_prefix(&self.root).ok()?;
        let mut i = 0;
        for c in rel.components() {
            let name = c.as_os_str().to_string_lossy();
            i = *self.nodes[i].children.iter().find(|&&k| self.nodes[k].name == name)?;
        }
        Some(i)
    }

    /// Retire `size` octets et `files` fichiers d'un dossier et de tous ses parents.
    fn shrink(&mut self, mut i: usize, size: u64, files: u64) {
        loop {
            self.nodes[i].size = self.nodes[i].size.saturating_sub(size);
            self.nodes[i].files = self.nodes[i].files.saturating_sub(files);
            match self.nodes[i].parent {
                Some(p) => i = p,
                None => break,
            }
        }
        self.files = self.files.saturating_sub(files);
    }

    /// Supprimé ailleurs (Explorateur, Finder) : retire les gros fichiers et les sous-dossiers de `at`
    /// qui n'existent plus, et corrige les tailles jusqu'à la racine. Renvoie true si quelque chose a changé.
    pub fn prune_missing(&mut self, at: usize) -> bool {
        let mut changed = false;
        let gone: Vec<(PathBuf, u64)> = self.big_files.iter().filter(|(p, _)| !p.exists()).cloned().collect();
        for (p, size) in gone {
            self.big_files.retain(|(q, _)| *q != p);
            if let Some(dir) = p.parent().and_then(|d| self.find(d)) {
                self.nodes[dir].own = self.nodes[dir].own.saturating_sub(size);
                self.shrink(dir, size, 1);
            }
            changed = true;
        }
        let missing: Vec<usize> = self.nodes[at].children.iter().copied().filter(|&c| !self.path_of(c).exists()).collect();
        for c in missing {
            let (size, files) = (self.nodes[c].size, self.nodes[c].files);
            self.nodes[at].children.retain(|&k| k != c);
            self.shrink(at, size, files);
            changed = true;
        }
        changed
    }

    /// Remplace le contenu du dossier `at` par une nouvelle analyse de ce seul dossier.
    pub fn graft(&mut self, at: usize, sub: Map) {
        if sub.cancelled || sub.nodes.is_empty() {
            return;
        }
        let base = self.nodes.len();
        let map_idx = |k: usize| if k == 0 { at } else { base + k - 1 };
        let old = (self.nodes[at].size, self.nodes[at].files);
        let new_root = &sub.nodes[0];
        let (new_size, new_files) = (new_root.size, new_root.files);
        for n in sub.nodes.iter().skip(1) {
            self.nodes.push(Node {
                name: n.name.clone(),
                size: n.size,
                files: n.files,
                own: n.own,
                children: n.children.iter().map(|&c| map_idx(c)).collect(),
                parent: n.parent.map(map_idx),
            });
        }
        self.nodes[at].children = new_root.children.iter().map(|&c| map_idx(c)).collect();
        self.nodes[at].own = new_root.own;
        // l'écart de taille remonte jusqu'à la racine
        let mut i = at;
        loop {
            self.nodes[i].size = (self.nodes[i].size + new_size).saturating_sub(old.0);
            self.nodes[i].files = (self.nodes[i].files + new_files).saturating_sub(old.1);
            match self.nodes[i].parent {
                Some(p) => i = p,
                None => break,
            }
        }
        self.files = (self.files + new_files).saturating_sub(old.1);
        let root = self.path_of(at);
        self.big_files.retain(|(p, _)| !p.starts_with(&root));
        self.big_files.extend(sub.big_files);
        self.big_files.sort_by(|a, b| b.1.cmp(&a.1));
        self.big_files.truncate(BIG_KEEP);
    }
}

const BIG_FILE: u64 = 100 * 1024 * 1024;
const BIG_KEEP: usize = 40;

struct Ctx<'a> {
    cancel: &'a AtomicBool,
    files: AtomicU64,
    bytes: AtomicU64,
    unreadable: AtomicU64,
    big: Mutex<Vec<(PathBuf, u64)>>,
    progress: &'a (dyn Fn(u64, u64) + Sync),
}

impl Ctx<'_> {
    fn add_big(&self, p: PathBuf, size: u64) {
        if let Ok(mut b) = self.big.lock() {
            b.push((p, size));
            if b.len() > BIG_KEEP * 4 {
                b.sort_by(|a, c| c.1.cmp(&a.1));
                b.truncate(BIG_KEEP);
            }
        }
    }
}

fn walk(path: &Path, name: String, nodes: &mut Vec<Node>, parent: Option<usize>, ctx: &Ctx) -> usize {
    let idx = nodes.len();
    nodes.push(Node { name, size: 0, files: 0, own: 0, children: Vec::new(), parent });
    let Ok(rd) = fs::read_dir(path) else {
        ctx.unreadable.fetch_add(1, Ordering::Relaxed);
        return idx;
    };
    let (mut size, mut files, mut own) = (0u64, 0u64, 0u64);
    for e in rd.flatten() {
        if ctx.cancel.load(Ordering::Relaxed) {
            break;
        }
        // Les métadonnées viennent de l'énumération elle-même (pas d'appel supplémentaire).
        let Ok(md) = e.metadata() else { continue };
        if is_reparse(&md) || skipped(&e.path()) {
            continue; // jonctions, liens, fichiers cloud : jamais suivis
        }
        if md.is_dir() {
            let c = walk(&e.path(), e.file_name().to_string_lossy().to_string(), nodes, Some(idx), ctx);
            nodes[idx].children.push(c);
            size += nodes[c].size;
            files += nodes[c].files;
        } else {
            let len = md.len();
            size += len;
            own += len;
            files += 1;
            if len >= BIG_FILE {
                ctx.add_big(e.path(), len);
            }
            let n = ctx.files.fetch_add(1, Ordering::Relaxed) + 1;
            let b = ctx.bytes.fetch_add(len, Ordering::Relaxed) + len;
            if n.is_multiple_of(4096) {
                (ctx.progress)(n, b);
            }
        }
    }
    let node = &mut nodes[idx];
    node.size = size;
    node.files = files;
    node.own = own;
    idx
}

/// Analyse `root` (un lecteur ou un dossier). `progress(fichiers, octets)` est appelé régulièrement.
pub fn scan(root: &Path, progress: &(dyn Fn(u64, u64) + Sync), cancel: &AtomicBool) -> Map {
    let ctx = Ctx {
        cancel,
        files: AtomicU64::new(0),
        bytes: AtomicU64::new(0),
        unreadable: AtomicU64::new(0),
        big: Mutex::new(Vec::new()),
        progress,
    };
    let mut nodes = vec![Node { name: root.display().to_string(), size: 0, files: 0, own: 0, children: Vec::new(), parent: None }];

    // Premier niveau : les sous-dossiers sont analysés en parallèle.
    let mut dirs = Vec::new();
    if let Ok(rd) = fs::read_dir(root) {
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if is_reparse(&md) || skipped(&e.path()) {
                continue;
            }
            if md.is_dir() {
                dirs.push((e.path(), e.file_name().to_string_lossy().to_string()));
            } else {
                nodes[0].size += md.len();
                nodes[0].own += md.len();
                nodes[0].files += 1;
                if md.len() >= BIG_FILE {
                    ctx.add_big(e.path(), md.len());
                }
            }
        }
    }
    let subtrees: Vec<Vec<Node>> = std::thread::scope(|s| {
        let handles: Vec<_> = dirs
            .iter()
            .map(|(p, n)| {
                let ctx = &ctx;
                s.spawn(move || {
                    let mut v = Vec::new();
                    walk(p, n.clone(), &mut v, None, ctx);
                    v
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
    });
    for sub in subtrees {
        if sub.is_empty() {
            continue;
        }
        let off = nodes.len();
        for (k, mut n) in sub.into_iter().enumerate() {
            n.children.iter_mut().for_each(|c| *c += off);
            n.parent = if k == 0 { Some(0) } else { n.parent.map(|p| p + off) };
            nodes.push(n);
        }
        nodes[0].children.push(off);
        nodes[0].size += nodes[off].size;
        nodes[0].files += nodes[off].files;
    }
    // Enfants triés du plus gros au plus petit.
    let sizes: Vec<u64> = nodes.iter().map(|n| n.size).collect();
    for n in nodes.iter_mut() {
        n.children.sort_by(|a, b| sizes[*b].cmp(&sizes[*a]));
    }
    let mut big = ctx.big.into_inner().unwrap_or_default();
    big.sort_by(|a, b| b.1.cmp(&a.1));
    big.truncate(BIG_KEEP);
    Map {
        root: root.to_path_buf(),
        files: ctx.files.load(Ordering::Relaxed),
        unreadable: ctx.unreadable.load(Ordering::Relaxed),
        cancelled: cancel.load(Ordering::Relaxed),
        nodes,
        big_files: big,
    }
}

/// Où agir dans l'app pour un élément connu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Where {
    Clean,
    Optimize,
    Repair,
    Nowhere,
}

/// Fichier ou dossier du système à ne jamais supprimer soi-même (mémoire virtuelle, veille prolongée,
/// dossiers de Windows ou de macOS). Affiché comme tel dans « Espace disque ».
pub fn is_system(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(name.as_str(), "hiberfil.sys" | "pagefile.sys" | "swapfile.sys" | "dumpstack.log" | "bootmgr" | "sleepimage") {
        return true;
    }
    let n = crate::safety::norm(path);
    let roots: Vec<String> = if cfg!(windows) {
        let win = crate::safety::norm(&crate::sys::windir());
        let mut v = vec![win];
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Some(p) = crate::sys::env_path(var) {
                v.push(crate::safety::norm(&p));
            }
        }
        v
    } else {
        ["/System", "/Library", "/usr", "/bin", "/sbin", "/private/var/vm", "/private/var/db"].iter().map(|p| crate::safety::norm(Path::new(p))).collect()
    };
    roots.iter().any(|r| crate::safety::under(&n, r))
}

/// Ce qu'on peut faire d'un gros élément, dit simplement à l'utilisateur.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Le système en a besoin : jamais à la main.
    System,
    /// Appartient à une appli (réglages, sauvegardes, machines virtuelles) : à gérer depuis l'appli.
    AppData,
    /// Cache : se recrée tout seul, supprimable (le plus sûr : Nettoyage).
    Cache,
    /// Un fichier de l'utilisateur : à lui de voir.
    Yours,
}

fn segs(path: &Path) -> Vec<String> {
    crate::safety::norm(path).split('\\').map(String::from).collect()
}

/// Verdict et explication pour un gros fichier ou dossier.
pub fn verdict(path: &Path) -> (Verdict, &'static str) {
    let s = segs(path);
    let has = |names: &[&str]| s.iter().any(|x| names.contains(&x.as_str()));
    let name = s.last().cloned().unwrap_or_default();
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // 1. le système
    let photos = s.iter().any(|x| x.ends_with(".photoslibrary"));
    if photos {
        return (Verdict::System, tr("Photothèque : ne touchez à rien dedans, gérez vos photos depuis l'app Photos.", "Photos library: don't touch anything inside, manage your photos from the Photos app."));
    }
    if is_system(path) || has(&["system volume information", "recovery", "$winreagent", "$windows.~bt", "$windows.~ws"]) {
        let why = match name.as_str() {
            "hiberfil.sys" => tr("Fichier de veille prolongée, verrouillé par Windows. Pour récupérer cette place : Optimisation › Désactiver la mise en veille prolongée.", "Hibernation file, locked by Windows. To get this space back: Tuning › Turn off hibernation."),
            "pagefile.sys" | "swapfile.sys" => tr("Mémoire virtuelle de Windows : sans elle, les applis plantent quand la mémoire est pleine.", "Windows virtual memory: without it, apps crash when memory runs out."),
            "system volume information" => tr("Points de restauration de Windows : gérez-les dans « Protection du système ».", "Windows restore points: manage them in “System Protection”."),
            _ => tr("Windows en a besoin : le supprimer peut empêcher le PC de démarrer ou casser des programmes.", "Windows needs it: deleting it can stop the PC from starting or break programs."),
        };
        return (Verdict::System, why);
    }
    // 2. sauvegardes de jeux et données d'applis
    if has(&["saves", "saved games", "savegames", "saved"]) || ext == "sav" {
        return (Verdict::AppData, tr("Sauvegarde de jeu : la supprimer efface votre progression.", "Game save: deleting it erases your progress."));
    }
    // 3. caches (se recréent)
    let cache = has(&["cache", "caches", "code cache", "gpucache", "shadercache", "dxcache", "glcache", "nv_cache", "shaders", "htmlcache", "dstorage", "deriveddata", "inetcache"])
        || (has(&["temp"]) && has(&["appdata", "windows"]));
    if cache {
        return (Verdict::Cache, tr("Cache : se recrée tout seul si on le supprime. Le plus sûr : passer par Nettoyage.", "Cache: it rebuilds itself if deleted. The safest way: use Cleaning."));
    }
    // 4. disques virtuels, modèles d'IA, dossiers d'applis
    if matches!(ext.as_str(), "vhdx" | "vhd" | "qcow2" | "vmdk" | "vdi" | "raw") || has(&[".android", "docker", ".ollama", "wsl", "packages"]) {
        if let Some((h, _)) = hint(path) {
            return (Verdict::AppData, h);
        }
        return (Verdict::AppData, tr("Disque virtuel ou données d'une appli : supprimez-le depuis cette appli, jamais à la main, sinon tout son contenu est perdu.", "Virtual disk or app data: remove it from that app, never by hand, or everything inside is lost."));
    }
    let in_app_data = has(&["appdata"]) || (cfg!(target_os = "macos") && s.windows(2).any(|w| w[1] == "library" && !w[0].is_empty()) && !has(&["caches"]));
    if in_app_data || matches!(ext.as_str(), "sqlite" | "db" | "ldb") {
        return (Verdict::AppData, tr("Appartient à une appli (réglages, données, sauvegardes) : supprimez-le depuis cette appli, jamais à la main.", "Belongs to an app (settings, data, saves): remove it from that app, never by hand."));
    }
    // 5. le reste : vos fichiers
    if let Some((h, _)) = hint(path) {
        return (Verdict::Yours, h);
    }
    (Verdict::Yours, tr("Un de vos fichiers : à vous de voir si vous en avez encore besoin.", "One of your files: up to you whether you still need it."))
}

/// Explication pour un gros dossier ou fichier connu (nom ou chemin).
pub fn hint(path: &Path) -> Option<(&'static str, Where)> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let full = path.to_string_lossy().to_lowercase();
    if is_system(path) && !matches!(name.as_str(), "hiberfil.sys" | "pagefile.sys" | "swapfile.sys" | "winsxs" | "softwaredistribution") {
        return Some((tr("Dossier ou fichier du système : n'y supprimez rien vous-même", "System folder or file: don't delete anything here yourself"), Where::Nowhere));
    }
    let h = match name.as_str() {
        "windows.old" => (tr("Ancienne installation de Windows : supprimable dans Paramètres › Stockage", "Previous Windows installation: removable in Settings › Storage"), Where::Nowhere),
        "hiberfil.sys" => (tr("Fichier de mise en veille prolongée : désactivable dans Optimisation", "Hibernation file: can be turned off in Tuning"), Where::Optimize),
        "pagefile.sys" | "swapfile.sys" => (tr("Mémoire virtuelle de Windows : à laisser", "Windows virtual memory: leave it"), Where::Nowhere),
        "$recycle.bin" => (tr("Corbeille : à vider dans Nettoyage si besoin", "Recycle Bin: empty it in Cleaning if needed"), Where::Clean),
        "winsxs" => (tr("Composants Windows : Réparation › Nettoyer les anciennes mises à jour", "Windows components: Repair › Clean up old updates"), Where::Repair),
        "softwaredistribution" => (tr("Téléchargements de Windows Update, gérés par Windows", "Windows Update downloads, managed by Windows"), Where::Nowhere),
        "node_modules" => (tr("Dépendances d'un projet de code : se réinstallent à la demande", "Code project dependencies: reinstalled on demand"), Where::Nowhere),
        "steamapps" | "common" if full.contains("steam") => (tr("Jeux Steam : désinstallez depuis Steam ceux que vous n'utilisez plus", "Steam games: uninstall the ones you no longer play from Steam"), Where::Nowhere),
        "temp" if full.contains("appdata") || full.ends_with("windows\\temp") => (tr("Fichiers temporaires : Nettoyage", "Temporary files: Cleaning"), Where::Clean),
        ".ollama" | "models" if full.contains(".ollama") => (tr("Modèles d'IA Ollama : supprimez ceux que vous n'utilisez plus avec « ollama rm »", "Ollama AI models: remove unused ones with “ollama rm”"), Where::Nowhere),
        "adobetemp" => (tr("Fichiers temporaires d'Adobe : supprimables quand aucune appli Adobe n'est ouverte", "Adobe temporary files: removable when no Adobe app is open"), Where::Nowhere),
        "avd" if full.contains(".android") => (tr("Émulateurs Android : supprimables depuis Android Studio", "Android emulators: removable from Android Studio"), Where::Nowhere),
        "downloads" | "téléchargements" => (tr("Téléchargements : faites le tri des anciens installeurs", "Downloads: sort out old installers"), Where::Nowhere),
        // macOS
        ".trash" => (tr("Corbeille : à vider dans Nettoyage si besoin", "Recycle Bin: empty it in Cleaning if needed"), Where::Clean),
        "caches" if full.contains("library") => (tr("Caches des applis : Nettoyage", "App caches: Cleaning"), Where::Clean),
        "deriveddata" => (tr("Fichiers de compilation de Xcode : Nettoyage", "Xcode build files: Cleaning"), Where::Clean),
        "coresimulator" => (tr("Simulateurs iOS : supprimez les anciens depuis Xcode", "iOS simulators: remove old ones from Xcode"), Where::Nowhere),
        "backup" if full.contains("mobilesync") => (tr("Sauvegardes d'iPhone et d'iPad : gérez-les dans le Finder", "iPhone and iPad backups: manage them in Finder"), Where::Nowhere),
        "docker.raw" => (tr("Disque virtuel de Docker : réduisez-le dans les réglages de Docker", "Docker's virtual disk: shrink it in Docker's settings"), Where::Nowhere),
        _ => {
            if name.ends_with(".vhdx") || name.ends_with(".vhd") {
                (tr("Disque virtuel (WSL, Docker…) : à compacter depuis l'outil concerné", "Virtual disk (WSL, Docker…): compact it from that tool"), Where::Nowhere)
            } else if name.ends_with(".iso") || name.ends_with(".dmg") {
                (tr("Image disque : souvent supprimable une fois installée", "Disk image: often removable once installed"), Where::Nowhere)
            } else {
                return None;
            }
        }
    };
    Some(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_add_up_and_junctions_are_ignored() {
        let root = std::env::temp_dir().join(format!("optimole-diskmap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir_all(root.join("outside")).unwrap();
        fs::write(root.join("top.bin"), vec![0u8; 10]).unwrap();
        fs::write(root.join("a/one.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("a/b/two.bin"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("outside/big.bin"), vec![0u8; 5000]).unwrap();
        #[cfg(windows)]
        std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(root.join("a/link")).arg(root.join("outside")).output().unwrap();
        #[cfg(target_os = "macos")]
        std::os::unix::fs::symlink(root.join("outside"), root.join("a/link")).unwrap();

        let cancel = AtomicBool::new(false);
        let map = scan(&root.join("a"), &|_, _| {}, &cancel);
        assert_eq!(map.nodes[0].size, 1100, "la jonction vers « outside » ne doit pas être comptée");
        assert_eq!(map.nodes[0].files, 2);
        let b = map.nodes[0].children[0];
        assert_eq!(map.nodes[b].name, "b");
        assert_eq!(map.path_of(b), root.join("a").join("b"));

        let all = scan(&root, &|_, _| {}, &cancel);
        assert_eq!(all.nodes[0].size, 10 + 1100 + 5000);
        let _ = fs::remove_dir(root.join("a/link"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn known_items_have_hints() {
        assert_eq!(hint(Path::new("/Users/x/.Trash")).map(|h| h.1), Some(Where::Clean));
        assert_eq!(hint(Path::new("/Users/x/Library/Developer/Xcode/DerivedData")).map(|h| h.1), Some(Where::Clean));
        assert!(hint(Path::new("/Users/x/Documents")).is_none());
    }

    #[test]
    #[cfg(windows)]
    fn known_items_have_hints_windows() {
        assert_eq!(hint(Path::new(r"C:\hiberfil.sys")).map(|h| h.1), Some(Where::Optimize));
        assert_eq!(hint(Path::new(r"C:\Windows\WinSxS")).map(|h| h.1), Some(Where::Repair));
        assert!(hint(Path::new(r"C:\Users\x\Documents")).is_none());
    }

    #[test]
    fn deletions_and_rescans_keep_sizes_exact() {
        let root = std::env::temp_dir().join(format!("optimole-diskmap-live-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir_all(root.join("gone")).unwrap();
        fs::write(root.join("a/one.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("a/b/two.bin"), vec![0u8; 1000]).unwrap();
        fs::write(root.join("gone/x.bin"), vec![0u8; 50]).unwrap();
        let cancel = AtomicBool::new(false);
        let mut map = scan(&root, &|_, _| {}, &cancel);
        assert_eq!(map.nodes[0].size, 1150);
        // supprimé ailleurs : le dossier disparaît, les tailles suivent
        fs::remove_dir_all(root.join("gone")).unwrap();
        assert!(map.prune_missing(0));
        assert_eq!(map.nodes[0].size, 1100);
        // contenu changé dans « a » : on ne réanalyse que ce dossier
        fs::write(root.join("a/b/three.bin"), vec![0u8; 500]).unwrap();
        fs::remove_file(root.join("a/one.bin")).unwrap();
        let a = map.find(&root.join("a")).unwrap();
        let sub = scan(&root.join("a"), &|_, _| {}, &cancel);
        map.graft(a, sub);
        let fresh = scan(&root, &|_, _| {}, &cancel);
        assert_eq!(map.nodes[0].size, fresh.nodes[0].size);
        assert_eq!(map.nodes[0].files, fresh.nodes[0].files);
        assert_eq!(map.nodes[map.find(&root.join("a/b")).unwrap()].size, 1500);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    #[cfg(windows)]
    fn verdicts_on_real_cases() {
        let v = |p: &str| verdict(Path::new(p)).0;
        assert_eq!(v(r"C:\hiberfil.sys"), Verdict::System);
        assert_eq!(v(r"C:\pagefile.sys"), Verdict::System);
        assert_eq!(v(r"C:\Windows\Installer\abc.msi"), Verdict::System);
        assert_eq!(v(r"C:\System Volume Information\x"), Verdict::System);
        assert_eq!(v(r"C:\Users\x\AppData\Local\Longshot\shaders\spirv.pack"), Verdict::Cache);
        assert_eq!(v(r"C:\Users\x\AppData\Local\pp.skuza.vodka\cache\dstorage\data.bin"), Verdict::Cache);
        assert_eq!(v(r"C:\Users\x\AppData\Roaming\.minecraft\saves\Eden Eternal (1)\data\DistantHorizons.sqlite"), Verdict::AppData);
        assert_eq!(v(r"C:\Users\x\AppData\Local\Docker\wsl\disk\docker_data.vhdx"), Verdict::AppData);
        assert_eq!(v(r"C:\Users\x\.android\avd\Medium_Phone.avd\userdata-qemu.img.qcow2"), Verdict::AppData);
        assert_eq!(v(r"C:\tmp\0001-0456.mov"), Verdict::Yours);
        assert_eq!(v(r"D:\Videos\film.mkv"), Verdict::Yours);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn verdicts_on_real_cases() {
        let v = |p: &str| verdict(Path::new(p)).0;
        assert_eq!(v("/System/Library/Kernels/kernel"), Verdict::System);
        assert_eq!(v("/private/var/vm/sleepimage"), Verdict::System);
        assert_eq!(v("/Users/x/Pictures/Photos Library.photoslibrary/originals/a.heic"), Verdict::System);
        assert_eq!(v("/Users/x/Library/Caches/com.spotify.client/Data/f"), Verdict::Cache);
        assert_eq!(v("/Users/x/Library/Application Support/minecraft/saves/w/region.mca"), Verdict::AppData);
        assert_eq!(v("/Users/x/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw"), Verdict::AppData);
        assert_eq!(v("/Users/x/Movies/clip.mov"), Verdict::Yours);
    }
}
