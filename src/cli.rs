//! OptiMole en ligne de commande (optimole-cli.exe).
//! Sans argument : menu interactif en console. Sinon : `optimole-cli --help`.

use optimole::i18n::{trc, trcf};
use optimole::{clean, diagnose, logx, maintenance, optimize, startup, sys, ui, Opts};

use clap::{Parser, Subcommand};



#[derive(Parser)]
#[command(
    name = "optimole-cli",
    version,
    about = "Safe cleanup and tuning for Windows 10/11 · Nettoyage et optimisation sûrs",
    long_about = "OptiMole removes junk files and tunes Windows without ever touching your personal \
                  files. Every setting is backed up and can be undone.\n\n\
                  No argument: interactive menu, in French or English depending on Windows."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// All-in-one: analysis, cleanup, recommended tuning, quick maintenance
    Full {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Use the Gaming profile instead of Recommended
        #[arg(long)]
        gaming: bool,
    },
    /// Find what slows the PC down (read-only)
    Diagnose,
    /// Clean caches, temporary files and logs
    Clean {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Also pre-select GPU and developer caches (never the Recycle Bin)
        #[arg(long)]
        all: bool,
    },
    /// Apply Windows settings (backed up, reversible)
    Optimize {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Gaming profile (otherwise Recommended, or interactive choice)
        #[arg(long)]
        gaming: bool,
    },
    /// Manage programs that start with Windows
    Startup {
        /// Only show the list
        #[arg(long)]
        list: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Repair and maintenance (DNS, memory, TRIM, DISM, sfc)
    Repair {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Undo settings (put the original values back)
    Restore {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
}

fn main() {
    sys::init_console();
    let cli = Cli::parse();
    match cli.cmd {
        None => menu(),
        Some(cmd) => {
            ui::banner();
            run_cmd(cmd);
        }
    }
}

fn run_cmd(cmd: Cmd) {
    match cmd {
        Cmd::Full { dry_run, yes, gaming } => full(&Opts { dry_run, yes }, Some(gaming)),
        Cmd::Diagnose => {
            diagnose::run();
        }
        Cmd::Clean { dry_run, yes, all } => {
            clean::run(&Opts { dry_run, yes }, all);
        }
        Cmd::Optimize { dry_run, yes, gaming } => {
            let p = if gaming { Some(optimize::Profile::Gaming) } else if yes { Some(optimize::Profile::Recommended) } else { None };
            optimize::run(&Opts { dry_run, yes }, p);
        }
        Cmd::Startup { list, dry_run } => startup::run(&Opts { dry_run, yes: false }, list),
        Cmd::Repair { dry_run, yes } => maintenance::run(&Opts { dry_run, yes }, false),
        Cmd::Restore { dry_run, yes } => optimize::restore(&Opts { dry_run, yes }),
    }
}

/// Parcours tout-en-un, avec une confirmation à chaque étape.
fn full(opts: &Opts, gaming: Option<bool>) {
    ui::header(trc("Optimisation complète", "Full optimisation"));
    if opts.dry_run {
        ui::dry(trc("Mode aperçu : rien ne sera supprimé ni modifié.", "Preview mode: nothing will be deleted or changed."));
    }
    if !sys::is_admin() {
        ui::require_admin_note();
    }

    let before = diagnose::run();

    let profile = match gaming {
        Some(true) => Some(optimize::Profile::Gaming),
        _ if opts.yes || !ui::interactive() => Some(optimize::Profile::Recommended),
        _ => optimize::choose_profile(),
    };
    let Some(profile) = profile else {
        return;
    };

    println!();
    let cleaned = clean::run(opts, false);
    let tuned = optimize::run(opts, Some(profile));
    maintenance::run(opts, true);

    ui::header(trc("Bilan", "Summary"));
    ui::info(&trcf("Note de santé avant : {0}/100", "Health score before: {0}/100", &[&before.score]));
    if !opts.dry_run {
        ui::ok(&trcf("Espace libéré : {0}", "Space freed: {0}", &[&ui::fmt_bytes(cleaned.freed)]));
        ui::ok(&trcf("Optimisations appliquées : {0}", "Settings applied: {0}", &[&tuned.applied]));
        if tuned.needs_reboot {
            ui::warn(trc("Redémarrez le PC pour profiter de toutes les optimisations.", "Restart the PC to get the full benefit."));
        }
    }
    let manual: Vec<&diagnose::Finding> = before
        .findings
        .iter()
        .filter(|f| f.sev >= diagnose::Sev::Warn)
        // Ce que le parcours automatique ne règle pas lui-même (nettoyage et réglages sont faits).
        .filter(|f| !matches!(f.goto, Some(diagnose::Goto::Clean | diagnose::Goto::Optimize)))
        .collect();
    if !manual.is_empty() {
        ui::sub(trc("À faire par vous-même", "Left for you to do"));
        for m in manual {
            ui::warn(&m.title);
            if let Some(fx) = &m.fix {
                ui::dim(fx);
            }
        }
    }
    ui::dim(&trcf("Journal : {0}", "Log: {0}", &[&logx::log_path().display()]));
}

fn menu() {
    loop {
        ui::banner();
        let admin = sys::is_admin();
        let mut items: Vec<&str> = vec![
            trc("Optimisation complète (recommandé)", "Full optimisation (recommended)"),
            trc("Analyser ce qui ralentit le PC", "Find what slows the PC down"),
            trc("Nettoyer les fichiers inutiles", "Clean junk files"),
            trc("Optimiser Windows (performances, jeux, réactivité)", "Tune Windows (performance, games, responsiveness)"),
            trc("Programmes au démarrage", "Startup programs"),
            trc("Réparer / maintenance (lags, SSD, fichiers système)", "Repair / maintenance (lag, SSD, system files)"),
            trc("Annuler des optimisations", "Undo settings"),
            trc("Aperçu sans risque d'un nettoyage (dry-run)", "Risk-free cleanup preview (dry run)"),
        ];
        if !admin {
            items.push(trc("Relancer en administrateur (débloque tout)", "Restart as administrator (unlocks everything)"));
        }
        items.push(trc("Quitter", "Quit"));

        println!();
        let Some(choice) = ui::select(trc("Que voulez-vous faire ?", "What do you want to do?"), &items, 0) else {
            return;
        };
        let relaunch = !admin && choice == 8;
        let opts = Opts::default();
        match choice {
            0 => full(&opts, None),
            1 => {
                diagnose::run();
            }
            2 => {
                clean::run(&opts, false);
            }
            3 => {
                optimize::run(&opts, None);
            }
            4 => startup::run(&opts, false),
            5 => maintenance::run(&opts, false),
            6 => optimize::restore(&opts),
            7 => {
                clean::run(&Opts { dry_run: true, yes: false }, false);
            }
            _ if relaunch => {
                if sys::relaunch_as_admin("") {
                    return;
                }
                ui::err(trc("Élévation refusée ou impossible.", "Elevation refused or not possible."));
            }
            _ => return,
        }
        ui::pause();
        // Efface l'écran entre deux actions pour garder le menu lisible.
        let _ = console::Term::stdout().clear_screen();
    }
}
