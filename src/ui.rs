//! Affichage console : couleurs, titres, confirmations, formats.

use console::{style, Term};
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, MultiSelect, Select};
use indicatif::{ProgressBar, ProgressStyle};
use std::time::Duration;

pub fn theme() -> ColorfulTheme {
    ColorfulTheme::default()
}

pub fn interactive() -> bool {
    Term::stdout().is_term()
}

pub fn banner() {
    let admin = if crate::sys::is_admin() {
        style(crate::i18n::trc("administrateur", "administrator")).green().to_string()
    } else {
        style(crate::i18n::trc("utilisateur (droits limités)", "user (limited rights)")).yellow().to_string()
    };
    println!();
    println!("{}", style("  ╔══════════════════════════════════════════════╗").cyan());
    println!(
        "{}{}{}",
        style("  ║ ").cyan(),
        style(format!("{:<45}", crate::i18n::trc("OptiMole  ·  Nettoyage & Optimisation PC", "OptiMole  ·  PC cleanup & tuning"))).bold(),
        style("║").cyan()
    );
    println!("{}", style("  ╚══════════════════════════════════════════════╝").cyan());
    println!("   {} {admin}   ·   v{}", crate::i18n::trc("Mode :", "Mode:"), env!("CARGO_PKG_VERSION"));
}

pub fn header(title: &str) {
    println!();
    println!("{}", style(format!("══ {title} ")).cyan().bold());
}

pub fn sub(title: &str) {
    println!("{}", style(format!("── {title}")).bold());
}

pub fn ok(msg: &str) {
    println!("  {} {msg}", style("✓").green().bold());
}

pub fn warn(msg: &str) {
    println!("  {} {msg}", style("!").yellow().bold());
}

pub fn err(msg: &str) {
    println!("  {} {msg}", style("✗").red().bold());
}

pub fn info(msg: &str) {
    println!("  {} {msg}", style("•").cyan());
}

pub fn dim(msg: &str) {
    println!("    {}", style(msg).dim());
}

pub fn dry(msg: &str) {
    println!("  {} {msg}", style(crate::i18n::trc("[aperçu]", "[preview]")).magenta());
}

/// Entier avec séparateur de milliers selon la langue : 1 799 565 / 1,799,565 / 1.799.565.
pub fn fmt_count(n: u64) -> String {
    use crate::i18n::{current, Lang};
    let sep = match current() {
        Lang::En => ',',
        Lang::Fr => ' ',
        _ => '.',
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

pub fn fmt_bytes(b: u64) -> String {
    let fr = crate::i18n::is_fr();
    let units: [&str; 5] = if fr { ["o", "Ko", "Mo", "Go", "To"] } else { ["B", "KB", "MB", "GB", "TB"] };
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let s = if i == 0 {
        format!("{} {}", b, units[0])
    } else if v >= 100.0 {
        format!("{:.0} {}", v, units[i])
    } else {
        format!("{:.1} {}", v, units[i])
    };
    if fr {
        s.replace('.', ",")
    } else {
        s
    }
}

pub fn confirm(prompt: &str, default: bool, yes: bool) -> bool {
    if yes {
        return true;
    }
    if !interactive() {
        return false;
    }
    Confirm::with_theme(&theme())
        .with_prompt(prompt)
        .default(default)
        .interact_opt()
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// Sélection multiple. Renvoie None si l'utilisateur annule (Échap).
pub fn multi_select(prompt: &str, items: &[String], defaults: &[bool]) -> Option<Vec<usize>> {
    if !interactive() {
        return Some(defaults.iter().enumerate().filter(|(_, d)| **d).map(|(i, _)| i).collect());
    }
    println!(
        "  {}",
        style(crate::i18n::trc("Espace = cocher/décocher · Entrée = valider · Échap = annuler", "Space = toggle · Enter = confirm · Esc = cancel")).dim()
    );
    MultiSelect::with_theme(&theme())
        .with_prompt(prompt)
        .items(items)
        .defaults(defaults)
        .max_length(22)
        .interact_opt()
        .ok()
        .flatten()
}

pub fn select(prompt: &str, items: &[&str], default: usize) -> Option<usize> {
    if !interactive() {
        return None;
    }
    Select::with_theme(&theme())
        .with_prompt(prompt)
        .items(items)
        .default(default)
        .interact_opt()
        .ok()
        .flatten()
}

pub fn pause() {
    if !interactive() {
        return;
    }
    println!();
    println!("  {}", style(crate::i18n::trc("Appuyez sur Entrée pour revenir au menu…", "Press Enter to go back to the menu…")).dim());
    let _ = Term::stdout().read_line();
}

pub fn spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("  {spinner:.cyan} {msg}")
            .unwrap()
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏ "),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(90));
    pb
}

pub fn progress(len: u64, msg: &str) -> ProgressBar {
    let pb = ProgressBar::new(len);
    pb.set_style(
        ProgressStyle::with_template("  {msg} [{bar:30.cyan/blue}] {pos}/{len}")
            .unwrap()
            .progress_chars("█▓░"),
    );
    pb.set_message(msg.to_string());
    pb
}

pub fn require_admin_note() {
    warn(crate::i18n::trc(
        "Certaines actions nécessitent les droits administrateur et seront ignorées.",
        "Some actions need administrator rights and will be skipped.",
    ));
    dim(crate::i18n::trc(
        "Astuce : relancez OptiMole via le menu « Relancer en administrateur ».",
        "Tip: restart OptiMole from the “Restart as administrator” menu entry.",
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_groups_thousands() {
        let _g = crate::i18n::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_for_tests(crate::i18n::Lang::En);
        assert_eq!(fmt_count(1799565), "1,799,565");
        assert_eq!(fmt_count(999), "999");
        assert_eq!(fmt_count(1000), "1,000");
    }
    #[test]
    fn formats_bytes_in_french() {
        let _g = crate::i18n::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_for_tests(crate::i18n::Lang::Fr);
        assert_eq!(fmt_bytes(512), "512 o");
        assert_eq!(fmt_bytes(1536), "1,5 Ko");
        assert_eq!(fmt_bytes(5 * 1024 * 1024 * 1024), "5,0 Go");
        crate::i18n::set_for_tests(crate::i18n::Lang::En);
        assert_eq!(fmt_bytes(1536), "1.5 KB");
        crate::i18n::set_for_tests(crate::i18n::Lang::Fr);
    }
}
