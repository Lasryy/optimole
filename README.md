<p align="center">
  <img src="docs/banner.png" alt="OptiMole — Clean and tune Windows. Break nothing." width="100%">
</p>

<p align="center">
  <a href="https://github.com/Lasryy/optimole/releases/latest"><b>Download for Windows</b></a>
  &nbsp;·&nbsp;
  <a href="#what-it-does">What it does</a>
  &nbsp;·&nbsp;
  <a href="#safety-first">Safety</a>
  &nbsp;·&nbsp;
  <a href="#build-from-source">Build</a>
  &nbsp;·&nbsp;
  <a href="#français">Français</a>
</p>

<p align="center">
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-2E6A4C?style=flat-square">
  <img alt="macOS 11 and later" src="https://img.shields.io/badge/macOS-11%2B%20%C2%B7%20Apple%20Silicon%20%26%20Intel-2E6A4C?style=flat-square">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.92+-B5562F?style=flat-square">
  <img alt="Languages" src="https://img.shields.io/badge/languages-EN%20FR%20ES%20DE%20PT%20IT-6C6356?style=flat-square">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-231F1A?style=flat-square">
</p>

---

**OptiMole** is a small native app that cleans and tunes Windows 10/11 and macOS 11+. It frees disk space, removes the
usual causes of lag and stutter, and shows you exactly what it will do before it does it. Every setting it
changes is backed up first and can be undone in one click.

