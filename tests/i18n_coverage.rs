//! Chaque texte anglais passé à tr(), trf() ou pl() doit exister dans chaque locales/<code>.tsv,
//! avec les mêmes variables {0}, {1}… Les textes de la ligne de commande (trc) sont FR/EN seulement.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

/// Lit un littéral de chaîne Rust à partir de `s[i] == '"'`. Renvoie (contenu, index après).
fn read_str(s: &[char], mut i: usize) -> Option<(String, usize)> {
    if s.get(i) != Some(&'"') {
        return None;
    }
    i += 1;
    let mut out = String::new();
    while i < s.len() {
        match s[i] {
            '"' => return Some((out, i + 1)),
            '\\' => {
                i += 1;
                match s.get(i)? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '\'' => out.push('\''),
                    '\n' => {
                        // continuation de ligne : ignore les espaces suivants
                        while s.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                            i += 1;
                        }
                    }
                    c => out.push(*c),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    None
}

fn skip_ws(s: &[char], mut i: usize) -> usize {
    while s.get(i).is_some_and(|c| c.is_whitespace()) {
        i += 1;
    }
    i
}

/// Lit les `n` premiers arguments littéraux après `name(`.
fn literal_args(s: &[char], start: usize, n: usize) -> Option<Vec<String>> {
    let mut i = skip_ws(s, start);
    let mut out = Vec::new();
    for k in 0..n {
        let (v, next) = read_str(s, i)?;
        out.push(v);
        i = skip_ws(s, next);
        if k + 1 < n {
            if s.get(i) != Some(&',') {
                return None;
            }
            i = skip_ws(s, i + 1);
        }
    }
    Some(out)
}

fn english_texts() -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    let mut stack = vec![Path::new("src").to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            if p.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let full = fs::read_to_string(&p).unwrap();
            // les modules de test (en fin de fichier) contiennent des textes d'exemple : ignorés
            let code = full.split("#[cfg(test)]").next().unwrap_or(&full);
            let src: Vec<char> = code.chars().collect();
            let text: String = src.iter().collect();
            for (pat, n, en_idx) in [("tr(", 2, &[1usize][..]), ("trf(", 2, &[1][..]), ("pl(", 5, &[3, 4][..])] {
                let mut from = 0;
                while let Some(pos) = text[from..].find(pat) {
                    let byte = from + pos;
                    from = byte + pat.len();
                    // vrai appel : précédé d'un caractère non alphanumérique (exclut trc(, etc.)
                    let prev = text[..byte].chars().last();
                    if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let ci = text[..from].chars().count();
                    let args = if pat == "pl(" {
                        // pl(n, "un fr", "plusieurs fr", "one en", "many en") : saute le premier argument
                        let mut j = ci;
                        while j < src.len() && src[j] != ',' {
                            j += 1;
                        }
                        literal_args(&src, j + 1, 4).map(|v| {
                            let mut w = vec![String::new()];
                            w.extend(v);
                            w
                        })
                    } else {
                        literal_args(&src, ci, n)
                    };
                    if let Some(a) = args {
                        for &k in en_idx {
                            if let Some(v) = a.get(k) {
                                set.insert(v.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    set
}

fn placeholders(s: &str) -> Vec<String> {
    let mut v: Vec<String> = (0..10).map(|i| format!("{{{i}}}")).filter(|p| s.contains(p.as_str())).collect();
    v.sort();
    v
}

#[test]
fn every_text_is_translated_in_every_language() {
    let english = english_texts();
    assert!(english.len() > 300, "le scanner n'a trouvé que {} textes", english.len());
    let mut problems = Vec::new();
    for code in ["es", "de", "pt", "it"] {
        let raw = fs::read_to_string(format!("locales/{code}.tsv")).unwrap();
        let table: HashMap<&str, &str> = raw
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .collect();
        for en in &english {
            match table.get(en.as_str()) {
                None => problems.push(format!("{code}: missing \"{en}\"")),
                Some(t) if placeholders(t) != placeholders(en) => problems.push(format!("{code}: variables differ for \"{en}\"")),
                Some(t) if t.trim().is_empty() => problems.push(format!("{code}: empty \"{en}\"")),
                _ => {}
            }
        }
    }
    assert!(problems.is_empty(), "{} problème(s) de traduction :\n{}", problems.len(), problems.join("\n"));
}
