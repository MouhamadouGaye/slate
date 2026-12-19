use regex::{Regex, RegexBuilder};
use std::path::{Path, PathBuf};

pub fn build(q: &str, case: bool, regex: bool) -> Result<Regex, String> {
    let pat = if regex {
        q.to_string()
    } else {
        regex::escape(q)
    };
    RegexBuilder::new(&pat)
        .case_insensitive(!case)
        .build()
        .map_err(|e| e.to_string())
}

/// Résultats (ligne, colonne début, colonne fin) en caractères, triés.
pub fn find_in_lines(lines: &[String], re: &Regex) -> Vec<(usize, usize, usize)> {
    let mut out = vec![];
    for (i, l) in lines.iter().enumerate() {
        for m in re.find_iter(l) {
            if m.start() == m.end() {
                continue;
            }
            let c0 = l[..m.start()].chars().count();
            out.push((i, c0, c0 + l[m.start()..m.end()].chars().count()));
            if out.len() >= 100_000 {
                return out;
            }
        }
    }
    out
}

pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub text: String,
}

pub fn project(root: &Path, re: &Regex) -> Vec<Hit> {
    let ignored = [
        "node_modules",
        "target",
        ".git",
        ".next",
        ".slate",
        "dist",
        "out",
        "__pycache__",
        ".venv",
    ];
    let mut hits = vec![];
    let walker = walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !ignored.contains(&&*e.file_name().to_string_lossy()));
    for e in walker
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
    {
        if e.metadata().map_or(true, |m| m.len() > 2_000_000) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else {
            continue;
        };
        for (i, l) in text.lines().enumerate() {
            if let Some(m) = re.find(l) {
                hits.push(Hit {
                    path: e.path().to_path_buf(),
                    line: i,
                    col: l[..m.start()].chars().count(),
                    text: l.trim().chars().take(160).collect(),
                });
                if hits.len() >= 5000 {
                    return hits;
                }
            }
        }
    }
    hits
}
