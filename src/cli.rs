//! OptiMole en ligne de commande (optimole-cli.exe).
//! Sans argument : menu interactif en console. Sinon : `optimole-cli --help`.

use optimole::{clean, diagnose, logx, maintenance, optimize, startup, sys, ui, Opts};

use clap::{Parser, Subcommand};



#[derive(Parser)]
#[command(
    name = "optimole-cli",
    version,
    about = "Nettoyage et optimisation sûrs pour Windows 10/11",
    long_about = "OptiMole nettoie les fichiers inutiles et optimise Windows sans jamais toucher à vos \
                  fichiers personnels. Chaque optimisation est sauvegardée et annulable.\n\n\
                  Sans argument : menu interactif."
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Tout-en-un : analyse, nettoyage, optimisations recommandées, maintenance rapide
    Full {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Utiliser le profil Gaming au lieu du profil Recommandé
        #[arg(long)]
        gaming: bool,
    },
    /// Analyser ce qui ralentit le PC (lecture seule)
    Diagnose,
    /// Nettoyer les caches, fichiers temporaires et journaux
    Clean {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Pré-cocher aussi les caches GPU et développement (jamais la corbeille)
        #[arg(long)]
        all: bool,
    },
    /// Appliquer des réglages Windows (sauvegardés, annulables)
    Optimize {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
        /// Profil Gaming (sinon : Recommandé, ou choix interactif)
        #[arg(long)]
        gaming: bool,
    },
    /// Gérer les programmes lancés au démarrage
    Startup {
        /// Afficher seulement la liste
        #[arg(long)]
        list: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Réparation et maintenance (DNS, mémoire, TRIM, DISM, sfc)
    Repair {
        #[arg(long)]
        dry_run: bool,
        #[arg(short, long)]
        yes: bool,
    },
    /// Annuler des optimisations (remettre les réglages d'origine)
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
    ui::header("Optimisation complète");
    if opts.dry_run {
        ui::dry("Mode aperçu : rien ne sera supprimé ni modifié.");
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

    ui::header("Bilan");
    ui::info(&format!("Note de santé avant : {}/100", before.score));
    if !opts.dry_run {
        ui::ok(&format!("Espace libéré : {}", ui::fmt_bytes(cleaned.freed)));
        ui::ok(&format!("Optimisations appliquées : {}", tuned.applied));
        if tuned.needs_reboot {
            ui::warn("Redémarrez le PC pour profiter de toutes les optimisations.");
        }
    }
    let manual: Vec<&diagnose::Finding> = before
        .findings
        .iter()
        .filter(|f| f.sev >= diagnose::Sev::Warn)
        // Ce que le parcours automatique ne règle pas lui-même.
        .filter(|f| {
            let t = f.title.to_lowercase();
            !(t.contains("game bar") || t.contains("fichiers temporaires") || t.contains("au démarrage"))
        })
        .collect();
    if !manual.is_empty() {
        ui::sub("À faire par vous-même");
        for m in manual {
            ui::warn(&m.title);
            if let Some(fx) = &m.fix {
                ui::dim(fx);
            }
        }
    }
    ui::dim(&format!("Journal : {}", logx::log_path().display()));
}

fn menu() {
    loop {
        ui::banner();
        let admin = sys::is_admin();
        let mut items: Vec<&str> = vec![
            "Optimisation complète (recommandé)",
            "Analyser ce qui ralentit le PC",
            "Nettoyer les fichiers inutiles",
            "Optimiser Windows (performances, jeux, réactivité)",
            "Programmes au démarrage",
            "Réparer / maintenance (lags, SSD, fichiers système)",
            "Annuler des optimisations",
            "Aperçu sans risque d'un nettoyage (dry-run)",
        ];
        if !admin {
            items.push("Relancer en administrateur (débloque tout)");
        }
        items.push("Quitter");

        println!();
        let Some(choice) = ui::select("Que voulez-vous faire ?", &items, 0) else {
            return;
        };
        let label = items[choice];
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
            _ if label.starts_with("Relancer") => {
                if sys::relaunch_as_admin("") {
                    return;
                }
                ui::err("Élévation refusée ou impossible.");
            }
            _ => return,
        }
        ui::pause();
        // Efface l'écran entre deux actions pour garder le menu lisible.
        let _ = console::Term::stdout().clear_screen();
    }
}
