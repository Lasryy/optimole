<p align="center">
  <img src="docs/screenshots/1-vue-ensemble-clair.png" alt="OptiMole" width="860" />
</p>

<h1 align="center">OptiMole</h1>
<p align="center"><b>Clean and tune Windows — without breaking anything.</b><br/>
<i>Nettoyer et optimiser Windows — sans rien casser.</i></p>

<p align="center"><a href="#english">English</a> · <a href="#français">Français</a></p>

---

## English

OptiMole is a small, native Windows 10/11 app written in Rust. It does what [Mole](https://github.com/tw93/Mole) does for cleaning, and adds the missing part: **tuning Windows** to remove lag, speed up startup and free resources. Its mascot is a mole that digs carefully under the surface.

### What it does
- **Overview**: a health score and a plain-language list of what slows the PC down (full disk, RAM, startup apps, Game DVR, outdated GPU driver, pending reboot…). Read-only.
- **Cleaning**: browser, app and game-launcher caches, temp files, crash dumps, Windows Update delivery cache. Shows sizes before deleting anything.
- **Tuning**: Recommended / Gaming / Custom profiles — Game Mode, Game DVR off, multimedia scheduler, HAGS, power plan, ads and suggestions off, and more.
- **Startup**: turn startup apps on/off exactly like Task Manager does (nothing uninstalled).
- **Repair**: DNS flush, standby-memory purge (anti-stutter), SSD TRIM, DISM, SFC — with live progress.
- **Restore**: every changed setting is backed up first and can be reverted in one click.
- **One-click optimisation**: review everything first, then clean + tune + quick maintenance.

### Safety first
- Deletes **only** inside known cache/temp folders; everything else is denied by default.
- Never touches personal folders (Documents, Desktop, Pictures, Downloads, OneDrive — even when redirected to another drive), passwords, cookies, sessions, history, extension storage, SSH/cloud keys.
- Never empties an app's cache while the app is running; never follows symlinks/junctions; only deletes empty folders; keeps documents found in temp folders.
- Recycle bin, GPU shader caches and dev caches are **never** selected by default.
- No registry "cleaners", no disabling Defender/SysMain/indexing, no Winsock reset.
- Optional system restore point before tuning. Log: `%LOCALAPPDATA%\OptiMole\logs`.

### Download & run
Grab `OptiMole.exe` from the Releases page and double-click it (single portable file, no install). Use “Run as administrator” from the sidebar to unlock everything. Unsigned build: SmartScreen may ask you to confirm (“More info” → “Run anyway”).

A command-line version is also included: `optimole-cli.exe --help` (`clean --dry-run`, `optimize --gaming`, `restore`…).

### Build
```powershell
cargo build --release
cargo test
```
Requires Rust 1.92+ (MSVC). Binaries: `target/release/OptiMole.exe` (GUI) and `optimole-cli.exe`.

> The interface is currently in French; an English UI is planned.

---

## Français

OptiMole est une petite application native pour Windows 10/11, écrite en Rust. Elle fait le nettoyage comme [Mole](https://github.com/tw93/Mole), et ajoute ce qui lui manquait : **l'optimisation de Windows** (lags, démarrage, ressources). Sa mascotte : une taupe qui creuse proprement sous la surface.

### Fonctions
- **Vue d'ensemble** : note de santé et liste claire de ce qui ralentit le PC (lecture seule).
- **Nettoyage** : caches des navigateurs, applis et launchers de jeux, fichiers temporaires, vidages mémoire, cache Windows Update — avec les tailles avant toute suppression.
- **Optimisation** : profils Recommandé / Gaming / Personnalisé.
- **Démarrage** : activer/désactiver les programmes comme le Gestionnaire des tâches.
- **Réparation** : DNS, mémoire en veille (anti-saccades), TRIM SSD, DISM, SFC, avec progression.
- **Restauration** : chaque réglage est sauvegardé et annulable en un clic.
- **Optimisation en 1 clic** : tout est montré avant d'agir.

### Sécurité
Suppression uniquement dans des dossiers de cache connus ; dossiers personnels (même redirigés sur D:), mots de passe, cookies et sessions jamais touchés ; jamais de cache vidé pendant que l'appli tourne ; corbeille et caches GPU jamais cochés par défaut ; point de restauration proposé.

### Utilisation
Téléchargez `OptiMole.exe` (fichier unique, sans installation) et double-cliquez. « Passer en administrateur » dans la barre latérale débloque toutes les fonctions.

---

<p align="center">
  <img src="docs/screenshots/3-nettoyage-clair.png" width="420" />
  <img src="docs/screenshots/5-optimisation-sombre.png" width="420" />
  <img src="docs/screenshots/4-un-clic-clair.png" width="420" />
  <img src="docs/screenshots/7-reparation-sombre.png" width="420" />
</p>

MIT License · Cleaning target list inspired by Mole (tw93), no code reused.
