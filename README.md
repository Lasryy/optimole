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
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.92+-B5562F?style=flat-square">
  <img alt="Languages" src="https://img.shields.io/badge/languages-EN%20FR%20ES%20DE%20PT%20IT-6C6356?style=flat-square">
  <img alt="License" src="https://img.shields.io/badge/license-MIT-231F1A?style=flat-square">
</p>

---

**OptiMole** is a small native app that cleans and tunes Windows 10/11. It frees disk space, removes the
usual causes of lag and stutter, and shows you exactly what it will do before it does it. Every setting it
changes is backed up first and can be undone in one click.

It started from a simple frustration: cleaners like [Mole](https://github.com/tw93/Mole) are careful but
stop at cleaning, while "PC boosters" tweak everything and break things. OptiMole tries to do both jobs with
the care of the first.

- **One file, no install.** A single portable `OptiMole.exe` (about 6 MB).
- **Read first, act second.** Nothing changes until you press a button, and you see sizes and settings before.
- **Reversible.** Original values are saved before every change; a restore point is offered too.
- **Six languages.** English, Français, Español, Deutsch, Português, Italiano — picked from Windows.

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
    <td><b>Repair.</b> DNS flush, standby-memory purge, SSD TRIM, DISM and SFC — with live progress.</td>
    <td><b>Calm loading states.</b> Scans show the shape of what's coming, never a frozen window.</td>
  </tr>
</table>

The interface follows the Windows light or dark theme, and respects the Windows "Animation effects" setting.

## Safety first

OptiMole is built around one rule: **never break Windows, never touch your files.**

| It will | It will never |
|---|---|
| Delete only inside known cache and temp folders | Touch Documents, Desktop, Pictures, Downloads or OneDrive — even when moved to another drive |
| Skip an app's cache while that app is running | Delete passwords, cookies, sessions, history or extension data |
| Skip files that are in use, and documents found in temp folders | Follow symlinks or junctions out of a cache folder |
| Back up every registry value and power setting it changes | Run a "registry cleaner", disable Defender, SysMain or indexing, or reset Winsock |
| Ask before emptying the Recycle Bin | Pre-select the Recycle Bin, GPU shader caches or developer caches |

Everything it does is logged in `%LOCALAPPDATA%\OptiMole\logs`, and backups live in
`%LOCALAPPDATA%\OptiMole\sauvegarde.json`.

## Download and first run

1. Get `OptiMole.exe` from the [latest release](https://github.com/Lasryy/optimole/releases/latest).
2. Double-click it. The build isn't code-signed yet, so Windows SmartScreen may ask you to confirm:
   **More info → Run anyway**.
3. For the full feature set (system temp files, multimedia scheduler, TRIM…), use **Run as administrator**
   in the sidebar.

### Command line

`optimole-cli.exe` exposes the same engine for scripts:

```powershell
optimole-cli diagnose
optimole-cli clean --dry-run
optimole-cli optimize --gaming
optimole-cli restore
```

## Build from source

Requires Windows, Rust 1.92+ (MSVC toolchain) and the Windows SDK (for the icon resource).

```powershell
git clone https://github.com/Lasryy/optimole
cd optimole
cargo build --release
cargo test
```

The binaries land in `target/release/`: `OptiMole.exe` (app) and `optimole-cli.exe` (command line).

## Translating

French and English live in the code (`tr("Français", "English")`). Other languages are plain files in
[`locales/`](locales), one line per text: `English text<TAB>translation`. To add or fix a language:

```powershell
python tools/extract_strings.py es   # lists English texts missing from locales/es.tsv
```

A new language also needs one entry in `Lang` in [`src/i18n.rs`](src/i18n.rs).

## Project layout

```
src/
  lib.rs, clean.rs, optimize.rs, startup.rs, maintenance.rs, diagnose.rs   the engine
  safety.rs      what may never be deleted
  backup.rs      backups and restore
  i18n.rs        languages
  gui/           the app (egui): pages, guide, design system in gui/w.rs
  cli.rs         the command line
brand/           logo (SVG), icon (ICO), lockups
locales/         translations
docs/            banner and screenshots
```

## Credits

- Cleaning targets inspired by [Mole](https://github.com/tw93/Mole) by tw93 (no code reused).
- Type: Bahnschrift and Segoe UI, loaded from your Windows installation (not bundled).
- Built with [egui](https://github.com/emilk/egui).

## License

[MIT](LICENSE)

---

## Français

**OptiMole** nettoie et optimise Windows 10/11 sans rien casser : caches, fichiers temporaires, réglages pour
la réactivité et les jeux, programmes au démarrage, réparation des fichiers système. Tout est montré avant
d'agir, chaque réglage est sauvegardé et annulable en un clic.

- Téléchargez `OptiMole.exe` dans la [dernière version](https://github.com/Lasryy/optimole/releases/latest)
  et double-cliquez : aucune installation.
- Si SmartScreen s'affiche : **Informations complémentaires → Exécuter quand même** (l'exe n'est pas encore signé).
- « Passer en administrateur », dans la barre latérale, débloque toutes les fonctions.
- Vos documents, photos, mots de passe et sessions ne sont jamais touchés, même si vos dossiers sont sur un
  autre disque.

<p align="center"><img src="docs/screenshots/10-vue-ensemble-fr.png" alt="Vue d'ensemble en français" width="80%"></p>
