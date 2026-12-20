//! Vérification des mises à jour : interroge la dernière version publiée sur GitHub.
//! Aucune donnée personnelle n'est envoyée (simple lecture de l'API publique).
//! Désactivable : fichier %LOCALAPPDATA%\OptiMole\no-update-check.

pub const REPO: &str = "Lasryy/optimole";

fn flag() -> std::path::PathBuf {
    crate::logx::data_dir().join("no-update-check")
}

pub fn enabled() -> bool {
    !flag().exists()
}

pub fn set_enabled(on: bool) {
    if on {
        let _ = std::fs::remove_file(flag());
    } else {
        let _ = std::fs::write(flag(), "1");
    }
}

/// Découpe « v1.2.3 » / « 1.2 » en nombres.
fn parse(v: &str) -> Vec<u32> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

/// `latest` est-elle plus récente que `current` ?
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (parse(latest), parse(current));
    if a.is_empty() {
        return false;
    }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    false
}

/// Dernière version publiée : (tag, adresse de la page). None si hors ligne ou en cas d'erreur.
#[cfg(target_os = "macos")]
pub fn latest() -> Option<(String, String)> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let (ok, out) = crate::sys::run(std::path::Path::new("/usr/bin/curl"), &["-fsSL", "--max-time", "6", "-H", "User-Agent: OptiMole", &url]);
    if !ok {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(&out).ok()?;
    let tag = v.get("tag_name")?.as_str()?.to_string();
    let page = v.get("html_url")?.as_str()?.to_string();
    if tag.is_empty() || !page.starts_with("https://github.com/") {
        return None;
    }
    Some((tag, page))
}

#[cfg(windows)]
pub fn latest() -> Option<(String, String)> {
    let script = format!(
        "try {{ $r = Invoke-RestMethod -UseBasicParsing -TimeoutSec 6 -Headers @{{'User-Agent'='OptiMole'}} \
         'https://api.github.com/repos/{REPO}/releases/latest'; \"$($r.tag_name)|$($r.html_url)\" }} catch {{ '' }}"
    );
    let (_, out) = crate::sys::powershell(&script);
    let line = out.lines().find(|l| l.contains('|'))?.trim().to_string();
    let (tag, url) = line.split_once('|')?;
    if tag.is_empty() || !url.starts_with("https://github.com/") {
        return None;
    }
    Some((tag.to_string(), url.to_string()))
}

/// Une version plus récente que celle-ci, si elle existe.
pub fn check() -> Option<(String, String)> {
    let (tag, url) = latest()?;
    is_newer(&tag, env!("CARGO_PKG_VERSION")).then_some((tag, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v1.2.0", "1.1.9"));
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(!is_newer("v1.2.0", "1.2.0"));
        assert!(!is_newer("v1.1.0", "1.2.0"));
        assert!(is_newer("v2", "1.9.9"));
        assert!(!is_newer("nightly", "1.0.0"));
    }
}