It started from a simple frustration: cleaners like [Mole](https://github.com/tw93/Mole) are careful but
stop at cleaning, while "PC boosters" tweak everything and break things. OptiMole tries to do both jobs with
the care of the first.

- **One file, no install.** A single portable `OptiMole.exe` (about 7 MB), or `OptiMole.app` on a Mac.
- **Read first, act second.** Nothing changes until you press a button, and you see sizes and settings before.
- **Reversible.** Original values are saved before every change; a restore point is offered too.
- **Six languages.** English, Français, Español, Deutsch, Português, Italiano — picked from Windows.
- **Answers "why is my PC slow?"** Live CPU, memory, drive and network readings, the apps eating them,
  what fills each drive, and a game session that hands the whole machine to your game.

## What it does

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/02-guide.png" alt="First-run guide"></td>
    <td width="50%"><img src="docs/screenshots/04-overview-dark.png" alt="Overview, dark theme"></td>
  </tr>
  <tr>
    <td><b>A guide on first launch.</b> Pick your language, then a short tour of each section.</td>
    <td><b>Overview.</b> A health score and a plain-language list of what slows the PC down, each with a fix.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/05-cleaning.png" alt="Cleaning"></td>
    <td><img src="docs/screenshots/06-one-click.png" alt="One-click optimise"></td>
  </tr>
  <tr>
    <td><b>Cleaning.</b> Browser, app and game-launcher caches, temp files, crash dumps, Windows Update cache.</td>
    <td><b>One-click optimise.</b> Cleanup, recommended settings and quick care — reviewed before it runs.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/12-disk-space.png" alt="Disk space"></td>
    <td><img src="docs/screenshots/13-game-session.png" alt="Game session"></td>
  </tr>
  <tr>
    <td><b>Disk space.</b> What fills C:, D: and every other drive, folder by folder, with the largest files. Read-only.</td>
    <td><b>Game session.</b> Pauses the background apps you pick and frees their memory; everything resumes after.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/07-tuning-dark.png" alt="Tuning"></td>
    <td><img src="docs/screenshots/08-startup.png" alt="Startup apps"></td>
  </tr>
  <tr>
    <td><b>Tuning.</b> Recommended, Gaming or Custom: Game Mode, Game DVR, GPU scheduling, power plan, ads off…</td>
    <td><b>Startup.</b> Turn startup apps off the same way Task Manager does. Nothing is uninstalled.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/09-repair-dark.png" alt="Repair"></td>
    <td><img src="docs/screenshots/00-loading.png" alt="Scanning caches"></td>
  </tr>
  <tr>
    <td><b>Repair.</b> DNS flush, standby-memory purge, SSD TRIM, DISM and SFC, plus optional weekly auto-care.</td>
    <td><b>Calm loading states.</b> Scans show the shape of what's coming, never a frozen window.</td>
  </tr>
</table>

The interface follows the Windows light or dark theme, and respects the Windows "Animation effects" setting.
`Ctrl+1` … `Ctrl+8` jump between sections.

### When the PC feels slow

- **Live overview.** CPU, memory, drives and network refresh every 1.5 s, with the programs using the most
  memory and CPU right now, and a running total of the space OptiMole has freed.
- **Disk space.** Scans any fixed drive (C:, D:, …) and explains the big items it recognises: `hiberfil.sys`,
  `Windows.old`, WinSxS, Steam libraries, `node_modules`, Docker and Android emulator disks, AI models…
  It links to the section that can deal with them, or opens the folder in Explorer. It never deletes anything.
- **Game session.** Pauses the apps you choose (cloud sync, chat, launchers you don't need while playing),
  pushes their memory out of RAM, can purge standby memory and switch to high performance — then puts it all
  back when you end the session or close OptiMole. System, security, audio, driver, anti-cheat, Discord and
  game-launcher processes are never offered. The session is saved to disk before anything is paused, so a
  crash can't leave apps frozen: they resume the next time OptiMole starts.
- **Weekly auto-care (optional).** A Windows scheduled task that runs the default-safe cleanup on Sunday,
  only on mains power. Off until you turn it on in Repair; turning it off removes the task.

## Safety first

OptiMole is built around one rule: **never break Windows, never touch your files.**

| It will | It will never |
|---|---|
| Delete only inside known cache and temp folders | Touch Documents, Desktop, Pictures, Downloads or OneDrive — even when moved to another drive |
| Skip an app's cache while that app is running | Delete passwords, cookies, sessions, history or extension data |
| Skip files that are in use, and documents found in temp folders | Follow symlinks or junctions out of a cache folder |
| Back up every registry value and power setting it changes | Run a "registry cleaner", disable Defender, SysMain or indexing, or reset Winsock |
| Ask before emptying the Recycle Bin | Pre-select the Recycle Bin, GPU shader caches or developer caches |
| Resume every paused app when a game session ends, even after a crash | Pause system, security, audio, anti-cheat or driver processes |

Everything it does is logged in `%LOCALAPPDATA%\OptiMole\logs`, and backups live in
`%LOCALAPPDATA%\OptiMole\sauvegarde.json`.

## Download and first run

1. Get `OptiMole.exe` from the [latest release](https://github.com/Lasryy/optimole/releases/latest).
2. Double-click it. The build isn't code-signed yet, so Windows SmartScreen may ask you to confirm:
   **More info → Run anyway**.
3. For the full feature set (system temp files, multimedia scheduler, TRIM…), use **Run as administrator**
   in the sidebar.

### On a Mac

1. Get `OptiMole-macOS.dmg` from the [latest release](https://github.com/Lasryy/optimole/releases/latest)
   (one app for Apple Silicon and Intel, macOS 11 or later), open it and drag OptiMole onto the Applications folder.
2. The app isn't signed with a paid Apple certificate, so the first time macOS refuses to open it: **right-click
   the app › Open › Open**, or **System Settings › Privacy & Security › Open Anyway**. In a terminal,
   `xattr -dr com.apple.quarantine /Applications/OptiMole.app` does the same.
3. There is no "run as administrator" on macOS: the few actions that need it (DNS flush, freeing inactive memory,
   maintenance scripts) ask for your password with the usual macOS window.

The Mac version does the same jobs with the Mac's own tools:

| | Windows | macOS |
|---|---|---|
| Cleaning | temp files, browser, app and launcher caches, crash dumps, Windows Update cache | user caches and logs, browser and app caches, Xcode, Homebrew, npm, Trash |
| Tuning | registry and power settings (Game Mode, Game DVR, GPU scheduling…) | system preferences (`defaults`): faster Mission Control, Dock and Finder, no `.DS_Store` on network drives… |
| Startup | the Task Manager list | launch agents and login items |
| Repair | DNS, standby memory, TRIM, DISM, SFC | DNS, inactive memory, maintenance scripts, disk check, Spotlight, Quick Look |
| Game session | pauses background apps, high-performance plan | pauses background apps (macOS manages power itself) |
| Undo | restore point + backup of every value | Time Machine snapshot + backup of every value |

OptiMole checks GitHub once per launch for a newer release and shows a quiet notice in the sidebar; it never
downloads or installs anything by itself. **Stop checking** in that notice turns it off for good.

### Command line

`optimole-cli.exe` exposes the same engine for scripts, in French or English (following Windows).
Run it without arguments for an interactive menu:

```powershell
optimole-cli diagnose
optimole-cli clean --dry-run
optimole-cli optimize --gaming
optimole-cli restore
```

## Build from source

Requires Rust 1.92+. On Windows: the MSVC toolchain and the Windows SDK (for the icon resource). On a Mac:
the Xcode command-line tools; `tools/macos-bundle.sh` builds the universal `OptiMole.app`.

```powershell
git clone https://github.com/Lasryy/optimole
cd optimole
cargo build --release
cargo test
```

The binaries land in `target/release/`: `OptiMole.exe` (app) and `optimole-cli.exe` (command line).

### Releases

Every push is built, tested and linted by GitHub Actions ([`ci.yml`](.github/workflows/ci.yml)). Pushing a
version tag publishes a release ([`release.yml`](.github/workflows/release.yml)):

```powershell
# after setting the same version in Cargo.toml
git tag v1.2.0
git push origin v1.2.0
```

The workflow checks that the tag matches `Cargo.toml`, attaches both executables and a `SHA256SUMS.txt`, and
uses `docs/release-notes/<tag>.md` as the release text when it exists. The executables aren't code-signed;
[`docs/SIGNING.md`](docs/SIGNING.md) explains the options.

## Translating

French and English live in the code (`tr("Français", "English")`). Other languages are plain files in
[`locales/`](locales), one line per text: `English text<TAB>translation`. To add or fix a language:

```powershell
python tools/extract_strings.py es   # lists English texts missing from locales/es.tsv
```

A new language also needs one entry in `Lang` in [`src/i18n.rs`](src/i18n.rs). `cargo test` fails if a
language file is missing a text or a `{0}` placeholder, so nothing ships half-translated.

## Project layout

```
src/
  lib.rs, clean.rs, optimize.rs, startup.rs, maintenance.rs, diagnose.rs   the engine
  diskmap.rs     drive scan (read-only)
  gamesession.rs pause and resume background apps
  autocare.rs    weekly scheduled cleanup, space-freed history
  update.rs      new-release check
  safety.rs      what may never be deleted
  backup.rs      backups and restore
  i18n.rs        languages
  mac/           macOS versions of sys, backup, optimize, startup, maintenance
  gui/           the app (egui): pages, guide, design system in gui/w.rs
  cli.rs         the command line
brand/           logo « Taupinière » (SVG), app icon, ICO, lockups
locales/         translations
docs/            banner and screenshots
```

## Credits

- Cleaning targets inspired by [Mole](https://github.com/tw93/Mole) by tw93 (no code reused).
- Type and icons: Segoe UI Variable and Segoe Fluent Icons, loaded from your Windows installation (not bundled).
- Built with [egui](https://github.com/emilk/egui).

## License

[MIT](LICENSE)

---

## Français

**OptiMole** nettoie et optimise Windows 10/11 et macOS 11+ sans rien casser : caches, fichiers temporaires, réglages pour
la réactivité et les jeux, programmes au démarrage, réparation des fichiers système. Tout est montré avant
d'agir, chaque réglage est sauvegardé et annulable en un clic.

- Téléchargez `OptiMole.exe` dans la [dernière version](https://github.com/Lasryy/optimole/releases/latest)
  et double-cliquez : aucune installation.
- Si SmartScreen s'affiche : **Informations complémentaires → Exécuter quand même** (l'exe n'est pas encore signé).
- Sur Mac : téléchargez `OptiMole-macOS.dmg` (Apple Silicon et Intel), ouvrez-le et glissez OptiMole sur
  le dossier Applications. Au premier lancement, si macOS le bloque : **Réglages Système › Confidentialité et
  sécurité › Ouvrir quand même** (l'appli n'a pas de certificat Apple payant).
- « Passer en administrateur », dans la barre latérale, débloque toutes les fonctions.
- Vos documents, photos, mots de passe et sessions ne sont jamais touchés, même si vos dossiers sont sur un
  autre disque.
- **Mon PC rame ?** La vue d'ensemble montre en direct processeur, mémoire, disques et réseau, et les
  programmes qui les occupent. **Espace disque** explique ce qui remplit C:, D: et les autres disques (sans
  rien supprimer). **Session de jeu** met en pause les applis de fond choisies le temps de jouer, puis les
  relance. L'**entretien automatique** hebdomadaire est facultatif.

<p align="center"><img src="docs/screenshots/10-vue-ensemble-fr.png" alt="Vue d'ensemble en français" width="80%"></p>
